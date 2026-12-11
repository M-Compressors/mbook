//! A picture of a source, turned into an AVIF file or kept as an SVG
//! drawing.
//!
//! Decoding and encoding are both done by the `image` crate; its AVIF
//! encoder is `ravif`, built on `rav1e`. An SVG document is written back by
//! `usvg`, or drawn by `resvg` before it is encoded (`crate::svg`).

use crate::draft::PictureData;
use crate::options::{ConvertLimits, PictureOptions};
use image::codecs::avif::AvifEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader};
use mbook::Size;
use std::io::Cursor;

/// A picture in the form a book stores it: an AVIF file for
/// [`Book::add_picture`](mbook::Book::add_picture), or an SVG document and
/// the size of its drawing for [`Book::add_svg`](mbook::Book::add_svg).
///
/// `StoredPicture::from_svg` makes one from an SVG document by the rule the
/// converter follows for the SVG pictures of EPUB and HTML, for a tool that
/// adds a drawing to a book by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredPicture {
    /// An AVIF file, which gives its own size.
    Avif(Vec<u8>),
    /// A static SVG document.
    Svg {
        /// The document.
        svg: String,
        /// The size of the drawing at its natural scale, in CSS pixels.
        size: Size,
    },
}

impl StoredPicture {
    /// An SVG document as a picture of a book.
    ///
    /// The document is read and written back by `usvg` as a static drawing,
    /// a vector picture: scripts, embedded HTML, animation, event attributes
    /// and references outside the document are left out, styles and `use`
    /// elements resolved, and text drawn as outlines with the fonts of the
    /// system. Its root gets a `viewBox` of its size, so that it scales.
    ///
    /// A document that holds a raster picture, which a vector picture may
    /// not, is drawn by `resvg` one pixel to a unit of its size, or smaller
    /// when that would have more than `limits.max_picture_pixels` pixels, and
    /// encoded as AVIF with the quality and speed of `options`. So is every
    /// document when `options.vectors` is `false`, as a cover must be.
    ///
    /// `None` when the bytes are not an SVG document that can be read. A
    /// document that declares no size is 100 by 100 pixels, as `usvg` reads
    /// it. Available with the `epub` or the `html` feature.
    ///
    /// # Examples
    ///
    /// ```
    /// use mbook_converter::{ConvertLimits, PictureOptions, StoredPicture};
    ///
    /// let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90">
    ///   <circle cx="80" cy="45" r="40" onclick="steal()"/>
    /// </svg>"#;
    /// let picture = StoredPicture::from_svg(svg, PictureOptions::default(), &ConvertLimits::default());
    /// let Some(StoredPicture::Svg { svg, size }) = picture else {
    ///     panic!("a drawing without a raster picture stays a vector picture");
    /// };
    /// assert_eq!((size.width, size.height), (160, 90));
    /// assert!(!svg.contains("onclick"));
    ///
    /// let mut book = mbook::Book::new("Shapes", "en")?;
    /// book.add_svg("img/circle.svg", svg, size)?;
    /// # Ok::<(), mbook::Error>(())
    /// ```
    #[cfg(svg_pictures)]
    #[must_use]
    pub fn from_svg(svg: &[u8], options: PictureOptions, limits: &ConvertLimits) -> Option<Self> {
        if options.vectors
            && let Some((svg, size)) = crate::svg::vector(svg, limits.max_picture_pixels)
        {
            return Some(Self::Svg { svg, size });
        }
        let picture = crate::svg::draw(svg, limits.max_picture_pixels)?;
        encode(&picture, options).map(Self::Avif)
    }

    /// The extension of the path the picture gets in the book: `avif` or
    /// `svg`.
    #[must_use]
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Avif(_) => "avif",
            Self::Svg { .. } => "svg",
        }
    }
}

/// A picture of a source as the book stores it: an SVG document that draws
/// without raster pictures as a vector picture, when `options` keeps
/// vectors, and everything else as an AVIF file ([`to_avif`]). `None` when
/// it is neither.
pub(crate) fn convert(
    data: &PictureData,
    options: PictureOptions,
    limits: &ConvertLimits,
) -> Option<StoredPicture> {
    if options.vectors
        && let Some((svg, size)) = vector(data, limits)
    {
        return Some(StoredPicture::Svg { svg, size });
    }
    to_avif(data, options, limits).map(StoredPicture::Avif)
}

