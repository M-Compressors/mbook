//! An SVG document made into a picture of a book outside a conversion, with
//! `StoredPicture::from_svg`.
#![cfg(any(feature = "epub", feature = "html"))]

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::{ImageFormat, Rgba, RgbaImage};
use mbook_converter::mbook::{Book, PictureFormat, Size};
use mbook_converter::{ConvertLimits, PictureOptions, StoredPicture};
use std::io::Cursor;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A drawing of 30 by 20 CSS pixels with a script and an event attribute.
const SCRIPTED: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20">
  <script>steal()</script>
  <rect width="30" height="20" fill="teal" onclick="steal()"/>
</svg>"#;

fn stored(svg: &str, options: PictureOptions) -> Option<StoredPicture> {
    StoredPicture::from_svg(svg.as_bytes(), options, &ConvertLimits::default())
}

/// A drawing of 14 by 21 units that holds a PNG picture.
fn with_raster_picture() -> Result<String, Box<dyn std::error::Error>> {
    let mut png = Cursor::new(Vec::new());
    RgbaImage::from_pixel(4, 4, Rgba([200, 0, 0, 255])).write_to(&mut png, ImageFormat::Png)?;
    let png = STANDARD.encode(png.get_ref());
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         viewBox=\"0 0 14 21\"><image width=\"10\" height=\"10\" \
         xlink:href=\"data:image/png;base64,{png}\"/></svg>"
    ))
}

#[test]
fn a_drawing_is_kept_as_a_static_vector_picture_of_its_size() -> Outcome {
    let Some(StoredPicture::Svg { svg, size }) = stored(SCRIPTED, PictureOptions::default()) else {
        return Err("a drawing without a raster picture stays a vector picture".into());
    };
    assert_eq!(
        size,
        Size {
            width: 30,
            height: 20
        }
    );
    assert!(svg.starts_with("<svg viewBox=\"0 0 30 20\""), "{svg}");
    assert!(!svg.contains("script") && !svg.contains("onclick"), "{svg}");
    let mut book = Book::new("Shapes", "en")?;
    let picture = book.add_svg("img/rect.svg", svg, size)?;
    assert_eq!(picture.format(), PictureFormat::Svg);
    Ok(())
}

#[test]
fn the_paths_of_a_drawing_are_written_with_relative_coordinates() -> Outcome {
    let source = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 985 1487">
  <path d="M0 743.55v743.73h985.81v-1487.48h-985.81zM7.31 4.76l6.24 7.98"/>
</svg>"#;
    let Some(StoredPicture::Svg { svg, .. }) = stored(source, PictureOptions::default()) else {
        return Err("a drawing without a raster picture stays a vector picture".into());
    };
    assert!(
        svg.contains(" d=\"m0 743.55v743.73h985.81v-1487.48h-985.81zm7.31-738.79 6.24 7.98\""),
        "{svg}"
    );
    Ok(())
}

#[test]
fn a_drawing_that_holds_a_raster_picture_is_drawn_as_avif() -> Outcome {
    let picture = stored(&with_raster_picture()?, PictureOptions::default());
    let Some(StoredPicture::Avif(avif)) = picture else {
        return Err(format!("drawn as AVIF, not {picture:?}").into());
    };
    let mut book = Book::new("Mixed", "en")?;
    let size = book.add_picture("img/mixed.avif", avif)?.size();
    assert_eq!(
        size,
        Size {
            width: 14,
            height: 21
        }
    );
    Ok(())
}

#[test]
fn every_drawing_is_drawn_as_avif_when_vectors_are_off() {
    let mut off = PictureOptions::default();
    off.vectors = false;
    let picture = stored(SCRIPTED, off);
    assert!(
        matches!(picture, Some(StoredPicture::Avif(_))),
        "{picture:?}"
    );
}

#[test]
fn bytes_that_are_no_drawing_give_nothing() {
    for bytes in ["", "not a drawing", "<html><body/></html>"] {
        assert_eq!(stored(bytes, PictureOptions::default()), None, "{bytes}");
    }
}

#[test]
fn the_extension_follows_the_format() {
    let size = Size {
        width: 1,
        height: 1,
    };
    let svg = StoredPicture::Svg {
        svg: String::new(),
        size,
    };
    assert_eq!(
        (StoredPicture::Avif(Vec::new()).extension(), svg.extension()),
        ("avif", "svg")
    );
}
