//! The tables of a file, checked against RFC 0001 and ready for lookups.
//!
//! [`Index::build`] is where a reader rejects a file whose tables break a
//! rule. One rule cannot be checked here: that a position is at the start of
//! a line needs the text of its chapter, so [`Index::check_positions`] checks
//! it when that chapter is decoded.
//!
//! The anchor table of a chapter is not one of the tables read when a file is
//! opened. [`Index::read_extra_anchors`] checks it when it is decoded.

use crate::error::{Error, MetaError, ResolveError, Result};
use crate::format::{ANCHORS, KIND_SERVICE, META, RESOURCES, SERVICE_COUNT, TOC};
use crate::id::{ChapterId, DiagramId, FormulaId, PictureId};
use crate::link::{self, Parsed};
use crate::meta::{self, Meta};
use crate::path;
use crate::tables::{self, AnchorRow, LandmarkRow, ResourceRow, Tables, TocRow};
use crate::types::{
    Anchor, ChapterEntry, Destination, DiagramEntry, FormulaEntry, LandmarkEntry, PictureEntry,
    PictureFormat, Position, Resource, ResourceKind, Size, TocEntry, Version,
};
use mopenzl::TypedOutput;
use std::collections::HashSet;
use std::ops::Range;

/// The checked tables of one file.
#[derive(Debug)]
pub(crate) struct Index {
    version: Version,
    meta: Meta,
    toc: Vec<TocEntry>,
    /// The resource table; the index is the resource number.
    rows: Vec<Row>,
    /// Numbers of text resources, in reading order.
    chapters: Vec<u32>,
    /// Numbers of picture resources of both formats, in file order.
    pictures: Vec<u32>,
    /// Numbers of diagram resources, in file order.
    diagrams: Vec<u32>,
    /// Numbers of formula resources, in file order.
    formulas: Vec<u32>,
    /// Numbers of every resource that has a path, sorted by path.
    by_path: Vec<u32>,
    /// Every text block and the numbers of the resources it holds, in
    /// order; sorted by block.
    blocks: Vec<(u32, Vec<u32>)>,
    /// Every anchor, grouped by chapter and sorted by offset inside it.
    anchors: Vec<Anchor>,
    /// Which part of `anchors` belongs to a chapter; sorted by chapter.
    anchor_spans: Vec<(u32, Range<usize>)>,
}

/// What a destination leads to, as far as the tables read at opening tell.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Resolved {
    /// Everything is known.
    Known(Destination),
    /// A fragment that is not the anchor of a heading, in a chapter that has
    /// an anchor table of its own.
    Extra {
        /// The chapter the destination names.
        chapter: ChapterId,
        /// The fragment, percent-decoded.
        name: String,
    },
}

/// One row of the resource table, joined with the container directory.
#[derive(Debug)]
struct Row {
    kind: ResourceKind,
    path: String,
    size: Size,
    decoded_len: u64,
    storage: Storage,
}

/// Where the content of a resource is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    /// A record of the container of its own, by its number.
    Record(u32),
    /// An element of a text block.
    Held {
        /// The number of the resource of the block.
        block: u32,
        /// Which of the texts of the block it is.
        element: usize,
    },
}

fn malformed(resource: u32, reason: &'static str) -> Error {
    Error::Malformed { resource, reason }
}

impl Index {
    /// Reads the four tables from their decoded columns and checks them.
    pub(crate) fn from_outputs(
        version: Version,
        [meta, resources, toc, anchors]: [&[TypedOutput]; 4],
        decoded_lens: &[u64],
    ) -> Result<Self> {
        let tables = Tables {
            meta: tables::meta(meta).map_err(|reason| malformed(META, reason))?,
            resources: tables::resources(resources)
                .map_err(|reason| malformed(RESOURCES, reason))?,
            toc: tables::toc(toc).map_err(|reason| malformed(TOC, reason))?,
            anchors: tables::anchors(anchors).map_err(|reason| malformed(ANCHORS, reason))?,
        };
        Self::build(version, tables, decoded_lens)
    }

    /// The text of a chapter from its decoded bytes.
    pub(crate) fn text(&self, chapter: u32, bytes: Vec<u8>) -> Result<String> {
        let text =
            String::from_utf8(bytes).map_err(|_| malformed(chapter, "the text is not UTF-8"))?;
        self.check_positions(chapter, &text)?;
        Ok(text)
    }

    /// The source of a diagram or of a formula from its decoded bytes.
    pub(crate) fn source(number: u32, bytes: Vec<u8>) -> Result<String> {
        String::from_utf8(bytes).map_err(|_| malformed(number, "the text is not UTF-8"))
    }

    /// An SVG document from its decoded bytes.
    pub(crate) fn svg(number: u32, bytes: Vec<u8>) -> Result<String> {
        String::from_utf8(bytes).map_err(|_| malformed(number, "the SVG document is not UTF-8"))
    }

    /// Where the content of a resource is stored; `None` for a number past
    /// the table.
    pub(crate) fn storage(&self, number: u32) -> Option<Storage> {
        self.row(number).map(|row| row.storage)
    }

    /// The record of a resource that has one of its own.
    pub(crate) fn record(&self, number: u32) -> Option<u32> {
        match self.storage(number)? {
            Storage::Record(record) => Some(record),
            Storage::Held { .. } => None,
        }
    }

    /// Splits the decoded columns of a text block into the texts it holds,
    /// in order, each checked against the length its row declares.
    pub(crate) fn split_block(&self, block: u32, outputs: &[TypedOutput]) -> Result<Vec<Vec<u8>>> {
        let members = self
            .blocks
            .binary_search_by_key(&block, |(number, _)| *number)
            .ok()
            .and_then(|at| self.blocks.get(at))
            .map(|(_, members)| members.as_slice())
            .ok_or(Error::NoSuchResource(block))?;
        let texts = tables::block(outputs).map_err(|reason| malformed(block, reason))?;
        if texts.len() != members.len() {
            return Err(malformed(
                block,
                "a text block holds another number of texts than its rows",
            ));
        }
        let lengths_match = texts.iter().zip(members).all(|(text, &member)| {
            let declared = self.row(member).map_or(0, |row| row.decoded_len);
            u64::try_from(text.len()).is_ok_and(|len| len == declared)
        });
        if lengths_match {
            Ok(texts)
        } else {
            Err(malformed(
                block,
                "a text in a block has another length than its row",
            ))
        }
    }

    /// Checks the tables of a file and prepares them for lookups.
    ///
    /// `decoded_lens` holds the decoded size of every record, from the
    /// container directory.
    pub(crate) fn build(version: Version, tables: Tables, decoded_lens: &[u64]) -> Result<Self> {
        let (rows, blocks) = rows(tables.resources, decoded_lens)?;
        let by_path = by_path(&rows)?;
        let numbers_of = |wanted: fn(ResourceKind) -> bool| {
            (0u32..)
                .zip(&rows)
                .filter(move |(_, row)| wanted(row.kind))
                .map(|(number, _)| number)
                .collect::<Vec<_>>()
        };
        let chapters = numbers_of(|kind| kind == ResourceKind::Text);
        let pictures = numbers_of(|kind| picture_format(kind).is_some());
        let diagrams = numbers_of(|kind| kind == ResourceKind::Diagram);
        let formulas = numbers_of(|kind| kind == ResourceKind::Formula);
        let meta = Meta::from_rows(tables.meta).map_err(|error| {
            let reason = match error {
                MetaError::InvalidKey(_) => "a key is not valid",
                MetaError::Required(_) => "a required key is missing",
                MetaError::SingleValued(_) => "a key that holds one value repeats",
                _ => "the title is empty",
            };
            malformed(META, reason)
        })?;

        let mut index = Self {
            version,
            meta,
            toc: Vec::new(),
            rows,
            chapters,
            pictures,
            diagrams,
            formulas,
            by_path,
            blocks,
            anchors: Vec::new(),
            anchor_spans: Vec::new(),
        };
        index.take_anchors(tables.anchors)?;
        index.take_toc(tables.toc)?;
        Ok(index)
    }

