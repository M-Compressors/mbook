//! SVG documents written back as vector pictures or drawn as pixels with
//! `resvg`, and the pictures one may draw from outside itself.
//!
//! A picture of a source that is an SVG document is kept here as a vector
//! picture, written back by `usvg`, or drawn before it is encoded as AVIF.
//! The writers draw a vector picture of a book here, and their figures with
//! the same rule for the pictures inside them.

use image::{DynamicImage, RgbImage, RgbaImage};
use image::{ImageFormat, ImageReader};
use resvg::usvg::{ImageHrefResolver, ImageKind};
use resvg::{
    tiny_skia::{IntSize, Pixmap, PremultipliedColorU8, Transform},
    usvg::{self, fontdb},
};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::OnceLock;

#[cfg(svg_pictures)]
mod path_data;

/// What an SVG document may draw from outside itself: a PNG, JPEG, GIF or
/// WebP picture written into it as a `data:` address, whose header declares
/// at most `max_pixels`. A file named by its path is not read, and an SVG
/// document inside another is not drawn.
pub(crate) fn resolver(max_pixels: u64) -> ImageHrefResolver<'static> {
    ImageHrefResolver {
        resolve_data: Box::new(move |_, data, _| raster(data, max_pixels)),
        resolve_string: Box::new(|_, _| None),
    }
}

/// A raster picture by what its bytes are, not by the type its address
/// declares; `None` for anything else or for one that is too large.
fn raster(data: Arc<Vec<u8>>, max_pixels: u64) -> Option<ImageKind> {
    let reader = ImageReader::new(Cursor::new(data.as_slice()))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if u64::from(width) * u64::from(height) > max_pixels {
        return None;
    }
    match format {
        ImageFormat::Png => Some(ImageKind::PNG(data)),
        ImageFormat::Jpeg => Some(ImageKind::JPEG(data)),
        ImageFormat::Gif => Some(ImageKind::GIF(data)),
        ImageFormat::WebP => Some(ImageKind::WEBP(data)),
        _ => None,
    }
}

/// Reads an SVG document; `None` when it is none or has no size.
fn parse(bytes: &[u8], max_pixels: u64, fonts: Arc<fontdb::Database>) -> Option<usvg::Tree> {
    let options = usvg::Options {
        fontdb: fonts,
        image_href_resolver: resolver(max_pixels),
        ..usvg::Options::default()
    };
    usvg::Tree::from_data(bytes, &options).ok()
}

/// The size an SVG document is drawn at: one pixel to a unit of its size,
/// and fewer when that would be more than `max_pixels`, with the same
/// proportions and at least one pixel across. `None` when not even that
/// fits.
fn fit(size: IntSize, max_pixels: u64) -> Option<IntSize> {
    let (width, height) = (u64::from(size.width()), u64::from(size.height()));
    if width * height <= max_pixels {
        return Some(size);
    }
    let (width, height, max) = (
        u128::from(width),
        u128::from(height),
        u128::from(max_pixels),
    );
    let fitted = (max * width / height).isqrt().max(1);
    let fitted_height = (fitted * height / width).max(1);
    IntSize::from_wh(
        u32::try_from(fitted.min(max / fitted_height)).ok()?,
        u32::try_from(fitted_height).ok()?,
    )
}

/// The number of pixels an SVG document is drawn with, read without its
/// fonts; 0 when it cannot be read.
#[cfg(all(svg_pictures, parallel_pictures))]
pub(crate) fn pixels(bytes: &[u8], max_pixels: u64) -> u64 {
    parse(bytes, max_pixels, Arc::default())
        .and_then(|tree| fit(tree.size().to_int_size(), max_pixels))
        .map_or(0, |size| u64::from(size.width()) * u64::from(size.height()))
}

