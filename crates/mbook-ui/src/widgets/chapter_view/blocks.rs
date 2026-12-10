//! The blocks of a chapter and the places in the source that go with them.
//!
//! The Markdown view of GPUI Kit lays out one list item for every top-level
//! block of the document, in the order of the source, and one more for the
//! footnotes. Which byte of the source an item starts at is not something the
//! Kit tells, so the widget keeps the offsets itself and maps an item to one
//! of them ([`Items`]).

use std::ops::Range;

use markdown::ParseOptions;
use markdown::mdast::Node;

use super::notes::Footnotes;

/// The byte offset of the line every top-level block starts at, in order,
/// with a first block at 0 for a text that does not start with one. The same
/// rule `mbook` applies when it prepares a chapter.
pub(super) fn block_offsets(text: &str) -> Vec<u32> {
    let mut blocks: Vec<u32> = markdown::to_mdast(text, &ParseOptions::gfm())
        .ok()
        .as_ref()
        .and_then(Node::children)
        .map_or_default(Vec::as_slice)
        .iter()
        .filter_map(Node::position)
        .map(|position| to_offset(line_start(text, position.start.offset)))
        .collect();
    blocks.sort_unstable();
    blocks.dedup();
    if blocks.first() != Some(&0) && !text.is_empty() {
        blocks.insert(0, 0);
    }
    blocks
}

fn line_start(text: &str, offset: usize) -> usize {
    text.as_bytes()
        .get(..offset)
        .and_then(|before| before.iter().rposition(|&byte| byte == b'\n'))
        .map_or(0, |newline| newline + 1)
}

fn to_offset(offset: usize) -> u32 {
    u32::try_from(offset).unwrap_or(u32::MAX)
}

/// How the blocks of a text are laid out in the items of the Kit's list: one
/// item for each top-level block, in the order of the source, but for the
/// footnote definitions, which the Kit takes out of their place and lists in
/// one more item after the others (see [`Footnotes`]).
///
/// An item is mapped to a place of the source as long as the number of items
/// is what the blocks make. When it is not, the place follows the position
/// as a fraction of the text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Items {
    /// Where every top-level block starts, ascending: a block shown in its
    /// place ends where the next of these begins.
    blocks: Vec<u32>,
    /// Where each block the Kit shows in its place starts, ascending.
    starts: Vec<u32>,
    /// The definitions of the footnotes in the last item, as spans of the
    /// source; empty when there is no such item.
    listed: Vec<Range<u32>>,
}

impl Items {
    /// The items of a text whose top-level blocks start at `blocks` and whose
    /// footnotes are `notes`.
    pub(super) fn new(blocks: Vec<u32>, notes: &Footnotes) -> Self {
        let starts = blocks
            .iter()
            .copied()
            .filter(|start| notes.taken.binary_search(start).is_err())
            .collect();
        Self {
            blocks,
            starts,
            listed: notes.listed.clone(),
        }
    }

    /// The items of a text without footnotes whose blocks start at `blocks`.
    #[cfg(test)]
    pub(super) fn plain(blocks: &[u32]) -> Self {
        Self::new(blocks.to_vec(), &Footnotes::default())
    }