    /// Checks the `anchors` table and groups it by chapter.
    fn take_anchors(&mut self, rows: Vec<AnchorRow>) -> Result<()> {
        let mut previous = (0, 0);
        let mut names = HashSet::new();
        self.anchors.reserve(rows.len());
        for row in rows {
            let place = (row.resource, row.offset);
            self.check_position(ANCHORS, row.resource, row.offset)?;
            if row.name.is_empty() {
                return Err(malformed(ANCHORS, "a name is empty"));
            }
            if place < previous {
                return Err(malformed(ANCHORS, "the rows are not sorted"));
            }
            let at = self.anchors.len();
            match self.anchor_spans.last_mut() {
                Some((chapter, span)) if *chapter == row.resource => span.end = at + 1,
                _ => {
                    names.clear();
                    self.anchor_spans.push((row.resource, at..at + 1));
                }
            }
            self.anchors.push(Anchor {
                offset: row.offset,
                name: row.name,
            });
            previous = place;
        }
        // Names are compared after the rows are stored, so that no name has
        // to be cloned: a name must be unique inside its chapter.
        for (_, span) in &self.anchor_spans {
            names.clear();
            let anchors = self.anchors.get(span.clone()).unwrap_or_default();
            if !anchors
                .iter()
                .all(|anchor| names.insert(anchor.name.as_str()))
            {
                return Err(malformed(ANCHORS, "a name repeats in a chapter"));
            }
        }
        Ok(())
    }

    /// Checks the `toc` table. The anchors must have been taken already.
    fn take_toc(&mut self, rows: Vec<TocRow>) -> Result<()> {
        let mut previous_level = 0;
        let mut previous = (0, 0);
        self.toc.reserve(rows.len());
        for row in rows {
            let place = (row.resource, row.offset);
            if row.level == 0 || row.level > previous_level + 1 {
                return Err(malformed(TOC, "the levels do not form a tree"));
            }
            if row.title.is_empty() {
                return Err(malformed(TOC, "a title is empty"));
            }
            self.check_position(TOC, row.resource, row.offset)?;
            if place < previous {
                return Err(malformed(TOC, "the rows are not in reading order"));
            }
            let anchored = self
                .anchors(row.resource)
                .binary_search_by_key(&row.offset, |anchor| anchor.offset)
                .is_ok();
            if row.offset != 0 && !anchored {
                return Err(malformed(TOC, "a row inside a chapter has no anchor"));
            }
            self.toc.push(TocEntry {
                level: row.level,
                title: row.title,
                position: Position {
                    chapter: ChapterId::new(row.resource),
                    offset: row.offset,
                },
            });
            previous_level = row.level;
            previous = place;
        }
        Ok(())
    }

    /// Reads the anchor table of a chapter from its decoded columns and
    /// checks it. `table` is the number of the resource that holds it.
    pub(crate) fn read_extra_anchors(
        &self,
        chapter: u32,
        table: u32,
        outputs: &[TypedOutput],
    ) -> Result<Vec<Anchor>> {
        let anchors =
            tables::chapter_anchors(outputs).map_err(|reason| malformed(table, reason))?;
        self.extra_anchors(chapter, table, anchors)
    }

    /// Checks the rows of the anchor table of a chapter. That an offset is at
    /// the start of a line is checked by [`Self::check_extra_positions`].
    fn extra_anchors(&self, chapter: u32, table: u32, anchors: Vec<Anchor>) -> Result<Vec<Anchor>> {
        let len = self.row(chapter).map_or(0, |row| row.decoded_len);
        // A fragment names one place, whichever table holds it.
        let mut names: HashSet<&str> = self
            .anchors(chapter)
            .iter()
            .map(|anchor| anchor.name.as_str())
            .collect();
        let mut previous = 0;
        for anchor in &anchors {
            if anchor.name.is_empty() {
                return Err(malformed(table, "a name is empty"));
            }
            if anchor.offset != 0 && u64::from(anchor.offset) >= len {
                return Err(malformed(table, "an offset is past the end of its chapter"));
            }
            if anchor.offset < previous {
                return Err(malformed(table, "the rows are not sorted"));
            }
            if !names.insert(anchor.name.as_str()) {
                return Err(malformed(table, "a name repeats in a chapter"));
            }
            previous = anchor.offset;
        }
        Ok(anchors)
    }

    /// Checks, against the decoded text of a chapter, that every anchor of
    /// its own table is at the start of a line.
    pub(crate) fn check_extra_positions(table: u32, anchors: &[Anchor], text: &str) -> Result<()> {
        if anchors
            .iter()
            .all(|anchor| is_line_start(text.as_bytes(), anchor.offset))
        {
            Ok(())
        } else {
            Err(malformed(table, "a position is not at the start of a line"))
        }
    }

    /// The number of the resource that holds the anchor table of a chapter:
    /// the one before the chapter, when it is of that kind.
    pub(crate) fn anchor_table(&self, chapter: u32) -> Option<u32> {
        let table = chapter.checked_sub(1)?;
        (self.row(table)?.kind == ResourceKind::ChapterAnchors).then_some(table)
    }

    /// The number of the resource that holds the landmarks of the book.
    pub(crate) fn landmarks_table(&self) -> Option<u32> {
        let at = self
            .rows
            .iter()
            .position(|row| row.kind == ResourceKind::Landmarks)?;
        u32::try_from(at).ok()
    }

    /// Reads the landmarks from their decoded columns and checks them.
    /// `table` is the number of the resource that holds them.
    pub(crate) fn read_landmarks(
        &self,
        table: u32,
        outputs: &[TypedOutput],
    ) -> Result<Vec<LandmarkEntry>> {
        let rows = tables::landmarks(outputs).map_err(|reason| malformed(table, reason))?;
        self.landmarks(table, rows)
    }

    /// Checks the rows of the landmarks table.
    ///
    /// A row inside a chapter needs an anchor at its offset. Whether the
    /// chapter's own anchor table has one cannot be seen from here: a row
    /// that no heading anchor matches is accepted when its chapter has such
    /// a table, and checked when the book is loaded.
    fn landmarks(&self, table: u32, rows: Vec<LandmarkRow>) -> Result<Vec<LandmarkEntry>> {
        let mut has_start = false;
        let mut landmarks = Vec::with_capacity(rows.len());
        for row in rows {
            if !meta::is_key(&row.kind) {
                return Err(malformed(table, "a kind is not valid"));
            }
            if row.kind == "start" && std::mem::replace(&mut has_start, true) {
                return Err(malformed(table, "more than one start"));
            }
            self.check_position(table, row.resource, row.offset)?;
            let at_heading = self
                .anchors(row.resource)
                .iter()
                .any(|anchor| anchor.offset == row.offset);
            if row.offset != 0 && !at_heading && self.anchor_table(row.resource).is_none() {
                return Err(malformed(table, "a row inside a chapter has no anchor"));
            }
            landmarks.push(LandmarkEntry {
                kind: row.kind,
                title: row.title,
                position: Position {
                    chapter: ChapterId::new(row.resource),
                    offset: row.offset,
                },
            });
        }
        Ok(landmarks)
    }

    /// A position must name a chapter and lie inside its text. That it is at
    /// the start of a line is checked by [`Self::check_positions`].
    fn check_position(&self, table: u32, resource: u32, offset: u32) -> Result<()> {
        let Some(row) = self
            .row(resource)
            .filter(|row| row.kind == ResourceKind::Text)
        else {
            return Err(malformed(table, "a row does not name a chapter"));
        };
        if offset != 0 && u64::from(offset) >= row.decoded_len {
            return Err(malformed(table, "an offset is past the end of its chapter"));
        }
        Ok(())
    }

    /// Checks, against the decoded text of a chapter, that every stored
    /// position in it is at the start of a line.
    pub(crate) fn check_positions(&self, chapter: u32, text: &str) -> Result<()> {
        // Every contents row inside a chapter has an anchor at its offset, so
        // checking the anchors covers the contents as well.
        if self
            .anchors(chapter)
            .iter()
            .all(|anchor| is_line_start(text.as_bytes(), anchor.offset))
        {
            Ok(())
        } else {
            Err(malformed(
                chapter,
                "a position is not at the start of a line",
            ))
        }
    }