/// An SVG document of a source as a vector picture; `None` for anything
/// else, and for a document that must be drawn as pixels.
#[cfg(svg_pictures)]
fn vector(data: &PictureData, limits: &ConvertLimits) -> Option<(String, Size)> {
    match data {
        PictureData::Encoded(bytes) if is_avif(bytes) => None,
        PictureData::Encoded(bytes) => crate::svg::vector(bytes, limits.max_picture_pixels),
        #[cfg(feature = "pdf")]
        PictureData::Rgba { .. } => None,
    }
}

/// Without a format whose pictures may be SVG, nothing is kept as a vector.
#[cfg(not(svg_pictures))]
fn vector(_: &PictureData, _: &ConvertLimits) -> Option<(String, Size)> {
    None
}

/// The AVIF file for a picture of a source.
///
/// A picture that already is an AVIF file is returned as it is. An SVG
/// document is drawn one pixel to a unit of its size, or smaller when that
/// would have more pixels than the limit allows. `None` when the picture is
/// in a format this crate does not read, is damaged, or has more pixels than
/// the limit allows.
pub(crate) fn to_avif(
    data: &PictureData,
    options: PictureOptions,
    limits: &ConvertLimits,
) -> Option<Vec<u8>> {
    let picture = match data {
        PictureData::Encoded(bytes) if is_avif(bytes) => return Some(bytes.clone()),
        PictureData::Encoded(bytes) => decode(bytes, limits).or_else(|| svg(bytes, limits))?,
        #[cfg(feature = "pdf")]
        PictureData::Rgba {
            width,
            height,
            pixels,
        } => {
            if !fits(*width, *height, limits) {
                return None;
            }
            let pixels = image::RgbaImage::from_raw(*width, *height, pixels.clone())?;
            DynamicImage::ImageRgba8(pixels)
        }
    };
    encode(&picture, options)
}

/// The pixels a picture holds once it is decoded, read from its header.
///
/// An AVIF file is stored as it is and holds none; nor do bytes this crate
/// cannot read as a picture, which fail before their pixels are decoded. An
/// SVG document holds those it is drawn with.
#[cfg(parallel_pictures)]
pub(crate) fn pixels(data: &PictureData, limits: &ConvertLimits) -> u64 {
    match data {
        PictureData::Encoded(bytes) if is_avif(bytes) => 0,
        PictureData::Encoded(bytes) => ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_decoder().ok())
            .map_or_else(
                || svg_pixels(bytes, limits),
                |decoder| {
                    let (width, height) = decoder.dimensions();
                    u64::from(width) * u64::from(height)
                },
            ),
        #[cfg(feature = "pdf")]
        PictureData::Rgba { width, height, .. } => u64::from(*width) * u64::from(*height),
    }
}

/// Tells whether a file declares itself as AVIF: an image or a sequence.
fn is_avif(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp") && matches!(bytes.get(8..12), Some(b"avif" | b"avis"))
}

/// Tells whether a picture of this size is within the limit.
fn fits(width: u32, height: u32, limits: &ConvertLimits) -> bool {
    u64::from(width) * u64::from(height) <= limits.max_picture_pixels
}

/// Decodes a picture and turns it upright. The size the file declares is
/// compared with the limit before its pixels are decoded.
fn decode(bytes: &[u8], limits: &ConvertLimits) -> Option<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if !fits(width, height, limits) {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    Some(picture)
}

/// Draws an SVG document within the limit of pixels.
#[cfg(svg_pictures)]
fn svg(bytes: &[u8], limits: &ConvertLimits) -> Option<DynamicImage> {
    crate::svg::draw(bytes, limits.max_picture_pixels)
}

/// Without a format whose pictures may be SVG, no SVG document is drawn.
#[cfg(not(svg_pictures))]
fn svg(_: &[u8], _: &ConvertLimits) -> Option<DynamicImage> {
    None
}

/// The pixels an SVG document is drawn with.
#[cfg(all(parallel_pictures, svg_pictures))]
fn svg_pixels(bytes: &[u8], limits: &ConvertLimits) -> u64 {
    crate::svg::pixels(bytes, limits.max_picture_pixels)
}

/// Without a format whose pictures may be SVG, no SVG document is drawn.
#[cfg(all(parallel_pictures, not(svg_pictures)))]
fn svg_pixels(_: &[u8], _: &ConvertLimits) -> u64 {
    0
}

/// Encodes a picture as AVIF, with its transparency when it has any.
fn encode(picture: &DynamicImage, options: PictureOptions) -> Option<Vec<u8>> {
    let mut avif = Vec::new();
    let encoder = AvifEncoder::new_with_speed_quality(
        &mut avif,
        options.speed.clamp(1, 10),
        options.quality.clamp(1, 100),
    );
    let written = if picture.color().has_alpha() {
        picture.to_rgba8().write_with_encoder(encoder)
    } else {
        picture.to_rgb8().write_with_encoder(encoder)
    };
    written.ok().map(|()| avif)
}