    /// The source of each block shown in its place, by item, in a text of
    /// `len` bytes.
    pub(super) fn spans(&self, len: usize) -> impl Iterator<Item = Range<usize>> + '_ {
        self.starts
            .iter()
            .map(move |&start| start as usize..self.end_of(start, len) as usize)
    }

    /// Whether the last item is the list of footnotes.
    pub(super) fn has_list(&self) -> bool {
        !self.listed.is_empty()
    }

    /// Whether a list of `items` items is laid out as these blocks say.
    pub(super) fn agree(&self, items: usize) -> bool {
        self.starts.len() + usize::from(self.has_list()) == items
    }

    /// Whether `item` is the list of footnotes of a list of `items` items
    /// that agrees with the blocks.
    fn is_list(&self, items: usize, item: usize) -> bool {
        self.has_list() && self.agree(items) && item + 1 == items
    }

    /// Where the block that starts at `start` ends: where the next top-level
    /// block starts, or at the end of a text of `len` bytes.
    fn end_of(&self, start: u32, len: usize) -> u32 {
        let next = self.blocks.partition_point(|&block| block <= start);
        self.blocks.get(next).copied().unwrap_or(to_offset(len))
    }

    /// The list item that shows the block of the byte `offset` of a text of
    /// `len` bytes, when the view has `items` items.
    pub(super) fn item_of_offset(&self, len: usize, items: usize, offset: u32) -> usize {
        if items == 0 {
            return 0;
        }
        if self.agree(items) {
            if self.has_list() && self.listed.iter().any(|span| span.contains(&offset)) {
                return items - 1;
            }
            return self
                .starts
                .partition_point(|&start| start <= offset)
                .saturating_sub(1);
        }
        if len == 0 {
            return 0;
        }
        // Whole numbers of a text and a count of blocks, both far below 2^53.
        let fraction = f64::from(offset) / f64::from(to_offset(len));
        let item = fraction * f64::from(to_offset(items));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a position inside a count of blocks"
        )]
        let item = item.floor() as usize;
        item.min(items - 1)
    }

    /// The byte offset of the start of the list item `item`, the inverse of
    /// [`Self::item_of_offset`]. The list of footnotes starts at the first
    /// footnote it shows.
    pub(super) fn offset_of_item(&self, len: usize, items: usize, item: usize) -> u32 {
        if items == 0 {
            return 0;
        }
        if self.agree(items) {
            if self.is_list(items, item) {
                return self.listed.iter().map(|span| span.start).min().unwrap_or(0);
            }
            return self.starts.get(item).copied().unwrap_or(0);
        }
        let item = item.min(items - 1);
        to_offset(len / items * item + len % items * item / items)
    }

    /// Where the byte `offset` is in the list: its item, and how far into the
    /// item it is, from 0 to 1. A paragraph that takes several pages is told
    /// apart by the second. A place in the list of footnotes, which is not
    /// in the order of the source, is the start of the list.
    pub(super) fn place_of_offset(&self, len: usize, items: usize, offset: u32) -> (usize, f32) {
        let item = self.item_of_offset(len, items, offset);
        if !self.agree(items) || self.is_list(items, item) {
            return (item, 0.0);
        }
        let start = self.starts.get(item).copied().unwrap_or(0);
        let end = self.end_of(start, len);
        if end <= start {
            return (item, 0.0);
        }
        // Offsets inside one block of a chapter, far below 2^53.
        let part = f64::from(offset.clamp(start, end) - start) / f64::from(end - start);
        #[expect(clippy::cast_possible_truncation, reason = "a fraction from 0 to 1")]
        let part = part as f32;
        (item, part)
    }

    /// The byte offset of the place `part` (from 0 to 1) into the list item
    /// `item`, the inverse of [`Self::place_of_offset`] to the nearest byte.
    pub(super) fn offset_of_place(&self, len: usize, items: usize, item: usize, part: f32) -> u32 {
        let start = self.offset_of_item(len, items, item);
        if !self.agree(items) || self.is_list(items, item) || part.is_nan() || part <= 0.0 {
            return start;
        }
        let end = self.end_of(start, len);
        if end <= start {
            return start;
        }
        let inside = (f64::from(end - start) * f64::from(part.min(1.0))).round();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "at most the length of a block, which is a u32"
        )]
        let inside = inside as u32;
        // The last byte of a block is still that block.
        start + inside.min(end - start - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_item_has_the_source_of_its_block() {
        let items = Items::plain(&[0, 10, 25]);
        let spans: Vec<_> = items.spans(40).collect();
        assert_eq!(spans, [0..10, 10..25, 25..40]);
        assert_eq!(Items::default().spans(40).count(), 0);
    }

    #[test]
    fn a_block_starts_at_its_line() {
        let text = "# Title\n\nA paragraph\nof two lines.\n\n- one\n- two\n";
        let offset = |needle: &str| u32::try_from(text.find(needle).unwrap()).unwrap();
        assert_eq!(
            block_offsets(text),
            vec![0, offset("A paragraph"), offset("- one")]
        );
    }

    #[test]
    fn an_empty_text_has_no_blocks() {
        assert_eq!(block_offsets(""), Vec::<u32>::new());
    }

    #[test]
    fn a_text_that_starts_with_blank_lines_has_a_first_block_at_zero() {
        assert_eq!(block_offsets("\n\nText\n"), vec![0, 2]);
    }

    #[test]
    fn an_item_is_the_block_that_contains_the_offset() {
        let blocks = [0, 10, 30];
        assert_eq!(Items::plain(&blocks).item_of_offset(50, 3, 0), 0);
        assert_eq!(Items::plain(&blocks).item_of_offset(50, 3, 9), 0);
        assert_eq!(Items::plain(&blocks).item_of_offset(50, 3, 10), 1);
        assert_eq!(Items::plain(&blocks).item_of_offset(50, 3, 49), 2);
        assert_eq!(Items::plain(&blocks).item_of_offset(50, 3, u32::MAX), 2);
    }

    #[test]
    fn when_the_counts_differ_the_item_follows_the_fraction_of_the_text() {
        assert_eq!(Items::plain(&[0, 10]).item_of_offset(100, 4, 50), 2);
        assert_eq!(Items::plain(&[0, 10]).item_of_offset(100, 4, 99), 3);
        assert_eq!(Items::plain(&[0, 10]).item_of_offset(100, 4, 5000), 3);
    }

    #[test]
    fn without_items_the_item_is_zero() {
        assert_eq!(Items::plain(&[0]).item_of_offset(10, 0, 5), 0);
        assert_eq!(Items::plain(&[]).item_of_offset(0, 3, 5), 0);
    }

    #[test]
    fn the_offset_of_an_item_is_where_its_block_starts() {
        let blocks = [0, 10, 30];
        assert_eq!(Items::plain(&blocks).offset_of_item(50, 3, 1), 10);
        assert_eq!(Items::plain(&blocks).offset_of_item(50, 3, 7), 0);
    }

    #[test]
    fn when_the_counts_differ_the_offset_follows_the_fraction_of_the_text() {
        assert_eq!(Items::plain(&[0]).offset_of_item(100, 4, 2), 50);
        assert_eq!(Items::plain(&[0]).offset_of_item(100, 4, 99), 75);
        assert_eq!(Items::plain(&[0]).offset_of_item(100, 0, 1), 0);
    }

    #[test]
    fn a_place_is_an_item_and_how_far_into_it() {
        let blocks = [0, 10, 30];
        assert_eq!(Items::plain(&blocks).place_of_offset(50, 3, 10), (1, 0.0));
        assert_eq!(Items::plain(&blocks).place_of_offset(50, 3, 20), (1, 0.5));
        assert_eq!(Items::plain(&blocks).place_of_offset(50, 3, 40), (2, 0.5));
        assert_eq!(Items::plain(&blocks).place_of_offset(50, 3, 900), (2, 1.0));
    }

    #[test]
    fn a_place_whose_blocks_are_not_known_is_the_start_of_its_item() {
        assert_eq!(Items::plain(&[0, 10]).place_of_offset(100, 4, 60), (2, 0.0));
        assert_eq!(Items::plain(&[0]).place_of_offset(10, 0, 5), (0, 0.0));
        assert_eq!(Items::plain(&[0, 0]).place_of_offset(0, 2, 0), (1, 0.0));
    }

    #[test]
    fn the_offset_of_a_place_leads_back_to_the_place() {
        let blocks = [0, 10, 30];
        for (item, part) in [(0, 0.0), (1, 0.5), (1, 0.34), (2, 0.9), (2, 1.0)] {
            let offset = Items::plain(&blocks).offset_of_place(50, 3, item, part);
            let (found, back) = Items::plain(&blocks).place_of_offset(50, 3, offset);
            assert_eq!(found, item, "{item} {part}");
            assert!((back - part).abs() <= 0.06, "{part} came back as {back}");
        }
    }

    #[test]
    fn the_offset_of_a_place_stays_inside_its_block() {
        let blocks = [0, 10, 30];
        assert_eq!(Items::plain(&blocks).offset_of_place(50, 3, 1, 1.0), 29);
        assert_eq!(Items::plain(&blocks).offset_of_place(50, 3, 1, 7.0), 29);
        assert_eq!(Items::plain(&blocks).offset_of_place(50, 3, 1, 0.0), 10);
        assert_eq!(
            Items::plain(&blocks).offset_of_place(50, 3, 1, f32::NAN),
            10
        );
        assert_eq!(Items::plain(&[0]).offset_of_place(100, 4, 2, 0.5), 50);
        assert_eq!(Items::plain(&[0, 0]).offset_of_place(0, 2, 1, 0.5), 0);
    }

    /// A text with a footnote defined between two paragraphs, its items as
    /// the Kit lays them out, and where its parts start.
    fn with_a_footnote() -> (String, Items, [u32; 4]) {
        let text = "First[^n] paragraph.\n\n[^n]: The note.\n\nLast paragraph.\n".to_owned();
        let at = |needle: &str| u32::try_from(text.find(needle).unwrap()).unwrap();
        let items = Items::new(block_offsets(&text), &Footnotes::of(&text));
        let starts = [0, at("[^n]:"), at("The note"), at("Last")];
        (text, items, starts)
    }

    #[test]
    fn a_footnote_definition_is_not_an_item_in_its_place_but_the_list_after_the_text_is() {
        let (text, items, [first, _, _, last]) = with_a_footnote();
        let starts: Vec<usize> = items.spans(text.len()).map(|span| span.start).collect();
        assert_eq!(starts, [first as usize, last as usize]);
        assert!(items.has_list());
        assert!(items.agree(3));
        assert!(!items.agree(4));
    }

    #[test]
    fn a_place_in_a_footnote_is_in_the_list_at_its_start() {
        let (text, items, [_, definition, note, last]) = with_a_footnote();
        let len = text.len();
        assert_eq!(items.item_of_offset(len, 3, note), 2);
        assert_eq!(items.place_of_offset(len, 3, note), (2, 0.0));
        assert_eq!(items.offset_of_item(len, 3, 2), definition);
        assert_eq!(items.offset_of_place(len, 3, 2, 0.5), definition);
        assert_eq!(items.item_of_offset(len, 3, last), 1);
        assert_eq!(items.offset_of_item(len, 3, 1), last);
    }

    #[test]
    fn a_block_before_a_footnote_definition_ends_where_the_definition_starts() {
        let (text, items, [first, definition, _, _]) = with_a_footnote();
        let len = text.len();
        let middle = definition / 2;
        let (item, part) = items.place_of_offset(len, 3, middle);
        assert_eq!(item, 0);
        assert!((part - 0.5).abs() < 0.05, "{part}");
        assert_eq!(items.offset_of_place(len, 3, 0, 1.0), definition - 1);
        assert_eq!(items.offset_of_item(len, 3, 0), first);
    }

    #[test]
    fn an_unreferenced_footnote_makes_no_list_item() {
        let text = "Text.\n\n[^n]: Never referenced.\n\nMore.\n";
        let items = Items::new(block_offsets(text), &Footnotes::of(text));
        assert!(!items.has_list());
        assert!(items.agree(2));
    }
}