    pub(crate) fn version(&self) -> Version {
        self.version
    }

    pub(crate) fn meta(&self) -> &Meta {
        &self.meta
    }

    pub(crate) fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    /// The chapters, in reading order.
    pub(crate) fn chapters(&self) -> impl ExactSizeIterator<Item = ChapterEntry<'_>> {
        self.chapters
            .iter()
            .map(|&number| self.chapter_entry(number))
    }

    /// The pictures, in file order.
    pub(crate) fn pictures(&self) -> impl ExactSizeIterator<Item = PictureEntry<'_>> {
        self.pictures
            .iter()
            .map(|&number| self.picture_entry(number))
    }

    /// The diagrams, in file order.
    pub(crate) fn diagrams(&self) -> impl ExactSizeIterator<Item = DiagramEntry<'_>> {
        self.diagrams
            .iter()
            .map(|&number| self.diagram_entry(number))
    }

    /// The formulas, in file order.
    pub(crate) fn formulas(&self) -> impl ExactSizeIterator<Item = FormulaEntry<'_>> {
        self.formulas
            .iter()
            .map(|&number| self.formula_entry(number))
    }

    /// Every row of the resource table.
    pub(crate) fn resources(&self) -> impl ExactSizeIterator<Item = Resource<'_>> {
        // A container holds at most `u32::MAX` resources.
        let count = u32::try_from(self.rows.len()).unwrap_or(u32::MAX);
        (0..count).zip(&self.rows).map(|(number, row)| Resource {
            number,
            kind: row.kind,
            path: &row.path,
            size: picture_format(row.kind).map(|_| row.size),
            decoded_len: row.decoded_len,
        })
    }

    pub(crate) fn chapter_id(&self, number: u32) -> Option<ChapterId> {
        (self.row(number)?.kind == ResourceKind::Text).then(|| ChapterId::new(number))
    }

    pub(crate) fn picture_id(&self, number: u32) -> Option<PictureId> {
        picture_format(self.row(number)?.kind).map(|_| PictureId::new(number))
    }

    pub(crate) fn diagram_id(&self, number: u32) -> Option<DiagramId> {
        (self.row(number)?.kind == ResourceKind::Diagram).then(|| DiagramId::new(number))
    }

    pub(crate) fn formula_id(&self, number: u32) -> Option<FormulaId> {
        (self.row(number)?.kind == ResourceKind::Formula).then(|| FormulaId::new(number))
    }

    pub(crate) fn chapter(&self, id: ChapterId) -> Option<ChapterEntry<'_>> {
        self.chapter_id(id.number())
            .map(|id| self.chapter_entry(id.number()))
    }

    pub(crate) fn picture(&self, id: PictureId) -> Option<PictureEntry<'_>> {
        self.picture_id(id.number())
            .map(|id| self.picture_entry(id.number()))
    }

    pub(crate) fn diagram(&self, id: DiagramId) -> Option<DiagramEntry<'_>> {
        self.diagram_id(id.number())
            .map(|id| self.diagram_entry(id.number()))
    }

    pub(crate) fn formula(&self, id: FormulaId) -> Option<FormulaEntry<'_>> {
        self.formula_id(id.number())
            .map(|id| self.formula_entry(id.number()))
    }

    pub(crate) fn find_diagram(&self, path: &str) -> Option<DiagramEntry<'_>> {
        self.find(path)
            .and_then(|number| self.diagram_id(number))
            .map(|id| self.diagram_entry(id.number()))
    }

    pub(crate) fn find_formula(&self, path: &str) -> Option<FormulaEntry<'_>> {
        self.find(path)
            .and_then(|number| self.formula_id(number))
            .map(|id| self.formula_entry(id.number()))
    }

    pub(crate) fn find_chapter(&self, path: &str) -> Option<ChapterEntry<'_>> {
        self.find(path)
            .and_then(|number| self.chapter_id(number))
            .map(|id| self.chapter_entry(id.number()))
    }

    pub(crate) fn find_picture(&self, path: &str) -> Option<PictureEntry<'_>> {
        self.find(path)
            .and_then(|number| self.picture_id(number))
            .map(|id| self.picture_entry(id.number()))
    }

    /// The anchors of the headings of a chapter, sorted by offset.
    pub(crate) fn anchors(&self, chapter: u32) -> &[Anchor] {
        self.anchor_spans
            .binary_search_by_key(&chapter, |(number, _)| *number)
            .ok()
            .and_then(|at| self.anchor_spans.get(at))
            .and_then(|(_, span)| self.anchors.get(span.clone()))
            .unwrap_or_default()
    }

    /// The decoded size of everything a loaded book is built from: every
    /// chapter, picture, diagram, formula and anchor table of a chapter, and
    /// the landmarks.
    pub(crate) fn content_len(&self) -> u64 {
        let loaded = |row: &&Row| {
            matches!(
                row.kind,
                ResourceKind::Text
                    | ResourceKind::Picture
                    | ResourceKind::VectorPicture
                    | ResourceKind::Diagram
                    | ResourceKind::Formula
                    | ResourceKind::ChapterAnchors
                    | ResourceKind::Landmarks
            )
        };
        self.rows
            .iter()
            .filter(loaded)
            .fold(0, |total, row| total.saturating_add(row.decoded_len))
    }

    /// Applies "Resolving destinations" of RFC 0001 without reading
    /// anything.
    pub(crate) fn resolve(
        &self,
        from: ChapterId,
        destination: &str,
    ) -> Result<Destination, ResolveError> {
        Ok(match self.resolve_named(from, destination)? {
            Resolved::Known(destination) => destination,
            Resolved::Extra { chapter, .. } => Destination::ExtraAnchor(chapter),
        })
    }

    /// Applies "Resolving destinations" of RFC 0001 as far as the tables read
    /// at opening allow, and keeps the fragment when more is needed.
    pub(crate) fn resolve_named(
        &self,
        from: ChapterId,
        destination: &str,
    ) -> Result<Resolved, ResolveError> {
        let from = self.chapter(from).ok_or(ResolveError::NotFound)?;
        let (path, fragment) = match link::parse(from.path, destination)? {
            Parsed::External => return Ok(Resolved::Known(Destination::External)),
            Parsed::Internal { path, fragment } => (path, fragment),
        };
        let number = self.find(&path).ok_or(ResolveError::NotFound)?;
        // What a chapter shows in a line: a picture, a diagram or a formula.
        let shown = None
            .or_else(|| self.picture_id(number).map(Destination::Picture))
            .or_else(|| self.diagram_id(number).map(Destination::Diagram))
            .or_else(|| self.formula_id(number).map(Destination::Formula));
        if let Some(shown) = shown {
            return match fragment {
                Some(_) => Err(ResolveError::FragmentOnPicture),
                None => Ok(Resolved::Known(shown)),
            };
        }
        // A resource of a kind this crate does not know is unresolved.
        let chapter = self.chapter_id(number).ok_or(ResolveError::NotFound)?;
        let at = |offset| Resolved::Known(Destination::Chapter(Position { chapter, offset }));
        let Some(name) = fragment else {
            return Ok(at(0));
        };
        let heading = self
            .anchors(number)
            .iter()
            .find(|anchor| anchor.name == name);
        match heading {
            Some(anchor) => Ok(at(anchor.offset)),
            None if self.anchor_table(number).is_some() => Ok(Resolved::Extra { chapter, name }),
            None => Err(ResolveError::UnknownAnchor),
        }
    }

    fn row(&self, number: u32) -> Option<&Row> {
        self.rows.get(usize::try_from(number).ok()?)
    }

    fn path_of(&self, number: u32) -> &str {
        self.row(number).map_or("", |row| row.path.as_str())
    }

    /// The number of the resource with this path.
    fn find(&self, path: &str) -> Option<u32> {
        self.by_path
            .binary_search_by(|&number| self.path_of(number).cmp(path))
            .ok()
            .and_then(|at| self.by_path.get(at).copied())
    }

    /// The entry of a resource known to be a chapter.
    fn chapter_entry(&self, number: u32) -> ChapterEntry<'_> {
        ChapterEntry {
            id: ChapterId::new(number),
            path: self.path_of(number),
            decoded_len: self.row(number).map_or(0, |row| row.decoded_len),
        }
    }

    /// The entry of a resource known to be a diagram.
    fn diagram_entry(&self, number: u32) -> DiagramEntry<'_> {
        DiagramEntry {
            id: DiagramId::new(number),
            path: self.path_of(number),
            decoded_len: self.row(number).map_or(0, |row| row.decoded_len),
        }
    }

    /// The entry of a resource known to be a formula.
    fn formula_entry(&self, number: u32) -> FormulaEntry<'_> {
        FormulaEntry {
            id: FormulaId::new(number),
            path: self.path_of(number),
            decoded_len: self.row(number).map_or(0, |row| row.decoded_len),
        }
    }

    /// The entry of a resource known to be a picture.
    fn picture_entry(&self, number: u32) -> PictureEntry<'_> {
        let row = self.row(number);
        PictureEntry {
            id: PictureId::new(number),
            path: self.path_of(number),
            format: row
                .and_then(|row| picture_format(row.kind))
                .unwrap_or(PictureFormat::Avif),
            size: row.map_or(
                Size {
                    width: 0,
                    height: 0,
                },
                |row| row.size,
            ),
            decoded_len: row.map_or(0, |row| row.decoded_len),
        }
    }
}

