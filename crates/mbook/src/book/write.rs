//! Checking a book and writing it out.

use super::{Book, Chapter, Diagram, Formula, Picture, PictureData, Slot, Toc, TocItem};
use crate::analysis::{Heading, Reference, ReferenceKind};
use crate::container::{self, Writer};
use crate::error::{Error, Problem, ProblemKind, Problems, ResolveError, Result};
use crate::format::{
    KIND_ANCHORS, KIND_BLOCK, KIND_DIAGRAM, KIND_FORMULA, KIND_LANDMARKS, KIND_PICTURE,
    KIND_SERVICE, KIND_TEXT, KIND_VECTOR, SERVICE_COUNT,
};
use crate::link::{self, Parsed};
use crate::options::{Limits, WriteOptions};
use crate::tables::{self, AnchorRow, LandmarkRow, ResourceRow, Tables, TocRow};
use crate::text;
use crate::types::PictureFormat;
use std::io::Write;
use std::path::Path;

/// One resource after the five fixed ones.
enum Content<'a> {
    /// The landmarks of the book, with every target resolved.
    Landmarks(Vec<LandmarkRow>),
    /// The anchor table of a chapter, which is the next resource.
    Anchors(&'a Chapter),
    Chapter(&'a Chapter),
    Picture(&'a Picture),
    Diagram(&'a Diagram),
    Formula(&'a Formula),
    /// A text block: the texts of the resources after it that it holds.
    Block(Vec<&'a str>),
}

/// A resource in file order, and whether a text block holds it.
struct Placed<'a> {
    content: Content<'a>,
    held: bool,
}

/// What a check works out and writing then uses: the four tables and the
/// resources in file order.
struct Layout<'a> {
    tables: Tables,
    contents: Vec<Placed<'a>>,
}

/// A resource number or an offset; both fit once the limits are checked.
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// A problem that belongs to the book as a whole.
fn whole_book(kind: ProblemKind) -> Problem {
    Problem {
        path: None,
        offset: None,
        kind,
    }
}

/// Checking and saving a book.
impl Book {
    /// Checks the rules that connect the parts of a book, without writing it.
    ///
    /// # Errors
    ///
    /// Every problem found, not only the first: links and pictures that lead
    /// nowhere, raw HTML, a cover that is not an AVIF picture of the book,
    /// contents items that do not resolve, a diagram or a formula without a
    /// source.
    pub fn check(&self) -> Result<(), Problems> {
        self.layout(0).map(drop)
    }

    /// Writes the book with the default options.
    ///
    /// # Errors
    ///
    /// As [`write_with`](Self::write_with).
    pub fn write(&self, writer: impl Write) -> Result<()> {
        self.write_with(writer, &WriteOptions::default())
    }

    /// Writes the book as one mbook file.
    ///
    /// The book is checked first, and nothing is written if the check fails.
    /// Writing the same book twice with the same options gives the same
    /// bytes. The landmarks come first, when the book has any, then the
    /// cover, then the chapters in reading order,
    /// each after its anchor table when it has extra anchors, then the other
    /// AVIF pictures, the diagrams, the formulas and the SVG pictures.
    ///
    /// Unless [`WriteOptions::text_block_size`] is zero, consecutive
    /// chapters are packed into text blocks of up to that size, and so are
    /// the diagrams, the formulas and the SVG pictures, which are text too;
    /// a resource larger than that is a block of its own.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] with every problem [`check`](Self::check) finds;
    /// the sink fails; a limit of `options` is exceeded.
    pub fn write_with(&self, writer: impl Write, options: &WriteOptions) -> Result<()> {
        let block_size = options
            .text_block_size
            .min(options.limits.max_resource_bytes);
        let layout = self.layout(block_size)?;
        layout.check_limits(&options.limits)?;
        let mut compressor = container::compressor(options)?;
        let mut out = Writer::new(&mut compressor, writer)?;
        out.header()?;
        out.table(&layout.tables.meta_columns()?)?;
        out.table(&layout.tables.resource_columns()?)?;
        out.table(&layout.tables.toc_columns()?)?;
        out.table(&layout.tables.anchor_columns()?)?;
        // A resource that a block holds is written as a part of the block.
        for placed in layout.contents.iter().filter(|placed| !placed.held) {
            match &placed.content {
                Content::Landmarks(rows) => out.table(&tables::landmark_columns(rows)?)?,
                Content::Anchors(chapter) => {
                    out.table(&tables::chapter_anchor_columns(&chapter.extra_anchors)?)?;
                }
                Content::Chapter(chapter) => out.text(&chapter.text)?,
                // An AVIF file is entropy-coded already; an SVG document is
                // text, and compresses as text does.
                Content::Picture(picture) => match &picture.data {
                    PictureData::Avif(data) => out.stored(data)?,
                    PictureData::Svg(svg) => out.compressed(svg.as_bytes())?,
                },
                Content::Diagram(diagram) => out.text(&diagram.source)?,
                Content::Formula(formula) => out.text(&formula.source)?,
                Content::Block(texts) => out.table(&tables::block_columns(texts)?)?,
            }
        }
        out.finish()
    }

    /// Writes the book to a file.
    ///
    /// The book is written to a temporary file next to `path`, which is then
    /// renamed into place, so an interrupted save leaves the previous file
    /// intact. `path` may be the file the book was loaded from.
    ///
    /// # Errors
    ///
    /// As [`write`](Self::write), or the file cannot be created or renamed.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let folder = path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut builder = tempfile::Builder::new();
        builder.prefix(".mbook-").suffix(".tmp");
        // A temporary file is private by default; a book is an ordinary
        // file, left to the umask like any other the program creates.
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        // The temporary file removes itself unless it is renamed into place.
        let mut file = builder.tempfile_in(folder)?;
        self.write(file.as_file_mut())?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|failure| failure.error)?;
        Ok(())
    }

    /// Checks the book and lays it out as it will be written, with text
    /// blocks of up to `block_size` bytes; none when it is zero.
    fn layout(&self, block_size: u64) -> Result<Layout<'_>, Problems> {
        let mut problems = Vec::new();
        // A cover is an AVIF picture.
        let cover = self.meta.cover().map(|path| match self.slots.get(path) {
            Some(Slot::Picture(index))
                if self
                    .pictures
                    .get(*index)
                    .is_some_and(|picture| picture.format() == PictureFormat::Avif) =>
            {
                Some(*index)
            }
            _ => None,
        });
        if cover == Some(None) {
            problems.push(whole_book(ProblemKind::MissingCover));
        }
        let cover = cover.flatten();
        // The landmarks, when there are any, take the first number after the
        // fixed resources, and the cover the next; chapters follow in
        // reading order, each after its anchor table when it has one, and
        // the first chapter of a text block after the block.
        let has_landmarks = !self.landmarks.is_empty();
        let chapter_blocks = blocks(
            self.chapters.iter().map(|chapter| chapter.text.len()),
            block_size,
        );
        let mut next = SERVICE_COUNT + usize::from(has_landmarks) + usize::from(cover.is_some());
        let numbers: Vec<u32> = self
            .chapters
            .iter()
            .zip(&chapter_blocks)
            .map(|(chapter, starts_block)| {
                next += usize::from(*starts_block);
                next += usize::from(!chapter.extra_anchors.is_empty());
                next += 1;
                to_u32(next - 1)
            })
            .collect();
        let number_of = |chapter: usize| numbers.get(chapter).copied().unwrap_or(u32::MAX);

        let headings: Vec<Vec<Heading>> = self
            .chapters
            .iter()
            .map(|chapter| self.check_chapter(chapter, &mut problems))
            .collect();
        let toc = match &self.toc {
            Toc::FromHeadings { max_level } => {
                self.toc_from_headings(*max_level, &headings, number_of)
            }
            Toc::Explicit(items) => self.toc_from_items(items, number_of, &mut problems),
        };
        let landmarks = self.landmark_rows(number_of, &mut problems);
        let sources = self
            .diagrams
            .iter()
            .map(|diagram| (&diagram.path, &diagram.source))
            .chain(
                self.formulas
                    .iter()
                    .map(|formula| (&formula.path, &formula.source)),
            );
        for (path, source) in sources {
            check_source(path, source, &mut problems);
        }
        Problems::none_or(problems)?;

        let landmarks = has_landmarks.then_some(landmarks);
        let contents = self.contents(landmarks, cover, &chapter_blocks, block_size);
        let service = (0..SERVICE_COUNT).map(|_| ResourceRow {
            kind: KIND_SERVICE,
            path: String::new(),
            width: 0,
            height: 0,
            length: 0,
        });
        let tables = Tables {
            meta: self
                .meta
                .iter()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect(),
            resources: service.chain(contents.iter().map(Placed::row)).collect(),
            toc,
            anchors: (0..)
                .zip(&self.chapters)
                .flat_map(|(index, chapter)| {
                    chapter.anchors.iter().map(move |anchor| AnchorRow {
                        resource: number_of(index),
                        offset: anchor.offset,
                        name: anchor.name.clone(),
                    })
                })
                .collect(),
        };
        Ok(Layout { tables, contents })
    }

    /// The resources after the five fixed ones, in file order: the
    /// landmarks, the cover, the chapters, the other AVIF pictures, the
    /// diagrams, the formulas and the SVG pictures, with text blocks where
    /// `chapter_blocks` and `block_size` put them. The cover is an AVIF
    /// picture.
    fn contents(
        &self,
        landmarks: Option<Vec<LandmarkRow>>,
        cover: Option<usize>,
        chapter_blocks: &[bool],
        block_size: u64,
    ) -> Vec<Placed<'_>> {
        let pictures = || (0..).zip(&self.pictures);
        let own = |content| Placed {
            content,
            held: false,
        };
        let mut contents: Vec<Placed<'_>> = landmarks
            .map(|rows| own(Content::Landmarks(rows)))
            .into_iter()
            .chain(
                pictures()
                    .filter(|(index, _)| Some(*index) == cover)
                    .map(|(_, picture)| own(Content::Picture(picture))),
            )
            .collect();
        let chapters = self.chapters.iter().map(|chapter| {
            let table = (!chapter.extra_anchors.is_empty()).then_some(Content::Anchors(chapter));
            (chapter.text.as_str(), table, Content::Chapter(chapter))
        });
        place_run(&mut contents, chapters, chapter_blocks);
        contents.extend(
            pictures()
                .filter(|(index, picture)| {
                    Some(*index) != cover && matches!(picture.data, PictureData::Avif(_))
                })
                .map(|(_, picture)| own(Content::Picture(picture))),
        );
        let figures = self
            .diagrams
            .iter()
            .map(|diagram| (diagram.source.as_str(), None, Content::Diagram(diagram)))
            .chain(
                self.formulas
                    .iter()
                    .map(|formula| (formula.source.as_str(), None, Content::Formula(formula))),
            )
            .chain(
                self.pictures
                    .iter()
                    .filter_map(|picture| match &picture.data {
                        PictureData::Svg(svg) => {
                            Some((svg.as_str(), None, Content::Picture(picture)))
                        }
                        PictureData::Avif(_) => None,
                    }),
            );
        let lens = figures.clone().map(|(source, _, _)| source.len());
        let figure_blocks = blocks(lens, block_size);
        place_run(&mut contents, figures, &figure_blocks);
        contents
    }

    /// Checks the text of one chapter and what it refers to. Returns its
    /// headings, which the table of contents may be built from.
    fn check_chapter(&self, chapter: &Chapter, problems: &mut Vec<Problem>) -> Vec<Heading> {
        let mut report = |offset, kind| {
            problems.push(Problem {
                path: Some(chapter.path.clone()),
                offset: Some(offset),
                kind,
            });
        };
        // Text given through the API is stored clean; a loaded chapter is
        // kept as the file had it.
        if let Some(found) = text::violation(&chapter.text) {
            report(
                to_u32(found.offset),
                ProblemKind::ForbiddenCharacter(found.character),
            );
        }
        let analysis = chapter.analysis.get(&chapter.text);
        for &offset in &analysis.html {
            report(offset, ProblemKind::RawHtml);
        }
        for reference in &analysis.references {
            if let Some(kind) = self.reference_problem(chapter, reference) {
                report(reference.offset, kind);
            }
        }
        analysis.headings.clone()
    }

    /// What is wrong with a link or a picture of a chapter, if anything. A
    /// picture reference may name a diagram or a formula as well.
    fn reference_problem(&self, chapter: &Chapter, reference: &Reference) -> Option<ProblemKind> {
        let destination = || reference.destination.clone();
        let parsed = link::parse(&chapter.path, &reference.destination);
        match (reference.kind, parsed) {
            (ReferenceKind::Link, Ok(Parsed::External)) => None,
            (ReferenceKind::Link, Ok(Parsed::Internal { path, fragment })) => {
                let resolves = self.chapter(&path).is_some_and(|target| {
                    fragment
                        .as_deref()
                        .is_none_or(|name| target.has_anchor(name))
                });
                (!resolves).then(|| ProblemKind::UnresolvedLink(destination()))
            }
            (
                ReferenceKind::Picture,
                Ok(Parsed::Internal {
                    path,
                    fragment: None,
                }),
            ) if self.shows(&path) => None,
            // A picture may not name a network location at all.
            (ReferenceKind::Picture, Ok(Parsed::External))
            | (_, Err(ResolveError::ForbiddenScheme)) => {
                Some(ProblemKind::ForbiddenScheme(destination()))
            }
            (ReferenceKind::Link, Err(_)) => Some(ProblemKind::UnresolvedLink(destination())),
            (ReferenceKind::Picture, _) => Some(ProblemKind::UnresolvedPicture(destination())),
        }
    }

    /// Tells whether a chapter can show what has this path the way it shows
    /// a picture: a picture, a diagram or a formula of the book.
    fn shows(&self, path: &str) -> bool {
        matches!(
            self.slots.get(path),
            Some(Slot::Picture(_) | Slot::Diagram(_) | Slot::Formula(_))
        )
    }

    /// The contents as every heading down to `max_level`.
    ///
    /// Heading levels of the source may skip, so the level of a row is its
    /// depth among the headings that enclose it. A heading inside a chapter
    /// is listed only when it has an anchor, as the format requires.
    fn toc_from_headings(
        &self,
        max_level: u8,
        headings: &[Vec<Heading>],
        number_of: impl Fn(usize) -> u32,
    ) -> Vec<TocRow> {
        let mut rows = Vec::new();
        let mut enclosing: Vec<u8> = Vec::new();
        for (index, (chapter, headings)) in self.chapters.iter().zip(headings).enumerate() {
            for heading in headings {
                let anchored = chapter
                    .anchors
                    .binary_search_by_key(&heading.offset, |anchor| anchor.offset)
                    .is_ok();
                let listed = heading.depth <= max_level
                    && !heading.title.is_empty()
                    && (heading.offset == 0 || anchored);
                if !listed {
                    continue;
                }
                while enclosing
                    .last()
                    .is_some_and(|&depth| depth >= heading.depth)
                {
                    enclosing.pop();
                }
                enclosing.push(heading.depth);
                rows.push(TocRow {
                    level: u8::try_from(enclosing.len()).unwrap_or(u8::MAX),
                    title: heading.title.clone(),
                    resource: number_of(index),
                    offset: heading.offset,
                });
            }
        }
        rows
    }

    /// The contents as given, with every item resolved to a position.
    fn toc_from_items(
        &self,
        items: &[TocItem],
        number_of: impl Fn(usize) -> u32,
        problems: &mut Vec<Problem>,
    ) -> Vec<TocRow> {
        let mut rows = Vec::with_capacity(items.len());
        let mut previous_level = 0u8;
        let mut previous = (0, 0);
        for item in items {
            let mut report = |kind| problems.push(whole_book(kind));
            if item.title.is_empty() {
                report(ProblemKind::EmptyTocTitle);
            }
            if item.level == 0 || item.level > previous_level.saturating_add(1) {
                report(ProblemKind::TocLevel(item.title.clone()));
            }
            previous_level = item.level;
            let Some(position) = self.toc_position(item) else {
                report(ProblemKind::DanglingTocItem(item.title.clone()));
                continue;
            };
            let place = (number_of(position.0), position.1);
            if place < previous {
                report(ProblemKind::TocOrder(item.title.clone()));
            }
            previous = place;
            rows.push(TocRow {
                level: item.level,
                title: item.title.clone(),
                resource: place.0,
                offset: place.1,
            });
        }
        rows
    }

    /// The landmarks with every target resolved to a position. A landmark
    /// leads to a chapter, or to an anchor of it, of a heading or an extra
    /// one.
    fn landmark_rows(
        &self,
        number_of: impl Fn(usize) -> u32,
        problems: &mut Vec<Problem>,
    ) -> Vec<LandmarkRow> {
        let mut rows = Vec::with_capacity(self.landmarks.len());
        for landmark in &self.landmarks {
            let target = match self.slots.get(&landmark.chapter) {
                Some(Slot::Chapter(index)) => self.chapters.get(*index).zip(Some(*index)),
                _ => None,
            };
            let position = target.and_then(|(chapter, index)| {
                let offset = match &landmark.anchor {
                    None => 0,
                    Some(name) => chapter.anchor_offset(name)?,
                };
                Some((index, offset))
            });
            match position {
                Some((index, offset)) => rows.push(LandmarkRow {
                    kind: landmark.kind.clone(),
                    title: landmark.title.clone(),
                    resource: number_of(index),
                    offset,
                }),
                None => problems.push(whole_book(ProblemKind::DanglingLandmark(
                    landmark.kind.clone(),
                ))),
            }
        }
        rows
    }

    /// Where a contents item leads: the index of its chapter and an offset.
    ///
    /// Inside a chapter an item leads to a heading: the format wants a
    /// contents row to match a row of the `anchors` table, which holds the
    /// anchors of headings only.
    fn toc_position(&self, item: &TocItem) -> Option<(usize, u32)> {
        let Some(Slot::Chapter(index)) = self.slots.get(&item.chapter).copied() else {
            return None;
        };
        let offset = match &item.anchor {
            None => 0,
            Some(name) => {
                let anchors = &self.chapters.get(index)?.anchors;
                anchors.iter().find(|anchor| anchor.name == *name)?.offset
            }
        };
        Some((index, offset))
    }
}

