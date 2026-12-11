//! Pictures as an agent gives and asks for them: a file, base64 or SVG in,
//! PNG out. An SVG document goes in as a vector picture, by the rule of the
//! converter; anything else as AVIF.

use std::io::Cursor;
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use image::{ImageFormat, RgbaImage};
use mbook_converter::{ConvertLimits, PictureOptions, StoredPicture};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::entities::picture::{EncodeOptions, PictureError, decode_picture, encode_avif, is_svg};
use crate::features::edit_book::agent::error::AgentError;

/// The largest file that is read.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// The largest side `view_picture` gives.
pub(crate) const MAX_VIEW: u32 = 2048;

/// Where a picture comes from.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Source {
    /// A file on this computer, by its absolute path.
    File {
        /// The absolute path.
        file: PathBuf,
    },
    /// The bytes of a picture in base64.
    Base64 {
        /// The bytes in base64 with padding.
        base64: String,
        /// `image/png`, `image/jpeg` and the like.
        #[serde(default)]
        media_type: Option<String>,
    },
    /// An SVG document, kept as a vector picture.
    Svg {
        /// The document.
        svg: String,
    },
}

impl Source {
    /// The name of the file it came from, for the path of the picture.
    pub(crate) fn name(&self) -> Option<String> {
        match self {
            Self::File { file } => file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
            Self::Base64 { .. } | Self::Svg { .. } => None,
        }
    }
}

/// How a picture is encoded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Encoding {
    pub(crate) quality: Option<u8>,
    pub(crate) max_width: Option<u32>,
    pub(crate) max_height: Option<u32>,
}

/// The picture in the form the book stores it. Runs on the pool: it reads,
/// decodes and encodes.
///
/// An SVG document, given as such or as the bytes of a file or of base64,
/// is a vector picture written back by `usvg` as a static drawing; it is
/// drawn as AVIF at its own size when it holds a raster picture, or when it
/// is the `cover`. The quality of `encoding` applies to that AVIF, and its
/// largest size only to pictures of other formats.
pub(crate) fn encode(
    source: &Source,
    encoding: Encoding,
    cover: bool,
) -> Result<StoredPicture, AgentError> {
    let bytes = match source {
        Source::File { file } => {
            if !file.is_absolute() {
                return Err(AgentError::InvalidArguments(format!(
                    "{} is not an absolute path",
                    file.display()
                )));
            }
            let length = std::fs::metadata(file)
                .map_err(|error| AgentError::Io(format!("{}: {error}", file.display())))?
                .len();
            if length > MAX_FILE_BYTES {
                return Err(AgentError::Limit(format!(
                    "a picture file of at most {MAX_FILE_BYTES} bytes"
                )));
            }
            std::fs::read(file)
                .map_err(|error| AgentError::Io(format!("{}: {error}", file.display())))?
        }
        Source::Base64 { base64, .. } => STANDARD.decode(base64.trim()).map_err(|error| {
            AgentError::InvalidPicture(format!("the base64 is not valid: {error}"))
        })?,
        Source::Svg { svg } => svg.clone().into_bytes(),
    };
    let mut options = EncodeOptions::default();
    if let Some(quality) = encoding.quality {
        options.quality = quality;
    }
    if is_svg(&bytes) {
        let mut drawing = PictureOptions::default();
        drawing.quality = options.quality;
        drawing.vectors = !cover;
        let mut limits = ConvertLimits::default();
        limits.max_picture_pixels = options.max_pixels;
        return StoredPicture::from_svg(&bytes, drawing, &limits)
            .ok_or_else(|| AgentError::InvalidPicture("the SVG cannot be read".into()));
    }
    options.resolution = (encoding.max_width, encoding.max_height);
    encode_avif(&bytes, options)
        .map(StoredPicture::Avif)
        .map_err(|error| picture_error(&error))
}