/// The format of a picture of this kind; `None` for a kind that is not a
/// picture.
fn picture_format(kind: ResourceKind) -> Option<PictureFormat> {
    match kind {
        ResourceKind::Picture => Some(PictureFormat::Avif),
        ResourceKind::VectorPicture => Some(PictureFormat::Svg),
        _ => None,
    }
}

/// Tells whether an offset is a valid position in a chapter with this text:
/// 0, or the first byte of a line.
fn is_line_start(text: &[u8], offset: u32) -> bool {
    usize::try_from(offset).is_ok_and(|offset| {
        offset == 0 || (offset < text.len() && text.get(offset - 1) == Some(&b'\n'))
    })
}

/// The rows of the resource table, checked and joined with the container
/// directory, and the rows every text block holds.
type Rows = (Vec<Row>, Vec<(u32, Vec<u32>)>);

/// Checks the `resources` table and joins it with the container directory:
/// every row that no text block holds takes the next record.
fn rows(table: Vec<ResourceRow>, decoded_lens: &[u64]) -> Result<Rows> {
    let one_per_record = || malformed(RESOURCES, "the table does not have one row per resource");
    let mut rows = Vec::with_capacity(table.len());
    let mut blocks: Vec<(u32, Vec<u32>)> = Vec::new();
    // Whether the last text block still holds the rows that follow.
    let mut in_run = false;
    let mut records = (0u32..).zip(decoded_lens);
    for (number, row) in table.into_iter().enumerate() {
        let number = u32::try_from(number).map_err(|_| one_per_record())?;
        let kind = check_row(number, &row)?;
        match kind {
            ResourceKind::TextBlock => {
                close_run(&blocks, in_run)?;
                blocks.push((number, Vec::new()));
                in_run = true;
            }
            ResourceKind::Text
            | ResourceKind::Diagram
            | ResourceKind::Formula
            | ResourceKind::VectorPicture
            | ResourceKind::ChapterAnchors => {}
            _ => {
                close_run(&blocks, in_run)?;
                in_run = false;
            }
        }
        let held = in_run
            && matches!(
                kind,
                ResourceKind::Text
                    | ResourceKind::Diagram
                    | ResourceKind::Formula
                    | ResourceKind::VectorPicture
            );
        let (storage, decoded_len) = match blocks.last_mut() {
            Some((block, members)) if held => {
                let element = members.len();
                members.push(number);
                let storage = Storage::Held {
                    block: *block,
                    element,
                };
                (storage, u64::from(row.length))
            }
            _ => {
                if row.length != 0 {
                    return Err(malformed(
                        RESOURCES,
                        "a row that no text block holds has a length",
                    ));
                }
                let (record, &decoded_len) = records.next().ok_or_else(one_per_record)?;
                (Storage::Record(record), decoded_len)
            }
        };
        rows.push(Row {
            kind,
            path: row.path,
            size: Size {
                width: row.width,
                height: row.height,
            },
            decoded_len,
            storage,
        });
    }
    close_run(&blocks, in_run)?;
    if records.next().is_some() {
        return Err(one_per_record());
    }
    let followed_by_chapter = |at: usize| {
        rows.get(at + 1)
            .is_some_and(|next| next.kind == ResourceKind::Text)
    };
    if (0..rows.len())
        .any(|at| rows[at].kind == ResourceKind::ChapterAnchors && !followed_by_chapter(at))
    {
        return Err(malformed(
            RESOURCES,
            "an anchor table is not followed by its chapter",
        ));
    }
    let landmarks = rows
        .iter()
        .filter(|row| row.kind == ResourceKind::Landmarks);
    if landmarks.count() > 1 {
        return Err(malformed(RESOURCES, "more than one landmarks table"));
    }
    Ok((rows, blocks))
}

/// Checks the rules of one row of the resource table that need no other
/// row, and gives its kind.
fn check_row(number: u32, row: &ResourceRow) -> Result<ResourceKind> {
    let is_service = row.kind == KIND_SERVICE;
    let is_fixed = usize::try_from(number).is_ok_and(|number| number < SERVICE_COUNT);
    if is_service != is_fixed {
        return Err(malformed(
            RESOURCES,
            "kind 0 is not exactly the first five rows",
        ));
    }
    let kind = ResourceKind::from(row.kind);
    // Service resources and anchor tables are found by position, the
    // landmarks by their kind, a text block by the rows that follow it.
    let has_path = !is_service
        && !matches!(
            kind,
            ResourceKind::ChapterAnchors | ResourceKind::Landmarks | ResourceKind::TextBlock
        );
    if has_path == row.path.is_empty() {
        return Err(malformed(
            RESOURCES,
            "a path is missing, or a row that takes none has one",
        ));
    }
    if has_path && path::validate(&row.path).is_err() {
        return Err(malformed(RESOURCES, "a path is not valid"));
    }
    if picture_format(kind).is_none() && (row.width, row.height) != (0, 0) {
        return Err(malformed(
            RESOURCES,
            "a row that is not a picture has a size",
        ));
    }
    Ok(kind)
}

/// Ends the run of the last text block, which must hold a row.
fn close_run(blocks: &[(u32, Vec<u32>)], in_run: bool) -> Result<()> {
    match blocks.last() {
        Some((_, members)) if in_run && members.is_empty() => {
            Err(malformed(RESOURCES, "a text block holds nothing"))
        }
        _ => Ok(()),
    }
}

/// The numbers of every resource that has a path, sorted by path. Fails when
/// two resources share one.
fn by_path(rows: &[Row]) -> Result<Vec<u32>> {
    let path_of = |number: &u32| {
        usize::try_from(*number)
            .ok()
            .and_then(|at| rows.get(at))
            .map_or("", |row| row.path.as_str())
    };
    let mut numbers: Vec<u32> = (0u32..)
        .zip(rows)
        .filter(|(_, row)| !row.path.is_empty())
        .map(|(number, _)| number)
        .collect();
    numbers.sort_unstable_by(|a, b| path_of(a).cmp(path_of(b)));
    if numbers
        .windows(2)
        .any(|pair| path_of(&pair[0]) == path_of(&pair[1]))
    {
        return Err(malformed(RESOURCES, "two resources share a path"));
    }
    Ok(numbers)
}

#[cfg(test)]
mod tests {
    use super::{Index, Resolved, Storage};
    use crate::error::{Error, ResolveError};
    use crate::format::{ANCHORS, META, RESOURCES, TOC};
    use crate::id::{ChapterId, DiagramId, FormulaId};
    use crate::tables::{AnchorRow, LandmarkRow, ResourceRow, Tables, TocRow};
    use crate::types::{Anchor, Destination, ResourceKind, Size, Version};

    const VERSION: Version = Version { major: 1, minor: 0 };