/// Draws an SVG document, with the fonts of the system for its text. A
/// picture without transparency has no alpha channel. `None` when it cannot
/// be read or has no size.
pub(crate) fn draw(bytes: &[u8], max_pixels: u64) -> Option<DynamicImage> {
    let tree = parse(bytes, max_pixels, fonts())?;
    let declared = tree.size();
    let size = fit(declared.to_int_size(), max_pixels)?;
    let mut pixmap = Pixmap::new(size.width(), size.height())?;
    let drawn = size.to_size();
    let transform = Transform::from_scale(
        drawn.width() / declared.width(),
        drawn.height() / declared.height(),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let opaque = pixmap.pixels().iter().all(|pixel| pixel.alpha() == u8::MAX);
    let colours = pixmap.pixels().iter().map(PremultipliedColorU8::demultiply);
    Some(if opaque {
        let bytes = colours
            .flat_map(|c| [c.red(), c.green(), c.blue()])
            .collect();
        DynamicImage::ImageRgb8(RgbImage::from_raw(size.width(), size.height(), bytes)?)
    } else {
        let bytes = colours
            .flat_map(|c| [c.red(), c.green(), c.blue(), c.alpha()])
            .collect();
        DynamicImage::ImageRgba8(RgbaImage::from_raw(size.width(), size.height(), bytes)?)
    })
}

/// An SVG document as a vector picture of a book, and its size: read and
/// written back by `usvg`. What `usvg` writes is a static drawing: scripts,
/// embedded HTML, animation, event attributes and references outside the
/// document are left out, styles and `use` elements resolved, and text drawn
/// as outlines with the fonts of the system, so that a reader shows it as it
/// was meant without those fonts. The data of its paths is written again
/// with relative coordinates, rounded to suit each path ([`path_data`]).
/// The root gets a `viewBox` of its size, so that it scales.
///
/// `None` when it cannot be read, or when it holds a raster picture, which a
/// vector picture may not: such a document is drawn as AVIF instead.
#[cfg(svg_pictures)]
pub(crate) fn vector(bytes: &[u8], max_pixels: u64) -> Option<(String, mbook::Size)> {
    let tree = parse(bytes, max_pixels, fonts())?;
    let options = usvg::WriteOptions {
        indent: usvg::Indent::None,
        attributes_indent: usvg::Indent::None,
        ..usvg::WriteOptions::default()
    };
    let written = tree.to_string(&options);
    if written.contains("<image") {
        return None;
    }
    let size = tree.size();
    let view_box = format!("<svg viewBox=\"0 0 {} {}\" ", size.width(), size.height());
    let pixels = size.to_int_size();
    let size = mbook::Size {
        width: pixels.width(),
        height: pixels.height(),
    };
    let written = path_data::compact(&written);
    Some((written.replacen("<svg ", &view_box, 1), size))
}

/// The fonts of the system, loaded once.
fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    Arc::clone(FONTS.get_or_init(|| {
        let mut fonts = fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    }))
}

#[cfg(test)]
mod tests {
    use super::{IntSize, draw, fit};
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;

    /// An SVG document with a red square of 10 by 10 at the origin, `size`
    /// on its root and `inside` after the square.
    fn svg(size: &str, inside: &str) -> Vec<u8> {
        format!(
            "<?xml version=\"1.0\"?>\n<!-- drawn -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" \
             xmlns:xlink=\"http://www.w3.org/1999/xlink\" {size}>\
             <rect width=\"10\" height=\"10\" fill=\"#ff0000\"/>{inside}</svg>"
        )
        .into_bytes()
    }