/// Checks the source of a diagram or of a formula. One given through the API
/// is stored clean; a loaded one is kept as the file had it.
fn check_source(path: &str, source: &str, problems: &mut Vec<Problem>) {
    let mut report = |offset, kind| {
        problems.push(Problem {
            path: Some(path.to_owned()),
            offset,
            kind,
        });
    };
    if let Some(found) = text::violation(source) {
        report(
            Some(to_u32(found.offset)),
            ProblemKind::ForbiddenCharacter(found.character),
        );
    }
    if source.trim().is_empty() {
        report(None, ProblemKind::EmptySource);
    }
}

/// Where text blocks start in a run of texts of these lengths: each block
/// takes the texts that follow while they fit in `block_size` bytes, and a
/// text larger than that is a block of its own. No text starts a block when
/// `block_size` is zero.
fn blocks(lens: impl Iterator<Item = usize>, block_size: u64) -> Vec<bool> {
    let mut filled: Option<u64> = None;
    lens.map(|len| {
        if block_size == 0 {
            return false;
        }
        let len = u64::try_from(len).unwrap_or(u64::MAX);
        let joined = filled.map(|filled| filled.saturating_add(len));
        if let Some(joined) = joined.filter(|&joined| joined <= block_size) {
            filled = Some(joined);
            false
        } else {
            filled = Some(len);
            true
        }
    })
    .collect()
}