    fn resource(kind: u8, path: &str, width: u32, height: u32) -> ResourceRow {
        ResourceRow {
            kind,
            path: path.to_owned(),
            width,
            height,
            length: 0,
        }
    }

    fn toc(level: u8, title: &str, resource: u32, offset: u32) -> TocRow {
        TocRow {
            level,
            title: title.to_owned(),
            resource,
            offset,
        }
    }

    fn anchor(resource: u32, offset: u32, name: &str) -> AnchorRow {
        AnchorRow {
            resource,
            offset,
            name: name.to_owned(),
        }
    }

    /// The example book of RFC 0001.
    fn tables() -> Tables {
        let meta = [
            ("title", "The Example"),
            ("lang", "en"),
            ("id", "urn:uuid:3f1c2a7e-8a54-4d0b-9c1e-6b2f0d9a7e11"),
            ("author", "A. Writer"),
            ("cover", "img/cover.avif"),
        ];
        let mut resources: Vec<_> = (0..5).map(|_| resource(0, "", 0, 0)).collect();
        resources.extend([
            resource(2, "img/cover.avif", 1200, 1800),
            resource(1, "ch01.md", 0, 0),
            resource(1, "ch02.md", 0, 0),
            resource(2, "img/fig-1.avif", 1600, 900),
        ]);
        Tables {
            meta: meta
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
            resources,
            toc: vec![
                toc(1, "Chapter 1. Arrival", 6, 0),
                toc(2, "The station", 6, 130),
                toc(1, "Chapter 2. The letter", 7, 0),
            ],
            anchors: vec![
                anchor(6, 0, "chapter-1-arrival"),
                anchor(6, 130, "the-station"),
                anchor(7, 0, "chapter-2-the-letter"),
            ],
        }
    }

    const LENS: [u64; 9] = [8, 103, 123, 77, 72, 18_000, 279, 101, 42_000];

    fn index() -> Index {
        Index::build(VERSION, tables(), &LENS).unwrap()
    }

    /// The example with its two chapters in a text block at row 6.
    fn blocked() -> Index {
        let mut tables = tables();
        tables.resources.insert(6, resource(7, "", 0, 0));
        tables.resources[7].length = 279;
        tables.resources[8].length = 101;
        for row in &mut tables.toc {
            row.resource += 1;
        }
        for row in &mut tables.anchors {
            row.resource += 1;
        }
        let lens = [8, 103, 123, 77, 72, 18_000, 400, 42_000];
        Index::build(VERSION, tables, &lens).unwrap()
    }

    #[test]
    fn a_held_chapter_is_stored_in_its_block_and_has_no_record() {
        let index = blocked();
        assert_eq!(
            [6, 7, 8, 9].map(|number| index.storage(number)),
            [
                Some(Storage::Record(6)),
                Some(Storage::Held {
                    block: 6,
                    element: 0
                }),
                Some(Storage::Held {
                    block: 6,
                    element: 1
                }),
                Some(Storage::Record(7)),
            ]
        );
        assert_eq!([7, 9].map(|number| index.record(number)), [None, Some(7)]);
        assert_eq!(index.storage(10), None);
    }

    #[test]
    fn a_vector_picture_in_the_run_of_a_block_is_held_and_a_picture_is_not() {
        let mut tables = tables();
        tables.resources.insert(6, resource(7, "", 0, 0));
        tables.resources[7].length = 279;
        tables.resources[8].length = 101;
        tables
            .resources
            .insert(9, resource(8, "img/map.svg", 480, 320));
        tables.resources[9].length = 900;
        for row in tables.toc.iter_mut().map(|row| &mut row.resource) {
            *row += 1;
        }
        for row in tables.anchors.iter_mut().map(|row| &mut row.resource) {
            *row += 1;
        }
        let lens = [8, 103, 123, 77, 72, 18_000, 1_300, 42_000];
        let index = Index::build(VERSION, tables, &lens).unwrap();
        assert_eq!(
            [9, 10].map(|number| index.storage(number)),
            [
                Some(Storage::Held {
                    block: 6,
                    element: 2
                }),
                Some(Storage::Record(7)),
            ]
        );
    }

    #[test]
    fn only_a_text_block_can_be_split() {
        assert!(matches!(
            blocked().split_block(7, &[]),
            Err(Error::NoSuchResource(7))
        ));
    }

    /// The table and the rule a changed example is rejected for.
    fn rejection(change: impl FnOnce(&mut Tables)) -> (u32, &'static str) {
        let mut tables = tables();
        change(&mut tables);
        match Index::build(VERSION, tables, &LENS) {
            Err(Error::Malformed { resource, reason }) => (resource, reason),
            other => panic!("expected a malformed table, got {other:?}"),
        }
    }

    #[test]
    fn the_example_of_the_format_rfc_is_accepted() {
        let index = index();
        assert_eq!(
            (index.version(), index.meta().title(), index.toc().len()),
            (VERSION, "The Example", 3)
        );
    }

    #[test]
    fn chapters_are_listed_in_reading_order() {
        let index = index();
        let chapters: Vec<_> = index.chapters().map(|c| (c.path, c.decoded_len)).collect();
        assert_eq!(chapters, [("ch01.md", 279), ("ch02.md", 101)]);
    }

    #[test]
    fn pictures_carry_their_size() {
        let index = index();
        let sizes: Vec<_> = index.pictures().map(|p| (p.path, p.size)).collect();
        let size = |width, height| Size { width, height };
        assert_eq!(
            sizes,
            [
                ("img/cover.avif", size(1200, 1800)),
                ("img/fig-1.avif", size(1600, 900))
            ]
        );
    }

    #[test]
    fn ids_are_given_only_to_resources_of_the_right_kind() {
        let index = index();
        let chapters = [2, 5, 6, 99].map(|number| index.chapter_id(number).is_some());
        let pictures = [2, 5, 6, 99].map(|number| index.picture_id(number).is_some());
        assert_eq!(
            (chapters, pictures),
            ([false, false, true, false], [false, true, false, false])
        );
    }

    #[test]
    fn resources_are_found_by_path() {
        let index = index();
        assert_eq!(
            index.find_chapter("ch02.md").map(|c| c.id.number()),
            Some(7)
        );
        assert_eq!(
            index.find_picture("img/fig-1.avif").map(|p| p.id.number()),
            Some(8)
        );
    }

    #[test]
    fn a_path_of_the_other_kind_finds_nothing() {
        let index = index();
        assert!(index.find_chapter("img/cover.avif").is_none());
        assert!(index.find_picture("ch01.md").is_none());
        assert!(index.find_chapter("ch09.md").is_none());
    }

    #[test]
    fn an_id_from_another_book_describes_nothing() {
        let index = index();
        assert!(index.chapter(ChapterId::new(5)).is_none());
    }