#[cfg(test)]
mod tests {
    use super::{StoredPicture, to_avif};
    use crate::draft::PictureData;
    use crate::options::{ConvertLimits, PictureOptions};
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
    use mbook::{Book, Size};
    use std::io::Cursor;

    /// A picture of one colour, as a file of the given format.
    fn file(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let picture = RgbImage::from_pixel(width, height, Rgb([200, 30, 30]));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(picture)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    fn converted(data: &PictureData) -> Option<Vec<u8>> {
        to_avif(data, PictureOptions::default(), &ConvertLimits::default())
    }

    /// The size `mbook` reads from an AVIF file.
    fn stored_size(avif: Vec<u8>) -> Size {
        let mut book = Book::new("T", "en").unwrap();
        book.add_picture("p.avif", avif).unwrap().size()
    }

    #[test]
    fn pictures_of_other_formats_become_avif_of_the_same_size() {
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Gif,
            ImageFormat::Bmp,
            ImageFormat::WebP,
        ] {
            let avif = converted(&PictureData::Encoded(file(24, 16, format))).unwrap();
            let size = stored_size(avif);
            assert_eq!((size.width, size.height), (24, 16), "{format:?}");
        }
    }

    #[test]
    fn a_picture_with_transparency_is_encoded() {
        let picture = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 255, 128]));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(picture)
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        let avif = converted(&PictureData::Encoded(bytes.into_inner())).unwrap();
        assert_eq!(stored_size(avif).width, 8);
    }

    #[test]
    fn an_avif_file_is_kept_as_it_is() {
        let avif = converted(&PictureData::Encoded(file(8, 8, ImageFormat::Png))).unwrap();
        let again = converted(&PictureData::Encoded(avif.clone())).unwrap();
        assert!(avif == again);
    }

    #[test]
    fn bytes_that_are_not_a_picture_give_nothing() {
        assert_eq!(
            converted(&PictureData::Encoded(b"<p>no</p>".to_vec())),
            None
        );
        assert_eq!(converted(&PictureData::Encoded(Vec::new())), None);
    }

    /// An SVG document of the given size with a red square, and `inside`.
    #[cfg(svg_pictures)]
    fn svg(size: &str, inside: &str) -> PictureData {
        PictureData::Encoded(
            format!(
                "<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" \
                 xmlns:xlink=\"http://www.w3.org/1999/xlink\" {size}>\
                 <rect width=\"10\" height=\"10\" fill=\"red\"/>{inside}</svg>"
            )
            .into_bytes(),
        )
    }

    #[cfg(svg_pictures)]
    #[test]
    fn an_svg_document_is_drawn_at_the_size_of_its_view_box() {
        let avif = converted(&svg("viewBox=\"0 0 140 210\"", "")).unwrap();
        let size = stored_size(avif);
        assert_eq!((size.width, size.height), (140, 210));
        let sized = converted(&svg("width=\"30\" height=\"20\" viewBox=\"0 0 3 2\"", ""));
        let size = stored_size(sized.unwrap());
        assert_eq!((size.width, size.height), (30, 20));
    }

    #[cfg(svg_pictures)]
    #[test]
    fn an_svg_document_above_the_pixel_limit_is_drawn_smaller() {
        let limits = ConvertLimits {
            max_picture_pixels: 600,
            ..ConvertLimits::default()
        };
        let avif = to_avif(
            &svg("viewBox=\"0 0 300 200\"", ""),
            PictureOptions::default(),
            &limits,
        )
        .unwrap();
        let size = stored_size(avif);
        assert_eq!((size.width, size.height), (30, 20));
    }

    #[cfg(svg_pictures)]
    #[test]
    fn an_svg_document_is_kept_as_a_drawing_that_scales() {
        let stored = super::convert(
            &svg(
                "width=\"30\" height=\"20\" viewBox=\"0 0 3 2\"",
                "<script>x()</script>",
            ),
            PictureOptions::default(),
            &ConvertLimits::default(),
        );
        let Some(StoredPicture::Svg { svg: text, size }) = stored else {
            panic!("a drawing: {stored:?}");
        };
        let empty = StoredPicture::Svg {
            svg: String::new(),
            size,
        };
        assert_eq!(empty.extension(), "svg");
        assert_eq!(
            size,
            Size {
                width: 30,
                height: 20
            }
        );
        assert!(
            text.starts_with("<svg viewBox=\"0 0 30 20\" width=\"30\""),
            "{text}"
        );
        assert!(!text.contains("script"), "{text}");
    }

    #[cfg(svg_pictures)]
    #[test]
    fn an_svg_document_is_drawn_when_vectors_are_off_or_it_holds_a_raster_picture() {
        let off = PictureOptions {
            vectors: false,
            ..PictureOptions::default()
        };
        let limits = ConvertLimits::default();
        let plain = svg("viewBox=\"0 0 14 21\"", "");
        let drawn = super::convert(&plain, off, &limits);
        assert!(matches!(&drawn, Some(StoredPicture::Avif(_))), "{drawn:?}");
        let png = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            file(4, 4, ImageFormat::Png),
        );
        let inside = format!(
            "<image width=\"10\" height=\"10\" xlink:href=\"data:image/png;base64,{png}\"/>"
        );
        let mixed = svg("viewBox=\"0 0 14 21\"", &inside);
        let Some(StoredPicture::Avif(avif)) =
            super::convert(&mixed, PictureOptions::default(), &limits)
        else {
            panic!("a drawing with a raster picture is drawn");
        };
        assert_eq!(StoredPicture::Avif(Vec::new()).extension(), "avif");
        assert_eq!(
            stored_size(avif),
            Size {
                width: 14,
                height: 21
            }
        );
    }

    #[test]
    fn a_raster_picture_is_not_kept_as_a_drawing() {
        let options = PictureOptions::default();
        let limits = ConvertLimits::default();
        let png = PictureData::Encoded(file(6, 4, ImageFormat::Png));
        assert!(matches!(
            super::convert(&png, options, &limits),
            Some(StoredPicture::Avif(_))
        ));
        let empty = PictureData::Encoded(Vec::new());
        assert_eq!(super::convert(&empty, options, &limits), None);
    }

    /// The pixels of a picture with the default limits.
    #[cfg(parallel_pictures)]
    fn pixels(data: &PictureData) -> u64 {
        super::pixels(data, &ConvertLimits::default())
    }

    #[cfg(parallel_pictures)]
    #[test]
    fn the_pixels_of_a_picture_are_read_from_its_header() {
        let png = PictureData::Encoded(file(24, 16, ImageFormat::Png));
        assert_eq!(pixels(&png), 24 * 16);
        let jpeg = PictureData::Encoded(file(7, 5, ImageFormat::Jpeg));
        assert_eq!(pixels(&jpeg), 7 * 5);
    }

    #[cfg(parallel_pictures)]
    #[test]
    fn an_avif_file_and_bytes_that_are_not_a_picture_hold_no_pixels() {
        let avif = converted(&PictureData::Encoded(file(8, 8, ImageFormat::Png))).unwrap();
        assert_eq!(pixels(&PictureData::Encoded(avif)), 0);
        assert_eq!(pixels(&PictureData::Encoded(b"<p>no</p>".to_vec())), 0);
        assert_eq!(pixels(&PictureData::Encoded(Vec::new())), 0);
    }

    #[cfg(all(parallel_pictures, svg_pictures))]
    #[test]
    fn an_svg_document_holds_the_pixels_it_is_drawn_with() {
        assert_eq!(pixels(&svg("viewBox=\"0 0 30 20\"", "")), 600);
        let limits = ConvertLimits {
            max_picture_pixels: 6,
            ..ConvertLimits::default()
        };
        assert_eq!(super::pixels(&svg("viewBox=\"0 0 30 20\"", ""), &limits), 6);
    }

    #[cfg(all(parallel_pictures, feature = "pdf"))]
    #[test]
    fn rendered_pixels_are_counted_from_their_size() {
        let data = PictureData::Rgba {
            width: 4,
            height: 3,
            pixels: Vec::new(),
        };
        assert_eq!(pixels(&data), 12);
    }

    #[cfg(feature = "pdf")]
    #[test]
    fn rendered_pixels_are_encoded() {
        let data = PictureData::Rgba {
            width: 4,
            height: 2,
            pixels: vec![255; 4 * 2 * 4],
        };
        let size = stored_size(converted(&data).unwrap());
        assert_eq!((size.width, size.height), (4, 2));
    }

    #[cfg(feature = "pdf")]
    #[test]
    fn rendered_pixels_that_do_not_match_their_size_give_nothing() {
        let short = PictureData::Rgba {
            width: 4,
            height: 2,
            pixels: vec![255; 5],
        };
        assert_eq!(converted(&short), None);
        let limits = ConvertLimits {
            max_picture_pixels: 4,
            ..ConvertLimits::default()
        };
        let large = PictureData::Rgba {
            width: 4,
            height: 2,
            pixels: vec![255; 32],
        };
        assert_eq!(to_avif(&large, PictureOptions::default(), &limits), None);
    }
}