/// Appends a run of resources that hold text: each is its text, a resource
/// that goes in front of it, and the resource itself. A text block goes in
/// front wherever `starts` says one begins; a resource is held by a block
/// whenever blocks are written at all.
fn place_run<'a>(
    contents: &mut Vec<Placed<'a>>,
    run: impl Iterator<Item = (&'a str, Option<Content<'a>>, Content<'a>)>,
    starts: &[bool],
) {
    let held = starts.first() == Some(&true);
    let mut members: Vec<&'a str> = Vec::new();
    let mut open: Option<usize> = None;
    for ((text, before, content), &starts_block) in run.zip(starts) {
        if starts_block {
            close_block(contents, open, &mut members);
            open = Some(contents.len());
            contents.push(Placed {
                content: Content::Block(Vec::new()),
                held: false,
            });
        }
        members.push(text);
        contents.extend(before.map(|content| Placed {
            content,
            held: false,
        }));
        contents.push(Placed { content, held });
    }
    close_block(contents, open, &mut members);
}

/// Gives the text block at `open` the texts it holds.
fn close_block<'a>(contents: &mut [Placed<'a>], open: Option<usize>, members: &mut Vec<&'a str>) {
    let texts = std::mem::take(members);
    if let Some(Placed {
        content: Content::Block(block),
        ..
    }) = open.and_then(|at| contents.get_mut(at))
    {
        *block = texts;
    }
}

