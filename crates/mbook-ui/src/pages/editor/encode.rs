//! Reading a picture file and turning it into a picture of the book, on the
//! background: an SVG document becomes a vector picture, anything else AVIF.

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use mbook_converter::{ConvertLimits, PictureOptions, StoredPicture};
use rust_i18n::t;

use crate::entities::picture::{EncodeOptions, PictureError, encode_avif, is_svg};

/// The largest file that is read: the file is held in memory while it is
/// decoded.
pub(super) const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// What a picture is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// A picture of the book.
    Picture,
    /// The cover, which is a picture too.
    Cover,
    /// A picture of the book that is also put into the chapter being edited,
    /// where the caret is.
    Chapter,
}

/// Where a picture that is being added goes in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placement {
    /// The path of the chapter that was open when the picture was chosen.
    pub(super) chapter: String,
    /// What is read to those who cannot see the picture.
    pub(super) description: String,
}

/// A picture file waiting to be encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Job {
    /// The file the user chose.
    pub(super) file: PathBuf,
    /// What it is for.
    pub(super) target: Target,
    /// The path selected for the picture inside the book.
    pub(super) path: String,
    /// The output options selected for this file.
    pub(super) options: EncodeOptions,
    /// The chapter the picture is put into; `None` for one that only joins
    /// the pictures of the book.
    pub(super) placement: Option<Placement>,
}

impl Job {
    /// The name of the file, without its folders.
    pub(super) fn name(&self) -> String {
        self.file
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }
}

/// Why a file could not be turned into a picture of the book.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub(super) enum FileError {
    /// The file could not be read.
    #[error("the file could not be read")]
    Read(#[source] io::Error),
    /// The file is larger than [`MAX_FILE_BYTES`].
    #[error("the file has {len} bytes, more than the {limit} allowed")]
    TooLarge {
        /// The size of the file.
        len: u64,
        /// The limit.
        limit: u64,
    },
    /// The picture could not be decoded or encoded.
    #[error("the picture could not be used")]
    Picture(#[source] PictureError),
    /// The file starts as an SVG document but cannot be read or drawn as
    /// one.
    #[error("the SVG document could not be read")]
    Drawing,
}

/// Reads a file and returns it as a picture of the book. It blocks: run it
/// on the background.
///
/// An SVG document, told by its first bytes, is made a vector picture by the
/// rule of the converter ([`StoredPicture::from_svg`]): written back as a
/// static drawing, or drawn as AVIF when it holds a raster picture or when
/// `vectors` is `false`, as for the cover. Any other file is encoded as AVIF
/// with `options`.
///
/// # Errors
///
/// [`FileError::Read`] when the file cannot be read, [`FileError::TooLarge`]
/// above [`MAX_FILE_BYTES`], [`FileError::Drawing`] for an SVG document that
/// cannot be read and [`FileError::Picture`] when its content is not a
/// picture that can be used.
pub(super) fn encode_file(
    path: &Path,
    options: EncodeOptions,
    vectors: bool,
) -> Result<StoredPicture, FileError> {
    let file = File::open(path).map_err(FileError::Read)?;
    let len = file.metadata().map_err(FileError::Read)?.len();
    if len > MAX_FILE_BYTES {
        return Err(FileError::TooLarge {
            len,
            limit: MAX_FILE_BYTES,
        });
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(FileError::Read)?;
    if !is_svg(&bytes) {
        return encode_avif(&bytes, options)
            .map(StoredPicture::Avif)
            .map_err(FileError::Picture);
    }
    let mut drawing = PictureOptions::default();
    drawing.quality = options.quality;
    drawing.speed = options.speed;
    drawing.vectors = vectors;
    let mut limits = ConvertLimits::default();
    limits.max_picture_pixels = options.max_pixels;
    StoredPicture::from_svg(&bytes, drawing, &limits).ok_or(FileError::Drawing)
}

/// Words for what went wrong with a file, at the control that took it.
pub(super) fn words(name: &str, error: &FileError) -> String {
    let reason = match error {
        FileError::Read(source) => t!("editor.file.unreadable", source = source),
        FileError::TooLarge { .. } => t!("editor.file.too_large"),
        FileError::Picture(PictureError::UnsupportedFormat) => t!("editor.file.unsupported"),
        FileError::Picture(PictureError::TooManyPixels { .. }) => {
            t!("editor.file.too_many_pixels")
        }
        FileError::Picture(_) | FileError::Drawing => t!("editor.file.damaged"),
    };
    t!("editor.file.not_added", name = name, reason = reason).into_owned()
}
