//! Limits and options for reading and writing.

/// Bounds applied before memory is allocated from lengths found in a file.
///
/// The struct is non-exhaustive: start from [`Limits::default`] and change
/// the fields that matter.
///
/// # Examples
///
/// ```
/// let mut limits = mbook::Limits::default();
/// limits.max_file_bytes = 1 << 30;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    /// The largest number of resources in one file. The default is 1,000,000.
    pub max_resources: usize,
    /// The largest decoded size of one chapter or picture. The default is
    /// 64 MiB.
    pub max_resource_bytes: u64,
    /// The largest file. The default is 16 GiB.
    pub max_file_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_resources: 1_000_000,
            max_resource_bytes: 64 << 20,
            max_file_bytes: 16 << 30,
        }
    }
}

/// How a book is read. Start from [`ReadOptions::default`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReadOptions {
    /// Bounds on what a file may ask for.
    pub limits: Limits,
}

/// How a book is written. Start from [`WriteOptions::default`].
///
/// # Examples
///
/// ```
/// let mut options = mbook::WriteOptions::default();
/// // Every chapter, diagram and formula in a frame of its own.
/// options.text_block_size = 0;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WriteOptions {
    /// The compression level for tables and text; `None` uses the default
    /// of the compressor, which is 6. The default is 16. AVIF pictures are
    /// always stored.
    pub level: Option<i32>,
    /// The largest decoded size of a text block in bytes. Consecutive
    /// chapters are compressed together in blocks of up to this size, and so
    /// are the diagrams, formulas and SVG pictures, which makes the text of a
    /// book of short chapters much smaller; a reader then decodes a whole
    /// block to show one chapter of it. A resource larger than this is a
    /// block of its own.
    ///
    /// Zero gives every chapter, diagram, formula and SVG picture a frame of
    /// its own, as files written before text blocks had. The size is never larger than
    /// the resource limit. The default is 256 KiB.
    pub text_block_size: u64,
    /// Bounds the written file must stay within.
    pub limits: Limits,
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self {
            level: Some(16),
            text_block_size: 256 << 10,
            limits: Limits::default(),
        }
    }
}