impl Placed<'_> {
    /// The row of the resource table that describes this resource: a
    /// resource that a block holds gives its length there.
    fn row(&self) -> ResourceRow {
        let length = if self.held {
            to_u32(self.content.len())
        } else {
            0
        };
        ResourceRow {
            length,
            ..self.content.row()
        }
    }
}

impl Content<'_> {
    /// The row of the resource table that describes this resource, with no
    /// length.
    fn row(&self) -> ResourceRow {
        let row = |kind, path: &str| ResourceRow {
            kind,
            path: path.to_owned(),
            width: 0,
            height: 0,
            length: 0,
        };
        match self {
            Self::Landmarks(_) => row(KIND_LANDMARKS, ""),
            Self::Anchors(_) => row(KIND_ANCHORS, ""),
            Self::Block(_) => row(KIND_BLOCK, ""),
            Self::Chapter(chapter) => row(KIND_TEXT, &chapter.path),
            Self::Diagram(diagram) => row(KIND_DIAGRAM, &diagram.path),
            Self::Formula(formula) => row(KIND_FORMULA, &formula.path),
            Self::Picture(picture) => ResourceRow {
                width: picture.size.width,
                height: picture.size.height,
                ..row(
                    match picture.format() {
                        PictureFormat::Avif => KIND_PICTURE,
                        PictureFormat::Svg => KIND_VECTOR,
                    },
                    &picture.path,
                )
            },
        }
    }

    /// The decoded size of the resource.
    fn len(&self) -> usize {
        match self {
            // Two 32-bit numbers and two strings for every row.
            Self::Landmarks(rows) => rows
                .iter()
                .map(|row| row.kind.len() + row.title.len() + 8)
                .sum(),
            // One 32-bit offset and one name for every row.
            Self::Anchors(chapter) => chapter
                .extra_anchors
                .iter()
                .map(|anchor| anchor.name.len() + 4)
                .sum(),
            // One string for every text it holds.
            Self::Block(texts) => texts.iter().map(|text| text.len() + 4).sum(),
            Self::Chapter(chapter) => chapter.text.len(),
            Self::Picture(picture) => picture.data().len(),
            Self::Diagram(diagram) => diagram.source.len(),
            Self::Formula(formula) => formula.source.len(),
        }
    }
}

impl Layout<'_> {
    /// A book must fit the limits it is written with; the size of the file
    /// is watched by the container as it grows.
    fn check_limits(&self, limits: &Limits) -> Result<()> {
        if self.tables.resources.len() > limits.max_resources {
            return Err(Error::Limit("the book has more resources than the limit"));
        }
        // The length column of a text block holds 32-bit lengths.
        let fits = |placed: &Placed<'_>| {
            let len = u64::try_from(placed.content.len()).unwrap_or(u64::MAX);
            len <= limits.max_resource_bytes && (!placed.held || u32::try_from(len).is_ok())
        };
        if self.contents.iter().all(fits) {
            Ok(())
        } else {
            Err(Error::Limit(
                "a chapter, a table, a picture, a diagram, a formula or a text block exceeds the resource limit",
            ))
        }
    }
}