    #[test]
    fn anchors_are_grouped_by_chapter() {
        let index = index();
        let names: Vec<_> = index.anchors(6).iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["chapter-1-arrival", "the-station"]);
        assert_eq!(index.anchors(5), []);
    }

    #[test]
    fn the_content_length_counts_chapters_and_pictures() {
        assert_eq!(index().content_len(), 18_000 + 279 + 101 + 42_000);
    }

    #[test]
    fn every_row_is_listed_as_a_resource() {
        let index = index();
        let kinds: Vec<_> = index.resources().skip(4).map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [
                ResourceKind::Service,
                ResourceKind::Picture,
                ResourceKind::Text,
                ResourceKind::Text,
                ResourceKind::Picture
            ]
        );
    }

    #[test]
    fn a_link_with_a_fragment_resolves_to_the_anchor() {
        let index = index();
        let from = index.chapter_id(7).unwrap();
        let target = index.resolve(from, "ch01.md#the-station");
        assert!(matches!(
            target,
            Ok(Destination::Chapter(position))
                if position.chapter.number() == 6 && position.offset == 130
        ));
    }

    #[test]
    fn a_link_without_a_fragment_leads_to_the_chapter_start() {
        let index = index();
        let from = index.chapter_id(6).unwrap();
        assert!(matches!(
            index.resolve(from, "ch02.md"),
            Ok(Destination::Chapter(position)) if position.offset == 0
        ));
    }

    #[test]
    fn a_picture_destination_resolves_to_the_picture() {
        let index = index();
        let from = index.chapter_id(6).unwrap();
        assert!(matches!(
            index.resolve(from, "img/fig-1.avif"),
            Ok(Destination::Picture(picture)) if picture.number() == 8
        ));
    }

    #[test]
    fn destinations_that_lead_nowhere_say_why() {
        let index = index();
        let from = index.chapter_id(6).unwrap();
        let errors = [
            "ch09.md",
            "ch02.md#nope",
            "img/fig-1.avif#x",
            "ftp://example.org/",
        ]
        .map(|destination| index.resolve(from, destination).unwrap_err());
        assert_eq!(
            errors,
            [
                ResolveError::NotFound,
                ResolveError::UnknownAnchor,
                ResolveError::FragmentOnPicture,
                ResolveError::ForbiddenScheme
            ]
        );
    }

    /// The example with a diagram as resource 9 and a formula as resource 10.
    fn illustrated() -> Index {
        let mut tables = tables();
        tables.resources.push(resource(5, "dia/flow.mmd", 0, 0));
        tables.resources.push(resource(6, "math/e.tex", 0, 0));
        let mut lens = LENS.to_vec();
        lens.extend([40, 8]);
        Index::build(VERSION, tables, &lens).unwrap()
    }

    #[test]
    fn diagrams_and_formulas_are_listed_with_their_lengths() {
        let index = illustrated();
        let diagrams: Vec<_> = index
            .diagrams()
            .map(|d| (d.id.number(), d.path, d.decoded_len))
            .collect();
        let formulas: Vec<_> = index
            .formulas()
            .map(|f| (f.id.number(), f.path, f.decoded_len))
            .collect();
        assert_eq!(diagrams, [(9, "dia/flow.mmd", 40)]);
        assert_eq!(formulas, [(10, "math/e.tex", 8)]);
        assert_eq!(
            index
                .resources()
                .skip(9)
                .map(|r| r.kind)
                .collect::<Vec<_>>(),
            [ResourceKind::Diagram, ResourceKind::Formula]
        );
    }

    #[test]
    fn a_diagram_and_a_formula_get_ids_of_their_own_kind_only() {
        let index = illustrated();
        let diagrams = [8, 9, 10, 99].map(|number| index.diagram_id(number).is_some());
        let formulas = [8, 9, 10, 99].map(|number| index.formula_id(number).is_some());
        assert_eq!(
            (diagrams, formulas),
            ([false, true, false, false], [false, false, true, false])
        );
        assert!(index.picture_id(9).is_none() && index.chapter_id(10).is_none());
    }

    #[test]
    fn a_diagram_and_a_formula_are_found_by_path_and_by_id() {
        let index = illustrated();
        let diagram = index.find_diagram("dia/flow.mmd").map(|d| d.id);
        let formula = index.find_formula("math/e.tex").map(|f| f.id);
        assert_eq!(diagram.map(DiagramId::number), Some(9));
        assert_eq!(formula.map(FormulaId::number), Some(10));
        assert_eq!(
            diagram.and_then(|id| index.diagram(id)).map(|d| d.path),
            Some("dia/flow.mmd")
        );
        assert_eq!(
            formula.and_then(|id| index.formula(id)).map(|f| f.path),
            Some("math/e.tex")
        );
        assert!(index.find_diagram("math/e.tex").is_none());
        assert!(index.find_formula("dia/flow.mmd").is_none());
        assert!(index.find_picture("dia/flow.mmd").is_none());
        assert!(index.diagram(DiagramId::new(10)).is_none());
        assert!(index.formula(FormulaId::new(9)).is_none());
    }

    #[test]
    fn a_destination_resolves_to_a_diagram_and_to_a_formula() {
        let index = illustrated();
        let from = index.chapter_id(6).unwrap();
        assert!(matches!(
            index.resolve(from, "dia/flow.mmd"),
            Ok(Destination::Diagram(diagram)) if diagram.number() == 9
        ));
        assert!(matches!(
            index.resolve(from, "math/e.tex"),
            Ok(Destination::Formula(formula)) if formula.number() == 10
        ));
    }

    #[test]
    fn a_diagram_and_a_formula_take_no_fragment() {
        let index = illustrated();
        let from = index.chapter_id(6).unwrap();
        let errors = ["dia/flow.mmd#a", "math/e.tex#b"].map(|d| index.resolve(from, d));
        assert_eq!(errors, [Err(ResolveError::FragmentOnPicture); 2]);
    }

    #[test]
    fn the_content_length_counts_diagrams_and_formulas() {
        assert_eq!(
            illustrated().content_len(),
            18_000 + 279 + 101 + 42_000 + 40 + 8
        );
    }

    #[test]
    fn a_diagram_or_a_formula_with_a_size_is_rejected() {
        for kind in [5, 6] {
            let (table, reason) =
                rejection(|tables| tables.resources[8] = resource(kind, "x", 1, 1));
            assert_eq!(
                (table, reason),
                (RESOURCES, "a row that is not a picture has a size")
            );
        }
    }

    #[test]
    fn a_diagram_or_a_formula_without_a_path_is_rejected() {
        for kind in [5, 6] {
            let (table, _) = rejection(|tables| tables.resources[8] = resource(kind, "", 0, 0));
            assert_eq!(table, RESOURCES);
        }
    }

    #[test]
    fn a_contents_row_that_names_a_diagram_is_rejected() {
        let mut tables = tables();
        tables.resources.push(resource(5, "dia/flow.mmd", 0, 0));
        tables.toc.push(toc(1, "A diagram", 9, 0));
        let mut lens = LENS.to_vec();
        lens.push(40);
        assert!(matches!(
            Index::build(VERSION, tables, &lens),
            Err(Error::Malformed { resource: TOC, .. })
        ));
    }

    #[test]
    fn a_source_that_is_not_utf8_is_malformed() {
        assert!(matches!(
            Index::source(9, vec![0xff, 0xfe]),
            Err(Error::Malformed {
                resource: 9,
                reason: "the text is not UTF-8"
            })
        ));
        assert_eq!(
            Index::source(9, b"x^2".to_vec()).ok().as_deref(),
            Some("x^2")
        );
    }

    #[test]
    fn an_external_link_is_external() {
        let index = index();
        let from = index.chapter_id(6).unwrap();
        assert_eq!(
            index.resolve(from, "https://example.org"),
            Ok(Destination::External)
        );
    }

    #[test]
    fn a_resource_of_an_unknown_kind_is_listed_but_unresolved() {
        let mut tables = tables();
        tables.resources.push(resource(9, "data/x.bin", 0, 0));
        let mut lens = LENS.to_vec();
        lens.push(1);
        let index = Index::build(VERSION, tables, &lens).unwrap();
        let from = index.chapter_id(6).unwrap();
        assert_eq!(
            index.resources().last().map(|r| r.kind),
            Some(ResourceKind::Unknown(9))
        );
        assert_eq!(
            index.resolve(from, "data/x.bin"),
            Err(ResolveError::NotFound)
        );
    }

    #[test]
    fn positions_at_line_starts_pass_the_text_check() {
        let text = format!(
            "# Chapter 1. Arrival\n{}\n## The station\n",
            "x".repeat(108)
        );
        assert_eq!(text.find("## The").unwrap(), 130);
        assert!(index().check_positions(6, &text).is_ok());
    }

    #[test]
    fn a_position_inside_a_line_fails_the_text_check() {
        let text = "x".repeat(279);
        assert!(matches!(
            index().check_positions(6, &text),
            Err(Error::Malformed { resource: 6, .. })
        ));
    }

    #[test]
    fn a_row_count_that_differs_from_the_directory_is_rejected() {
        let result = Index::build(VERSION, tables(), &LENS[..8]);
        assert!(matches!(
            result,
            Err(Error::Malformed {
                resource: RESOURCES,
                ..
            })
        ));
    }

    #[test]
    fn a_fixed_row_of_another_kind_is_rejected() {
        let (table, reason) = rejection(|t| t.resources[3].kind = 1);
        assert_eq!(
            (table, reason),
            (RESOURCES, "kind 0 is not exactly the first five rows")
        );
    }

    #[test]
    fn a_later_row_of_kind_zero_is_rejected() {
        let (table, _) = rejection(|t| t.resources[6] = resource(0, "", 0, 0));
        assert_eq!(table, RESOURCES);
    }

    #[test]
    fn a_resource_without_a_path_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[6].path.clear());
        assert_eq!(
            reason,
            "a path is missing, or a row that takes none has one"
        );
    }

    #[test]
    fn a_path_that_leaves_the_book_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[6].path = "../ch01.md".into());
        assert_eq!(reason, "a path is not valid");
    }

    #[test]
    fn a_repeated_path_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[7].path = "ch01.md".into());
        assert_eq!(reason, "two resources share a path");
    }

    #[test]
    fn a_chapter_with_a_size_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[6].width = 1);
        assert_eq!(reason, "a row that is not a picture has a size");
    }

    #[test]
    fn metadata_without_an_identifier_is_rejected() {
        let (table, reason) = rejection(|t| t.meta.retain(|(key, _)| key != "id"));
        assert_eq!((table, reason), (META, "a required key is missing"));
    }

    #[test]
    fn metadata_with_two_titles_is_rejected() {
        let (_, reason) = rejection(|t| t.meta.push(("title".into(), "Again".into())));
        assert_eq!(reason, "a key that holds one value repeats");
    }

    #[test]
    fn metadata_with_an_invalid_key_is_rejected() {
        let (_, reason) = rejection(|t| t.meta.push(("My Key".into(), "x".into())));
        assert_eq!(reason, "a key is not valid");
    }

    #[test]
    fn metadata_with_an_empty_title_is_rejected() {
        let (_, reason) = rejection(|t| t.meta[0].1.clear());
        assert_eq!(reason, "the title is empty");
    }

    #[test]
    fn contents_that_start_below_level_one_are_rejected() {
        let (table, reason) = rejection(|t| t.toc[0].level = 2);
        assert_eq!((table, reason), (TOC, "the levels do not form a tree"));
    }

    #[test]
    fn contents_that_skip_a_level_are_rejected() {
        let (_, reason) = rejection(|t| t.toc[1].level = 3);
        assert_eq!(reason, "the levels do not form a tree");
    }

    #[test]
    fn contents_with_level_zero_are_rejected() {
        let (_, reason) = rejection(|t| t.toc[2].level = 0);
        assert_eq!(reason, "the levels do not form a tree");
    }

    #[test]
    fn a_contents_row_without_a_title_is_rejected() {
        let (_, reason) = rejection(|t| t.toc[0].title.clear());
        assert_eq!(reason, "a title is empty");
    }

    #[test]
    fn a_contents_row_that_names_a_picture_is_rejected() {
        let (_, reason) = rejection(|t| t.toc[2].resource = 8);
        assert_eq!(reason, "a row does not name a chapter");
    }

    #[test]
    fn a_contents_row_past_the_end_of_its_chapter_is_rejected() {
        let (_, reason) = rejection(|t| t.toc[1].offset = 279);
        assert_eq!(reason, "an offset is past the end of its chapter");
    }

    #[test]
    fn contents_out_of_reading_order_are_rejected() {
        let (_, reason) = rejection(|t| t.toc.swap(0, 2));
        assert_eq!(reason, "the rows are not in reading order");
    }

    #[test]
    fn a_contents_row_inside_a_chapter_needs_an_anchor() {
        let (table, reason) = rejection(|t| t.toc[1].offset = 131);
        assert_eq!(
            (table, reason),
            (TOC, "a row inside a chapter has no anchor")
        );
    }

    #[test]
    fn an_anchor_in_a_picture_is_rejected() {
        let (table, reason) = rejection(|t| t.anchors[2].resource = 8);
        assert_eq!((table, reason), (ANCHORS, "a row does not name a chapter"));
    }

    #[test]
    fn an_anchor_without_a_name_is_rejected() {
        let (_, reason) = rejection(|t| t.anchors[0].name.clear());
        assert_eq!(reason, "a name is empty");
    }

    #[test]
    fn unsorted_anchors_are_rejected() {
        let (_, reason) = rejection(|t| t.anchors.swap(0, 1));
        assert_eq!(reason, "the rows are not sorted");
    }

    #[test]
    fn a_name_that_repeats_in_a_chapter_is_rejected() {
        let (_, reason) = rejection(|t| t.anchors[1].name = "chapter-1-arrival".into());
        assert_eq!(reason, "a name repeats in a chapter");
    }

    #[test]
    fn the_same_name_in_two_chapters_is_accepted() {
        let mut tables = tables();
        tables.anchors[2].name = "chapter-1-arrival".into();
        assert!(Index::build(VERSION, tables, &LENS).is_ok());
    }

    /// The example with an anchor table in front of the first chapter: the
    /// table is resource 6, the chapters are 7 and 8.
    fn with_anchor_table() -> Index {
        let mut tables = tables();
        tables.resources.insert(6, resource(3, "", 0, 0));
        for row in &mut tables.toc {
            row.resource += 1;
        }
        for row in &mut tables.anchors {
            row.resource += 1;
        }
        let mut lens = LENS.to_vec();
        lens.insert(6, 40);
        Index::build(VERSION, tables, &lens).unwrap()
    }

    fn extra(offset: u32, name: &str) -> Anchor {
        Anchor {
            offset,
            name: name.to_owned(),
        }
    }

    /// The rule the anchor table of the first chapter is rejected for.
    fn extra_rejection(anchors: Vec<Anchor>) -> &'static str {
        match with_anchor_table().extra_anchors(7, 6, anchors) {
            Err(Error::Malformed {
                resource: 6,
                reason,
            }) => reason,
            other => panic!("expected a malformed anchor table, got {other:?}"),
        }
    }

    #[test]
    fn an_anchor_table_belongs_to_the_chapter_after_it() {
        let index = with_anchor_table();
        assert_eq!(
            (index.anchor_table(7), index.anchor_table(8)),
            (Some(6), None)
        );
        assert_eq!(index.anchor_table(0), None);
    }

    #[test]
    fn an_anchor_table_is_listed_but_is_neither_chapter_nor_picture() {
        let index = with_anchor_table();
        let listed = index.resources().nth(6).map(|r| (r.kind, r.path, r.size));
        assert_eq!(listed, Some((ResourceKind::ChapterAnchors, "", None)));
        assert!(index.chapter_id(6).is_none() && index.picture_id(6).is_none());
        assert_eq!(index.chapters().len(), 2);
    }

    #[test]
    fn the_content_length_counts_anchor_tables() {
        let plain = index().content_len();
        assert_eq!(with_anchor_table().content_len(), plain + 40);
    }

    #[test]
    fn an_anchor_table_before_a_picture_is_rejected() {
        let (table, reason) = rejection(|t| t.resources[7] = resource(3, "", 0, 0));
        assert_eq!(
            (table, reason),
            (RESOURCES, "an anchor table is not followed by its chapter")
        );
    }

    #[test]
    fn an_anchor_table_at_the_end_of_a_file_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[8] = resource(3, "", 0, 0));
        assert_eq!(reason, "an anchor table is not followed by its chapter");
    }

    #[test]
    fn an_anchor_table_with_a_path_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[5] = resource(3, "anchors", 0, 0));
        assert_eq!(
            reason,
            "a path is missing, or a row that takes none has one"
        );
    }

    #[test]
    fn an_anchor_table_with_a_size_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[5] = resource(3, "", 1, 1));
        assert_eq!(reason, "a row that is not a picture has a size");
    }

    #[test]
    fn a_fragment_that_is_not_a_heading_is_left_to_the_anchor_table() {
        let index = with_anchor_table();
        let from = index.chapter_id(8).unwrap();
        let chapter = index.chapter_id(7).unwrap();
        assert_eq!(
            index.resolve(from, "ch01.md#fig%2D1"),
            Ok(Destination::ExtraAnchor(chapter))
        );
        assert_eq!(
            index.resolve_named(from, "ch01.md#fig%2D1"),
            Ok(Resolved::Extra {
                chapter,
                name: "fig-1".to_owned()
            })
        );
    }

    #[test]
    fn the_anchor_of_a_heading_needs_no_anchor_table() {
        let index = with_anchor_table();
        let from = index.chapter_id(8).unwrap();
        assert!(matches!(
            index.resolve(from, "ch01.md#the-station"),
            Ok(Destination::Chapter(position))
                if position.chapter.number() == 7 && position.offset == 130
        ));
    }

    #[test]
    fn a_fragment_into_a_chapter_without_an_anchor_table_is_unknown() {
        let index = with_anchor_table();
        let from = index.chapter_id(7).unwrap();
        assert_eq!(
            index.resolve(from, "ch02.md#fig-1"),
            Err(ResolveError::UnknownAnchor)
        );
    }

    #[test]
    fn extra_anchors_that_follow_the_rules_are_accepted() {
        let anchors = vec![extra(0, "top"), extra(22, "fig-1"), extra(22, "figure")];
        let checked = with_anchor_table().extra_anchors(7, 6, anchors.clone());
        assert_eq!(checked.unwrap(), anchors);
    }

    #[test]
    fn an_empty_anchor_table_is_accepted() {
        let checked = with_anchor_table().extra_anchors(7, 6, Vec::new());
        assert_eq!(checked.unwrap(), []);
    }

    #[test]
    fn an_extra_anchor_without_a_name_is_rejected() {
        assert_eq!(extra_rejection(vec![extra(0, "")]), "a name is empty");
    }

    #[test]
    fn an_extra_anchor_past_the_end_of_its_chapter_is_rejected() {
        assert_eq!(
            extra_rejection(vec![extra(279, "end")]),
            "an offset is past the end of its chapter"
        );
    }

    #[test]
    fn unsorted_extra_anchors_are_rejected() {
        assert_eq!(
            extra_rejection(vec![extra(22, "b"), extra(0, "a")]),
            "the rows are not sorted"
        );
    }

    #[test]
    fn an_extra_anchor_name_that_repeats_is_rejected() {
        assert_eq!(
            extra_rejection(vec![extra(0, "a"), extra(22, "a")]),
            "a name repeats in a chapter"
        );
    }

    #[test]
    fn an_extra_anchor_named_like_a_heading_is_rejected() {
        assert_eq!(
            extra_rejection(vec![extra(22, "the-station")]),
            "a name repeats in a chapter"
        );
    }

    #[test]
    fn extra_anchors_at_line_starts_pass_the_text_check() {
        let anchors = [extra(0, "top"), extra(4, "second")];
        assert!(Index::check_extra_positions(6, &anchors, "one\ntwo\n").is_ok());
    }

    #[test]
    fn an_extra_anchor_inside_a_line_fails_the_text_check() {
        let anchors = [extra(5, "inside")];
        assert!(matches!(
            Index::check_extra_positions(6, &anchors, "one\ntwo\n"),
            Err(Error::Malformed {
                resource: 6,
                reason: "a position is not at the start of a line"
            })
        ));
    }

    #[test]
    fn an_extra_anchor_at_the_end_of_the_text_fails_the_text_check() {
        let anchors = [extra(8, "end")];
        assert!(Index::check_extra_positions(6, &anchors, "one\ntwo\n").is_err());
    }

    fn landmark(kind: &str, resource: u32, offset: u32) -> LandmarkRow {
        LandmarkRow {
            kind: kind.to_owned(),
            title: String::new(),
            resource,
            offset,
        }
    }

    /// The rule a landmarks table of the example is rejected for. The table
    /// is thought to be resource 9; the chapters are 6 and 7.
    fn landmark_rejection(rows: Vec<LandmarkRow>) -> &'static str {
        match index().landmarks(9, rows) {
            Err(Error::Malformed {
                resource: 9,
                reason,
            }) => reason,
            other => panic!("expected a malformed landmarks table, got {other:?}"),
        }
    }

    #[test]
    fn a_landmarks_table_is_found_by_its_kind() {
        let mut tables = tables();
        tables.resources.push(resource(4, "", 0, 0));
        let mut lens = LENS.to_vec();
        lens.push(30);
        let index = Index::build(VERSION, tables, &lens).unwrap();
        assert_eq!(index.landmarks_table(), Some(9));
        assert_eq!(
            index.resources().last().map(|r| (r.kind, r.path)),
            Some((ResourceKind::Landmarks, ""))
        );
        assert_eq!(
            index.content_len(),
            super::tests::index().content_len() + 30
        );
    }

    #[test]
    fn a_book_without_landmarks_has_no_landmarks_table() {
        assert_eq!(index().landmarks_table(), None);
    }

    #[test]
    fn two_landmarks_tables_are_rejected() {
        let (table, reason) = rejection(|t| {
            t.resources[5] = resource(4, "", 0, 0);
            t.resources[8] = resource(4, "", 0, 0);
        });
        assert_eq!(
            (table, reason),
            (RESOURCES, "more than one landmarks table")
        );
    }

    #[test]
    fn a_landmarks_table_with_a_path_is_rejected() {
        let (_, reason) = rejection(|t| t.resources[8] = resource(4, "landmarks", 0, 0));
        assert_eq!(
            reason,
            "a path is missing, or a row that takes none has one"
        );
    }

    #[test]
    fn landmarks_that_follow_the_rules_are_accepted() {
        let rows = vec![
            landmark("start", 6, 0),
            landmark("preface", 6, 130),
            landmark("appendix", 7, 0),
            landmark("appendix", 7, 0),
            landmark("x-maps", 7, 0),
        ];
        let landmarks = index().landmarks(9, rows).unwrap();
        let places: Vec<_> = landmarks
            .iter()
            .map(|l| {
                (
                    l.kind.as_str(),
                    l.position.chapter.number(),
                    l.position.offset,
                )
            })
            .collect();
        assert_eq!(
            places,
            [
                ("start", 6, 0),
                ("preface", 6, 130),
                ("appendix", 7, 0),
                ("appendix", 7, 0),
                ("x-maps", 7, 0)
            ]
        );
    }

    #[test]
    fn an_empty_landmarks_table_is_accepted() {
        assert_eq!(index().landmarks(9, Vec::new()).unwrap(), []);
    }

    #[test]
    fn a_landmark_of_an_invalid_kind_is_rejected() {
        assert_eq!(
            landmark_rejection(vec![landmark("The Index", 6, 0)]),
            "a kind is not valid"
        );
        assert_eq!(
            landmark_rejection(vec![landmark("", 6, 0)]),
            "a kind is not valid"
        );
    }

    #[test]
    fn a_second_start_is_rejected() {
        assert_eq!(
            landmark_rejection(vec![landmark("start", 6, 0), landmark("start", 7, 0)]),
            "more than one start"
        );
    }

    #[test]
    fn a_landmark_in_a_picture_is_rejected() {
        assert_eq!(
            landmark_rejection(vec![landmark("index", 8, 0)]),
            "a row does not name a chapter"
        );
    }

    #[test]
    fn a_landmark_past_the_end_of_its_chapter_is_rejected() {
        assert_eq!(
            landmark_rejection(vec![landmark("index", 6, 279)]),
            "an offset is past the end of its chapter"
        );
    }

    #[test]
    fn a_landmark_inside_a_chapter_needs_an_anchor() {
        assert_eq!(
            landmark_rejection(vec![landmark("index", 6, 22)]),
            "a row inside a chapter has no anchor"
        );
    }

    #[test]
    fn a_landmark_may_rely_on_the_anchor_table_of_its_chapter() {
        // The table is resource 6, the chapter 7: only the table can tell
        // whether offset 22 has a name.
        let landmarks = with_anchor_table().landmarks(10, vec![landmark("index", 7, 22)]);
        assert_eq!(landmarks.unwrap().len(), 1);
    }

    #[test]
    fn empty_contents_and_anchors_are_accepted() {
        let mut tables = tables();
        tables.toc.clear();
        tables.anchors.clear();
        let index = Index::build(VERSION, tables, &LENS).unwrap();
        assert!(index.toc().is_empty() && index.anchors(6).is_empty());
    }
}