    /// A green picture in a format.
    fn green(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let picture = RgbImage::from_pixel(width, height, Rgb([0, 255, 0]));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(picture)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    /// A green PNG.
    fn png(width: u32, height: u32) -> Vec<u8> {
        green(width, height, ImageFormat::Png)
    }

    /// An `<image>` over the square that shows `href`.
    fn image(href: &str) -> String {
        format!("<image width=\"10\" height=\"10\" xlink:href=\"{href}\"/>")
    }

    fn pixel(drawn: &DynamicImage, x: u32, y: u32) -> [u8; 4] {
        drawn.to_rgba8().get_pixel(x, y).0
    }

    #[test]
    fn a_document_is_drawn_one_pixel_to_a_unit_of_its_size() {
        let drawn = draw(&svg("viewBox=\"0 0 14 21\"", ""), u64::MAX).unwrap();
        assert_eq!((drawn.width(), drawn.height()), (14, 21));
        let drawn = draw(
            &svg("width=\"30\" height=\"20\" viewBox=\"0 0 3 2\"", ""),
            u64::MAX,
        );
        let drawn = drawn.unwrap();
        assert_eq!((drawn.width(), drawn.height()), (30, 20));
        assert_eq!(pixel(&drawn, 25, 15), [255, 0, 0, 255]);
    }

    #[test]
    fn an_opaque_drawing_has_no_alpha_channel() {
        let drawn = draw(&svg("viewBox=\"0 0 10 10\"", ""), u64::MAX).unwrap();
        assert!(!drawn.color().has_alpha());
        assert_eq!(pixel(&drawn, 5, 5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_drawing_keeps_its_transparency() {
        let drawn = draw(&svg("viewBox=\"-10 -10 40 40\"", ""), u64::MAX).unwrap();
        assert!(drawn.color().has_alpha());
        assert_eq!(pixel(&drawn, 0, 0)[3], 0);
        assert_eq!(pixel(&drawn, 15, 15), [255, 0, 0, 255]);
    }

    #[test]
    fn a_document_with_more_pixels_than_the_limit_is_drawn_smaller() {
        let drawn = draw(&svg("viewBox=\"0 0 300 200\"", ""), 600).unwrap();
        assert_eq!((drawn.width(), drawn.height()), (30, 20));
        assert_eq!(pixel(&drawn, 0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn a_size_is_fitted_within_the_limit_with_its_proportions() {
        let size = |width, height| IntSize::from_wh(width, height).unwrap();
        assert_eq!(fit(size(30, 20), 600), Some(size(30, 20)));
        assert_eq!(fit(size(300, 200), 600), Some(size(30, 20)));
        assert_eq!(fit(size(u32::MAX, 1), 100), Some(size(100, 1)));
        assert_eq!(fit(size(1, 1000), 10), None);
    }

    #[test]
    fn what_is_no_svg_document_or_has_no_size_is_not_drawn() {
        assert!(draw(b"<p>no</p>", u64::MAX).is_none());
        assert!(draw(&svg("width=\"0\" height=\"10\"", ""), u64::MAX).is_none());
        assert!(draw(&png(4, 4), u64::MAX).is_none());
        assert!(draw(b"", u64::MAX).is_none());
    }

    #[test]
    fn a_picture_written_into_the_document_is_drawn() {
        let href = format!("data:image/png;base64,{}", STANDARD.encode(png(4, 4)));
        let drawn = draw(&svg("viewBox=\"0 0 10 10\"", &image(&href)), u64::MAX).unwrap();
        assert_eq!(pixel(&drawn, 5, 5), [0, 255, 0, 255]);
        // The bytes decide, not the declared type.
        let href = format!("data:image/jpeg;base64,{}", STANDARD.encode(png(4, 4)));
        let drawn = draw(&svg("viewBox=\"0 0 10 10\"", &image(&href)), u64::MAX).unwrap();
        assert_eq!(pixel(&drawn, 5, 5), [0, 255, 0, 255]);
    }

    #[test]
    fn a_written_jpeg_gif_or_webp_is_drawn_and_another_format_is_not() {
        for format in [ImageFormat::Jpeg, ImageFormat::Gif, ImageFormat::WebP] {
            let href = format!(
                "data:image/png;base64,{}",
                STANDARD.encode(green(8, 8, format))
            );
            let drawn = draw(&svg("viewBox=\"0 0 10 10\"", &image(&href)), u64::MAX).unwrap();
            let [red, green, blue, _] = pixel(&drawn, 5, 5);
            assert!(red < 16 && green > 240 && blue < 16, "{format:?}");
        }
        let bmp = STANDARD.encode(green(8, 8, ImageFormat::Bmp));
        let href = format!("data:image/bmp;base64,{bmp}");
        let drawn = draw(&svg("viewBox=\"0 0 10 10\"", &image(&href)), u64::MAX).unwrap();
        assert_eq!(pixel(&drawn, 5, 5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_written_picture_above_the_limit_is_not_drawn() {
        let href = format!("data:image/png;base64,{}", STANDARD.encode(png(40, 40)));
        let drawn = draw(&svg("viewBox=\"0 0 10 10\"", &image(&href)), 100).unwrap();
        assert_eq!(pixel(&drawn, 5, 5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_written_document_or_other_bytes_are_not_drawn() {
        let inner = STANDARD.encode(svg("viewBox=\"0 0 10 10\"", ""));
        let nested = format!("data:image/svg+xml;base64,{inner}");
        let drawn = draw(&svg("viewBox=\"0 0 20 20\"", &image(&nested)), u64::MAX);
        let drawn = drawn.unwrap();
        assert_eq!(pixel(&drawn, 15, 15)[3], 0);
        let text = format!("data:text/plain;base64,{}", STANDARD.encode("plain"));
        let drawn = draw(&svg("viewBox=\"0 0 10 10\"", &image(&text)), u64::MAX).unwrap();
        assert_eq!(pixel(&drawn, 5, 5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_picture_named_by_a_path_is_not_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("p.png");
        std::fs::write(&path, png(4, 4)).unwrap();
        let href = path.display().to_string();
        let drawn = draw(&svg("viewBox=\"0 0 10 10\"", &image(&href)), u64::MAX).unwrap();
        assert_eq!(pixel(&drawn, 5, 5), [255, 0, 0, 255]);
    }
}