/// An error of a picture as the agent is told it.
fn picture_error(error: &PictureError) -> AgentError {
    AgentError::InvalidPicture(crate::features::edit_book::agent::error::chain(error))
}

/// A picture of a book, an AVIF file or an SVG document, as PNG, no larger
/// than `max_side` on either side.
pub(crate) fn png(picture: &[u8], max_side: u32) -> Result<Vec<u8>, AgentError> {
    let bitmap = decode_picture(picture, EncodeOptions::default().max_pixels)
        .map_err(|error| picture_error(&error))?;
    let max_side = max_side.clamp(1, MAX_VIEW);
    let (width, height) = (bitmap.width(), bitmap.height());
    let bitmap = if width.max(height) > max_side {
        let scale = f64::from(max_side) / f64::from(width.max(height));
        let fit = |side: u32| {
            // The result is at most `max_side`, which fits `u32`.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a side scaled down stays between 1 and the side it was"
            )]
            let fitted = (f64::from(side) * scale).round().max(1.0) as u32;
            fitted
        };
        bitmap.resize(fit(width), fit(height))
    } else {
        bitmap
    };
    let image = RgbaImage::from_raw(bitmap.width(), bitmap.height(), bitmap.into_rgba())
        .ok_or_else(|| AgentError::InvalidPicture("the picture has no pixels".into()))?;
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|error| AgentError::InvalidPicture(error.to_string()))?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: &[u8] = include_bytes!("../../../../mbook/tests/fixtures/plain.avif");
    const SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'><rect width='40' height='20' fill='red'/></svg>";

    fn size(png: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(png).unwrap();
        (image.width(), image.height())
    }

    /// The AVIF file a source is encoded as; it fails for a vector picture.
    fn avif(source: &Source, encoding: Encoding) -> Vec<u8> {
        match encode(source, encoding, false).unwrap() {
            StoredPicture::Avif(avif) => avif,
            other @ StoredPicture::Svg { .. } => panic!("not AVIF: {other:?}"),
        }
    }

    /// A PNG file of 40 by 20 red pixels.
    fn red_png() -> Vec<u8> {
        let image = RgbaImage::from_pixel(40, 20, image::Rgba([255, 0, 0, 255]));
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn an_svg_is_kept_as_a_vector_picture_of_its_size() {
        let source = Source::Svg { svg: SVG.into() };
        let Ok(StoredPicture::Svg { svg, size: drawn }) =
            encode(&source, Encoding::default(), false)
        else {
            panic!("an SVG document stays a vector picture");
        };
        assert_eq!((drawn.width, drawn.height), (40, 20));
        assert_eq!(size(&png(svg.as_bytes(), 1024).unwrap()), (40, 20));
    }

    #[test]
    fn an_svg_file_is_kept_as_a_vector_picture_too() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("map.svg");
        std::fs::write(&file, SVG).unwrap();
        let picture = encode(&Source::File { file }, Encoding::default(), false).unwrap();
        assert!(matches!(picture, StoredPicture::Svg { .. }), "{picture:?}");
    }

    #[test]
    fn an_svg_for_the_cover_is_drawn_as_avif_at_its_size() {
        let source = Source::Svg { svg: SVG.into() };
        let Ok(StoredPicture::Avif(avif)) = encode(&source, Encoding::default(), true) else {
            panic!("a cover is AVIF");
        };
        assert_eq!(size(&png(&avif, 1024).unwrap()), (40, 20));
    }

    #[test]
    fn a_picture_in_base64_is_encoded_within_the_size_asked() {
        let source = Source::Base64 {
            base64: STANDARD.encode(red_png()),
            media_type: Some("image/png".into()),
        };
        let encoding = Encoding {
            max_width: Some(20),
            ..Encoding::default()
        };
        assert_eq!(
            size(&png(&avif(&source, encoding), 1024).unwrap()),
            (20, 10)
        );
    }

    #[test]
    fn a_file_is_read_by_its_absolute_path() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.avif");
        std::fs::write(&file, PICTURE).unwrap();
        let source = Source::File { file: file.clone() };
        assert_eq!(source.name().as_deref(), Some("a.avif"));
        assert_eq!(avif(&source, Encoding::default()), PICTURE);
        let relative = Source::File {
            file: PathBuf::from("a.avif"),
        };
        assert_eq!(
            encode(&relative, Encoding::default(), false).map_err(|e| e.code()),
            Err("invalid_arguments")
        );
        let missing = Source::File {
            file: folder.path().join("missing.png"),
        };
        assert_eq!(
            encode(&missing, Encoding::default(), false).map_err(|e| e.code()),
            Err("io")
        );
    }

    #[test]
    fn what_is_no_picture_is_refused() {
        let broken = Source::Base64 {
            base64: "%%%".into(),
            media_type: None,
        };
        assert_eq!(
            encode(&broken, Encoding::default(), false).map_err(|e| e.code()),
            Err("invalid_picture")
        );
        let text = Source::Base64 {
            base64: STANDARD.encode("hello"),
            media_type: None,
        };
        assert_eq!(
            encode(&text, Encoding::default(), false).map_err(|e| e.code()),
            Err("invalid_picture")
        );
        let svg = Source::Svg {
            svg: "<nope".into(),
        };
        assert_eq!(
            encode(&svg, Encoding::default(), false).map_err(|e| e.code()),
            Err("invalid_picture")
        );
    }

    #[test]
    fn a_vector_picture_of_a_book_is_given_as_png() {
        assert_eq!(size(&png(SVG.as_bytes(), 1024).unwrap()), (40, 20));
        assert_eq!(size(&png(SVG.as_bytes(), 10).unwrap()), (10, 5));
    }

    #[test]
    fn a_large_picture_is_given_no_larger_than_asked() {
        let source = Source::Base64 {
            base64: STANDARD.encode(red_png()),
            media_type: None,
        };
        assert_eq!(
            size(&png(&avif(&source, Encoding::default()), 10).unwrap()),
            (10, 5)
        );
        assert_eq!(
            png(b"nope", 10).map_err(|e| e.code()),
            Err("invalid_picture")
        );
    }

    #[test]
    fn the_three_sources_are_told_apart_by_their_fields() {
        let file: Source = serde_json::from_str(r#"{"file": "/x/a.png"}"#).unwrap();
        assert!(matches!(file, Source::File { .. }));
        let svg: Source = serde_json::from_str(r#"{"svg": "<svg/>"}"#).unwrap();
        assert!(matches!(svg, Source::Svg { .. }));
        let bytes: Source = serde_json::from_str(r#"{"base64": "AA=="}"#).unwrap();
        assert!(matches!(
            bytes,
            Source::Base64 {
                media_type: None,
                ..
            }
        ));
    }

    #[test]
    fn a_file_larger_than_the_limit_is_not_read() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("huge.png");
        std::fs::File::create(&file)
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        let source = Source::File { file };
        assert_eq!(
            encode(&source, Encoding::default(), false).map_err(|e| e.code()),
            Err("limit")
        );
    }

    #[test]
    fn a_quality_is_given_to_the_encoder() {
        let low = Encoding {
            quality: Some(10),
            ..Encoding::default()
        };
        let source = Source::Base64 {
            base64: STANDARD.encode(red_png()),
            media_type: None,
        };
        let high = avif(&source, Encoding::default());
        let low = avif(&source, low);
        assert_eq!(low.get(4..8), Some(&b"ftyp"[..]));
        assert_ne!(low, high);
    }

    #[test]
    fn an_svg_without_a_size_is_refused() {
        let svg = Source::Svg {
            svg: "<svg xmlns='http://www.w3.org/2000/svg' width='0' height='0'/>".into(),
        };
        assert_eq!(
            encode(&svg, Encoding::default(), false).map_err(|e| e.code()),
            Err("invalid_picture")
        );
    }
}
