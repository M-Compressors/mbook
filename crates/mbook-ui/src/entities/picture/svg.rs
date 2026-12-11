//! Drawing the vector pictures of a book: SVG documents, drawn with `resvg`.
//!
//! A book stores a picture as an AVIF file or as an SVG document; the reader,
//! the editor and the agents decode both through [`decode_picture`] and
//! [`decode_fitted`], which tell them apart by their first bytes.

use std::sync::{Arc, OnceLock};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, fontdb};

use super::bitmap::Bitmap;
use super::decode::decode_avif;
use super::error::{PictureError, check_pixels};

/// The fonts of the system, loaded once, for a drawing that still has text.
pub(crate) fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    Arc::clone(FONTS.get_or_init(|| {
        let mut fonts = fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    }))
}

/// Whether the bytes are an SVG document: after a byte order mark and white
/// space, they start with `<`. An AVIF file starts with the length of its
/// first box, never with `<`.
pub(crate) fn is_svg(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    text.trim_ascii_start().first() == Some(&b'<')
}

/// Decodes a picture of a book at its own size: an AVIF file, or an SVG
/// document drawn at the size it declares, smaller when that has more than
/// `max_pixels` pixels.
///
/// # Errors
///
/// The errors of [`decode_avif`], and [`PictureError::Undecodable`] for an
/// SVG document that cannot be read or has no size.
#[cfg(any(test, not(target_os = "android")))]
pub(crate) fn decode_picture(bytes: &[u8], max_pixels: u64) -> Result<Bitmap, PictureError> {
    if !is_svg(bytes) {
        return decode_avif(bytes, max_pixels);
    }
    let tree = parse(bytes)?;
    let size = tree.size();
    let pixels = f64::from(size.width()) * f64::from(size.height());
    // `max_pixels` is far below the 2^52 that `f64` holds exactly.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a limit of pixels is far below 2^52"
    )]
    let limit = max_pixels as f64;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a scale between 0 and 1 fits f32"
    )]
    let scale = (limit / pixels).sqrt().min(1.0) as f32;
    let fit = |length: f32| {
        // A side scaled down stays a positive number of pixels.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the side is between 1 and the declared side, which fits u32"
        )]
        let pixels = (length * scale).floor().max(1.0) as u32;
        pixels
    };
    draw(&tree, fit(size.width()), fit(size.height()), max_pixels)
}

/// Decodes a picture of a book at `width` by `height` pixels: an AVIF file is
/// decoded and scaled, an SVG document is drawn at that size.
///
/// # Errors
///
/// As [`decode_picture`], and [`PictureError::TooManyPixels`] when the size
/// asked for has more than `max_pixels` pixels.
pub(crate) fn decode_fitted(
    bytes: &[u8],
    (width, height): (u32, u32),
    max_pixels: u64,
) -> Result<Bitmap, PictureError> {
    if is_svg(bytes) {
        draw(&parse(bytes)?, width, height, max_pixels)
    } else {
        Ok(decode_avif(bytes, max_pixels)?.resize(width, height))
    }
}

/// Reads an SVG document of a book.
///
/// The document comes from a file that may have been made to attack its
/// reader, so its `image` elements resolve to nothing: by default `usvg`
/// reads any file of the computer that one names by its path. RFC 0001 does
/// not allow a raster picture in a vector picture either, so one written
/// into the document as a `data:` address is not drawn.
fn parse(svg: &[u8]) -> Result<usvg::Tree, PictureError> {
    let options = usvg::Options {
        fontdb: fonts(),
        resources_dir: None,
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    usvg::Tree::from_data(svg, &options).map_err(PictureError::undecodable)
}

/// Draws a drawing stretched to `width` by `height` pixels.
fn draw(
    tree: &usvg::Tree,
    width: u32,
    height: u32,
    max_pixels: u64,
) -> Result<Bitmap, PictureError> {
    check_pixels(width, height, max_pixels)?;
    let mut pixmap = Pixmap::new(width.max(1), height.max(1))
        .ok_or_else(|| PictureError::Undecodable("the picture has no pixels".into()))?;
    let size = tree.size();
    // The size of a pixel map fits f32 well enough to scale by.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a side of a picture is far below 2^24"
    )]
    let (sx, sy) = (
        pixmap.width() as f32 / size.width(),
        pixmap.height() as f32 / size.height(),
    );
    resvg::render(tree, Transform::from_scale(sx, sy), &mut pixmap.as_mut());
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    Bitmap::from_rgba(pixmap.width(), pixmap.height(), rgba)
        .ok_or_else(|| PictureError::Undecodable("the picture has no pixels".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &[u8] = b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 20'>\
        <rect width='20' height='20' fill='#f00'/></svg>";
    const AVIF: &[u8] = include_bytes!("../../../../mbook/tests/fixtures/plain.avif");

    #[test]
    fn an_svg_document_is_told_from_an_avif_file() {
        assert!(is_svg(SVG));
        assert!(is_svg(b"\xef\xbb\xbf \n<?xml version='1.0'?><svg/>"));
        assert!(!is_svg(AVIF));
        assert!(!is_svg(b""));
    }

    #[test]
    fn a_drawing_is_drawn_at_its_size_with_straight_colours() {
        let bitmap = decode_picture(SVG, 1_000_000).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (40, 20));
        assert_eq!(&bitmap.rgba()[..4], &[255, 0, 0, 255]);
        // The right half is not drawn on, so it stays transparent.
        assert_eq!(bitmap.rgba()[39 * 4 + 3], 0);
    }

    #[test]
    fn a_drawing_with_too_many_pixels_is_drawn_smaller() {
        let bitmap = decode_picture(SVG, 200).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (20, 10));
    }

    #[test]
    fn a_drawing_is_drawn_at_the_size_asked() {
        let bitmap = decode_fitted(SVG, (80, 40), 1_000_000).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (80, 40));
        let error = decode_fitted(SVG, (80, 40), 100).unwrap_err();
        assert!(matches!(
            error,
            PictureError::TooManyPixels {
                pixels: 3200,
                limit: 100
            }
        ));
    }

    #[test]
    fn an_avif_file_is_decoded_and_scaled() {
        let own = decode_picture(AVIF, 1_000_000).unwrap();
        let fitted = decode_fitted(AVIF, (7, 5), 1_000_000).unwrap();
        assert!(own.width() > 0);
        assert_eq!((fitted.width(), fitted.height()), (7, 5));
    }

    #[test]
    fn a_drawing_reads_no_file_and_draws_no_raster_picture() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("red.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]))
            .save(&file)
            .unwrap();
        let named = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'>\
             <image width='4' height='4' href='{}'/></svg>",
            file.display()
        );
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let written = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'>\
             <image width='4' height='4' href='data:image/png;base64,{}'/></svg>",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png)
        );
        for svg in [named, written] {
            let bitmap = decode_picture(svg.as_bytes(), 1_000_000).unwrap();
            assert!(bitmap.rgba().iter().all(|&byte| byte == 0), "{svg}");
        }
    }

    #[test]
    fn a_broken_document_is_undecodable() {
        let error = decode_picture(b"<nope", 1_000_000).unwrap_err();
        assert!(matches!(error, PictureError::Undecodable(_)));
        assert!(std::error::Error::source(&error).is_some());
    }
}
