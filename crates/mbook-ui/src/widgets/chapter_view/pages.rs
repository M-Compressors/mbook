//! The pages of a chapter: where each one starts in the column of text, and
//! how much of the column it shows. Plain functions, tested without a window.
//!
//! The Markdown view of GPUI Kit lays a chapter out as one column, a list
//! item for each top-level block, and tells the height of every item. A page
//! is a stretch of that column no taller than the window that ends between
//! two lines:
//!
//! * a paragraph of words is lines of one height, so it is divided between
//!   any two of them, but not so that one line is left alone at the bottom of
//!   a page or at the top of the next;
//! * a figure (a picture, a diagram or a formula alone in its paragraph) and
//!   a thematic break are never divided: one that does not fit goes to the
//!   next page whole. A figure is made no taller than a page to begin with;
//! * any other block (a list, a quotation, a table, code, the footnotes, a
//!   paragraph with a picture or a formula in its lines) is divided between
//!   its rows, as the Kit drew them ([`Rows`], found by [`scan`]). A row
//!   holds what stands in it, a picture included, so nothing is cut. The rows
//!   are known once the block has been drawn: until then a page that ends in
//!   it is not *settled*, the block goes to the next page whole, and one
//!   taller than a page is cut on the grid of the lines of the text;
//! * a heading is never the last thing on a page.
//!
//! The pages are divided around the start of the page that is shown
//! ([`paginate_at`]): the pages after it follow on from it, and those before
//! it are divided back from it when the pages divided from the start of the
//! text do not meet it.

/// What kind of block an item of the list is, for dividing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlockKind {
    /// A paragraph of words: lines of the height of the text.
    Text,
    /// A heading, which stays with what follows it.
    Heading,
    /// A figure or a thematic break: never divided.
    Whole,
    /// Anything else: divided between the rows the Kit drew.
    Rows,
}

/// One item of the list, as laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Block {
    /// Its height in the column, in pixels, with the gap under it.
    pub(super) height: f32,
    pub(super) kind: BlockKind,
}

/// The measures a chapter is divided by, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Measures {
    /// The height of the window of the text.
    pub(super) page: f32,
    /// The height of a line of a paragraph.
    pub(super) line: f32,
    /// The gap the Kit leaves under a paragraph that another block follows.
    pub(super) gap: f32,
}

/// One page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Page {
    /// The item its first line is in.
    pub(super) item: usize,
    /// How far into that item the page starts, in pixels.
    pub(super) offset: f32,
    /// Where it starts in the column, in pixels from the start of the text.
    pub(super) top: f32,
    /// How much of the column it shows, in pixels; at most the height of the
    /// window.
    pub(super) extent: f32,
    /// Whether its ends are where they stay: `false` while a block it starts
    /// or ends in is divided between rows that have not been seen.
    pub(super) settled: bool,
}

/// Where a block of [`BlockKind::Rows`] may end a page, as far as it has been
/// drawn: in pixels from the top of the block.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Rows {
    /// The stretches of the block whose rows were looked at, ascending and
    /// apart.
    seen: Vec<(f32, f32)>,
    /// The tops of rows that no row above them reaches past, ascending.
    breaks: Vec<f32>,
}

impl Rows {
    /// Takes what [`scan`] found between `from` and `to`. Nothing found is
    /// nothing painted there yet, which is not kept, so that it is asked
    /// again. `true` when something was kept.
    pub(super) fn add(&mut self, from: f32, to: f32, breaks: &[f32]) -> bool {
        if breaks.is_empty() || to <= from {
            return false;
        }
        self.seen.push((from, to));
        self.seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = Vec::with_capacity(self.seen.len());
        for &(start, end) in &self.seen {
            match merged.last_mut() {
                Some(last) if start <= last.1 + EPSILON => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        self.seen = merged;
        self.breaks
            .extend(breaks.iter().copied().filter(|at| at.is_finite()));
        self.breaks.sort_by(f32::total_cmp);
        self.breaks.dedup_by(|a, b| (*a - *b).abs() <= EPSILON);
        true
    }

    /// Whether the rows between `from` and `to` were looked at.
    pub(super) fn covers(&self, from: f32, to: f32) -> bool {
        to <= from + EPSILON
            || self
                .seen
                .iter()
                .any(|&(start, end)| start <= from + EPSILON && end >= to - EPSILON)
    }

    /// Whether a row starts at `at`, and nothing above reaches past it.
    fn is_break(&self, at: f32) -> bool {
        self.breaks.iter().any(|&row| (row - at).abs() <= EPSILON)
    }

    /// Whether the rows at `at` were looked at.
    fn seen_at(&self, at: f32) -> bool {
        self.seen
            .iter()
            .any(|&(start, end)| start <= at + EPSILON && at <= end + EPSILON)
    }
}

/// What a sub-pixel of layout may differ by.
pub(super) const EPSILON: f32 = 0.5;

/// How far [`scan`] moves on through room where no row is drawn, in pixels.
const STEP: f32 = 2.0;

/// The kind of the block whose source is `source`, by the rules of
/// `CommonMark` for the first line of a block. A heading underlined with `=`
/// or `-` reads as a paragraph: it is then divided like one. A paragraph is
/// a figure when it holds one picture and nothing else ([`is_figure`]).
pub(super) fn kind_of(source: &str) -> BlockKind {
    let line = source.lines().next().unwrap_or("");
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent >= 4 || line.trim_start_matches(' ').starts_with('\t') {
        return BlockKind::Rows;
    }
    let line = line.trim_start();
    let hashes = line.bytes().take_while(|&byte| byte == b'#').count();
    if (1..=6).contains(&hashes)
        && line
            .as_bytes()
            .get(hashes)
            .is_none_or(|&byte| byte == b' ' || byte == b'\t')
    {
        return BlockKind::Heading;
    }
    if rule(line) {
        return BlockKind::Whole;
    }
    let list = line
        .strip_prefix(['-', '*', '+'])
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']));
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let ordered = (1..=9).contains(&digits)
        && line[digits..]
            .strip_prefix(['.', ')'])
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']));
    let other = line.starts_with(['>', '|', '<'])
        || line.starts_with("```")
        || line.starts_with("~~~")
        || line.starts_with("[^");
    if list || ordered || other {
        BlockKind::Rows
    } else if is_figure(source) {
        BlockKind::Whole
    } else if source.contains("![") {
        // A picture or a formula among words: a row may be taller than a
        // line, and its height is no longer lines of the text.
        BlockKind::Rows
    } else {
        BlockKind::Text
    }
}

/// Whether the paragraph `source` holds one picture and nothing else, which
/// RFC 0001 makes a figure. A picture named by a reference is told by its
/// form alone: its definition is elsewhere in the chapter.
fn is_figure(source: &str) -> bool {
    use markdown::mdast::Node;
    let source = source.trim();
    if !source.starts_with("![") {
        return false;
    }
    let parsed = markdown::to_mdast(source, &markdown::ParseOptions::gfm()).ok();
    let only =
        parsed
            .as_ref()
            .and_then(Node::children)
            .and_then(|blocks| match blocks.as_slice() {
                [Node::Paragraph(paragraph)] => Some(paragraph.children.as_slice()),
                _ => None,
            });
    match only {
        Some([Node::Image(_) | Node::ImageReference(_)]) => true,
        // `![words][name]` whose definition the parser did not see.
        _ => !source.contains('\n') && source.ends_with(']') && source.matches("![").count() == 1,
    }
}

/// Whether `line` is a thematic break: three or more of one of `-`, `*`, `_`.
fn rule(line: &str) -> bool {
    let marks: Vec<u8> = line
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    marks.len() >= 3
        && matches!(marks[0], b'-' | b'*' | b'_')
        && marks.iter().all(|&mark| mark == marks[0])
}

/// How many lines a paragraph of `height` has: the height is the lines and,
/// unless it is the last block, the gap. `None` when the height is neither,
/// as for a paragraph that holds a picture.
fn lines(height: f32, measures: Measures) -> Option<usize> {
    if measures.line < 1.0 {
        return None;
    }
    [measures.gap, 0.0].into_iter().find_map(|gap| {
        let count = ((height - gap) / measures.line).round();
        let exact = (height - gap - count * measures.line).abs() <= EPSILON;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a count of lines, checked to be at least one"
        )]
        (exact && count >= 1.0).then_some(count as usize)
    })
}

/// A count of lines as a length.
fn span(count: usize, line: f32) -> f32 {
    // A count of lines of one block, far below 2^24.
    #[expect(clippy::cast_precision_loss, reason = "a small count of lines")]
    let count = count as f32;
    count * line
}

/// Where a page that starts at `start` ends on the grid of the lines of the
/// text: the most lines that fit, and at least one.
fn on_grid(start: f32, measures: Measures) -> f32 {
    let line = measures.line.max(1.0);
    let fit = ((measures.page + EPSILON) / line).floor().max(1.0);
    start + fit * line
}

/// Where a page that starts at `start` ends, when `block`, whose top is at
/// `top`, is the first that does not fit above `limit`; and whether that
/// place stays.
fn break_in(
    block: Block,
    top: f32,
    start: f32,
    limit: f32,
    measures: Measures,
    rows: Option<&Rows>,
) -> (f32, bool) {
    let line = measures.line.max(1.0);
    if measures.page < line {
        // A short viewport can only show part of a line. The next page
        // continues that line so large text cannot disappear between pages.
        return (limit, true);
    }
    let count = match block.kind {
        BlockKind::Text => lines(block.height, measures),
        BlockKind::Heading | BlockKind::Whole | BlockKind::Rows => None,
    };
    let Some(count) = count else {
        return match block.kind {
            BlockKind::Text | BlockKind::Rows => {
                between_rows(block, top, start, limit, measures, rows)
            }
            BlockKind::Heading | BlockKind::Whole if top > start + EPSILON => (top, true),
            // Taller than a page: cut on the grid of the text.
            BlockKind::Heading | BlockKind::Whole => (on_grid(start, measures), true),
        };
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a count of lines, not negative"
    )]
    let mut fit = (((limit + EPSILON - top) / line).floor().max(0.0) as usize).min(count);
    let begins_here = top > start + EPSILON;
    // One line is not left alone at the bottom of a page, nor at the top of
    // the next.
    if fit == 1 && count > 1 && begins_here {
        fit = 0;
    }
    if count - fit == 1 && fit >= 3 {
        fit -= 1;
    }
    let cut = top + span(fit, line);
    (if cut > start + EPSILON { cut } else { limit }, true)
}

/// Where a page ends in a block divided between its rows. A block that would
/// fit on a page of its own is divided only when at least two lines of it
/// stay on each side. Until its rows are known, it goes to the next page
/// whole, or is cut on the grid when it is taller than a page.
fn between_rows(
    block: Block,
    top: f32,
    start: f32,
    limit: f32,
    measures: Measures,
    rows: Option<&Rows>,
) -> (f32, bool) {
    let height = block.height.max(0.0);
    let here = (start - top).max(0.0);
    let least = if height <= measures.page + EPSILON {
        2.0 * measures.line.max(1.0)
    } else {
        0.0
    };
    let found = rows.and_then(|rows| {
        rows.breaks.iter().rev().copied().find(|&at| {
            at <= limit - top + EPSILON
                && at > here + EPSILON
                && at - here >= least - EPSILON
                && height - at >= least - EPSILON
        })
    });
    let known = |from: f32| rows.is_some_and(|rows| rows.covers(from, (limit - top).min(height)));
    match found {
        // The last row that fits, and no later one could have.
        Some(at) if known(at) => (top + at, true),
        _ if top > start + EPSILON => (top, known(here)),
        // A guess until the rows of this stretch are seen; for good when one
        // row is taller than the page.
        _ => (on_grid(start, measures), known(here)),
    }
}

/// Whether `block` is divided between the rows the Kit drew of it, which are
/// looked for once it is painted.
pub(super) fn divided_between_rows(block: Block, measures: Measures) -> bool {
    match block.kind {
        BlockKind::Rows => true,
        BlockKind::Text => lines(block.height, measures).is_none(),
        BlockKind::Heading | BlockKind::Whole => false,
    }
}

/// Whether a page that starts `offset` pixels into `block` starts where it
/// stays: between two lines of a paragraph, at a row of a block divided
/// between rows that was seen, anywhere in any other block.
fn starts_settled(block: Block, offset: f32, measures: Measures, rows: Option<&Rows>) -> bool {
    if offset <= EPSILON || measures.page < measures.line.max(1.0) {
        return true;
    }
    match block.kind {
        BlockKind::Text if lines(block.height, measures).is_some() => true,
        BlockKind::Text | BlockKind::Rows => rows.is_some_and(|rows| rows.is_break(offset)),
        BlockKind::Heading | BlockKind::Whole => true,
    }
}

/// Where the page shown at `offset` pixels into `block` starts, as near to
/// that place as the block allows: on a line of a paragraph, at the top of a
/// figure that fits a page, and in a block divided between rows at the row
/// that holds the place once its rows are seen. That row moves to this page
/// whole, unless it starts at or above `above`, where the page before starts
/// (from the top of the block, so less than zero when that page starts in a
/// block before it): the page then starts at the next row, so that the
/// reader is never taken back. While the rows are not seen, the place stays
/// as it is.
pub(super) fn start_at(
    block: Block,
    offset: f32,
    measures: Measures,
    rows: Option<&Rows>,
    above: f32,
) -> f32 {
    let height = block.height.max(0.0);
    let offset = offset.clamp(0.0, height);
    let line = measures.line.max(1.0);
    if offset <= EPSILON {
        return 0.0;
    }
    if measures.page < line {
        return offset;
    }
    match block.kind {
        BlockKind::Text if lines(block.height, measures).is_some() => {
            ((offset + EPSILON) / line).floor() * line
        }
        BlockKind::Heading | BlockKind::Whole if height <= measures.page + EPSILON => 0.0,
        BlockKind::Heading | BlockKind::Whole => offset,
        BlockKind::Text | BlockKind::Rows => {
            let Some(rows) = rows.filter(|rows| rows.seen_at(offset)) else {
                return offset;
            };
            if let Some(&at) = rows
                .breaks
                .iter()
                .find(|&&row| (row - offset).abs() <= EPSILON)
            {
                return at;
            }
            let up = rows.breaks.iter().rev().copied().find(|&row| row < offset);
            let down = rows.breaks.iter().copied().find(|&row| row > offset);
            match (up, down) {
                (Some(up), _) if up > above + EPSILON => up,
                (_, Some(down)) => down,
                _ => offset,
            }
        }
    }
}

/// Divides the column of `blocks` into pages one of which starts at `at`,
/// the start of the page that is shown. `rows` gives the rows seen of a
/// block, by item. A text without blocks has one empty page. When the pages divided from the
/// start of the text do not meet it, the pages after it follow on from it
/// and those before it are divided back from it ([`Column::backward`]), so
/// that only the first page of the text is shorter. What is learnt of the
/// text, the rows of a block or the height of the window, thus moves the
/// ends of the pages around the reader and never the reader. A text that
/// fits one page is one page wherever `at` is.
pub(super) fn paginate_at<'rows>(
    blocks: &[Block],
    measures: Measures,
    rows: &dyn Fn(usize) -> Option<&'rows Rows>,
    at: f32,
) -> Vec<Page> {
    let mut tops = Vec::with_capacity(blocks.len() + 1);
    let mut total = 0.0_f32;
    for block in blocks {
        tops.push(total);
        total += block.height.max(0.0);
    }
    if measures.page < 1.0 || total <= measures.page + EPSILON {
        return vec![Page {
            item: 0,
            offset: 0.0,
            top: 0.0,
            extent: total.min(measures.page.max(0.0)),
            settled: true,
        }];
    }
    let column = Column {
        blocks,
        tops,
        total,
        measures,
        rows,
    };
    let pages = column.forward(0.0);
    let met = at <= EPSILON
        || at >= total - EPSILON
        || pages.iter().any(|page| (page.top - at).abs() <= EPSILON);
    if met {
        return pages;
    }
    let mut pages = column.backward(at);
    pages.extend(column.forward(at));
    pages
}

/// The column of a text being divided into pages.
struct Column<'blocks, 'rows> {
    blocks: &'blocks [Block],
    /// Where each block starts.
    tops: Vec<f32>,
    /// The height of all of them.
    total: f32,
    measures: Measures,
    rows: &'blocks dyn Fn(usize) -> Option<&'rows Rows>,
}

impl Column<'_, '_> {
    /// The block a page that starts at `y` starts in: the last that starts
    /// there, so not one without height before it.
    fn item_at(&self, y: f32) -> usize {
        self.tops
            .partition_point(|&top| top <= y + EPSILON)
            .saturating_sub(1)
    }

    /// The page from `start` to `end`.
    fn page(&self, start: f32, end: f32, settled: bool) -> Page {
        let item = self.item_at(start);
        let offset = start - self.tops[item];
        Page {
            item,
            offset,
            top: start,
            extent: (end - start).min(self.measures.page),
            settled: settled
                && starts_settled(self.blocks[item], offset, self.measures, (self.rows)(item)),
        }
    }

    /// The pages from `start` to the end of the text, each as long as it
    /// can be.
    fn forward(&self, start: f32) -> Vec<Page> {
        let (blocks, tops, measures) = (self.blocks, &self.tops, self.measures);
        let mut pages = Vec::new();
        let mut start = start;
        while start < self.total - EPSILON {
            let item = self.item_at(start);
            let limit = start + measures.page;
            // The first block whose text does not end above the limit.
            let mut index = item;
            let mut cut = self.total;
            let mut settled = true;
            while index < blocks.len() {
                let block = blocks[index];
                let top = tops[index];
                let text_end = match (block.kind, lines(block.height, measures)) {
                    (BlockKind::Text, Some(count)) => top + span(count, measures.line),
                    _ => top + block.height,
                };
                if text_end > limit + EPSILON {
                    (cut, settled) =
                        break_in(block, top, start, limit, measures, (self.rows)(index));
                    break;
                }
                index += 1;
            }
            // A heading goes with what follows it.
            while index < blocks.len()
                && index > 0
                && (cut - tops[index]).abs() <= EPSILON
                && blocks[index - 1].kind == BlockKind::Heading
                && tops[index - 1] > start + EPSILON
            {
                index -= 1;
                cut = tops[index];
            }
            pages.push(self.page(start, cut, settled));
            start = cut;
        }
        pages
    }

    /// The pages from the start of the text to `end`, divided back from
    /// `end`: each starts as early as it can and still fit, and the first
    /// page takes what is left.
    fn backward(&self, end: f32) -> Vec<Page> {
        let mut pages = Vec::new();
        let mut end = end;
        while end > EPSILON {
            let (start, settled) = self.start_before(end);
            let start = if start <= EPSILON { 0.0 } else { start };
            pages.push(self.page(start, end, settled));
            end = start;
        }
        pages.reverse();
        pages
    }

    /// Where the page that ends at `end` starts: the earliest place a page
    /// may start that is less than a page above `end`, and whether it stays.
    /// Always above `end`. A heading within reach is such a place, so one
    /// above the start stays with what follows it whenever it can.
    fn start_before(&self, end: f32) -> (f32, bool) {
        let from = end - self.measures.page;
        if from <= EPSILON {
            return (0.0, true);
        }
        let mut index = self.item_at(from);
        while index < self.blocks.len() && self.tops[index] < end - EPSILON {
            if let Some(start) = self.start_in(index, from, end) {
                return start;
            }
            index += 1;
        }
        // Nothing within reach may start a page, as in a figure taller than
        // a page: it is cut where the page must start.
        (from, true)
    }

    /// The earliest place in the block `index` between `from` and `end`
    /// where a page may start, and whether it stays: its top, a line of a
    /// paragraph that leaves no line alone, or a row seen of a block divided
    /// between rows. In such a block whose rows are not seen, `from` itself,
    /// as a guess.
    fn start_in(&self, index: usize, from: f32, end: f32) -> Option<(f32, bool)> {
        let (block, top, measures) = (self.blocks[index], self.tops[index], self.measures);
        if top >= from - EPSILON {
            return Some((top, true));
        }
        let height = block.height.max(0.0);
        let (low, high) = (from - top, (end - top).min(height));
        let line = measures.line.max(1.0);
        match (block.kind, lines(block.height, measures)) {
            (BlockKind::Text, Some(count)) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a count of lines, not negative"
                )]
                let first = ((low - EPSILON) / line).ceil().max(1.0) as usize;
                // One line is not left alone at the bottom of the page before,
                // nor at the top of this one.
                (first..count)
                    .filter(|&at| at != 1 && !(at + 1 == count && at >= 3))
                    .map(|at| span(at, line))
                    .find(|&at| at < high - EPSILON)
                    .map(|at| (top + at, true))
            }
            (BlockKind::Text | BlockKind::Rows, _) => {
                let least = if height <= measures.page + EPSILON {
                    2.0 * line
                } else {
                    0.0
                };
                match (self.rows)(index) {
                    Some(rows) if rows.covers(low, high) => rows
                        .breaks
                        .iter()
                        .copied()
                        .find(|&at| {
                            at >= low - EPSILON
                                && at < high - EPSILON
                                && at >= least - EPSILON
                                && height - at >= least - EPSILON
                        })
                        .map(|at| (top + at, true)),
                    _ => Some((from, false)),
                }
            }
            (BlockKind::Heading | BlockKind::Whole, _) => None,
        }
    }
}

/// The page that shows the place `y` of the column.
pub(super) fn page_at(pages: &[Page], y: f32) -> usize {
    pages
        .partition_point(|page| page.top <= y + EPSILON)
        .saturating_sub(1)
}

/// Where a page may end in the stretch `from..to` of a drawn block, found by
/// asking `row` for the row the Kit drew at a point, as its top and bottom.
/// Every place is asked at each of `xs`, so that rows beside each other, as
/// in the cells of a table, are all found. Answers the tops of the rows that
/// no row above them reaches past, the first row met included even when it
/// starts above `from`.
pub(super) fn scan(
    xs: &[f32],
    from: f32,
    to: f32,
    mut row: impl FnMut(f32, f32) -> Option<(f32, f32)>,
) -> Vec<f32> {
    let mut breaks = Vec::new();
    // The bottom of the rows met so far.
    let mut end = f32::NEG_INFINITY;
    let mut y = from + EPSILON;
    while y < to {
        let mut band: Option<(f32, f32)> = None;
        for &x in xs {
            let Some((top, bottom)) = row(x, y) else {
                continue;
            };
            if top <= y + EPSILON && bottom > y {
                band = Some(band.map_or((top, bottom), |(t, b)| (t.min(top), b.max(bottom))));
            }
        }
        match band {
            None => y += STEP,
            Some((top, bottom)) => {
                if top >= end - EPSILON {
                    breaks.push(top);
                }
                end = end.max(bottom);
                y = y.max(end) + EPSILON;
            }
        }
    }
    breaks
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Measures = Measures {
        page: 100.0,
        line: 10.0,
        gap: 4.0,
    };

    fn text(lines: usize) -> Block {
        Block {
            height: span(lines, M.line) + M.gap,
            kind: BlockKind::Text,
        }
    }

    fn whole(height: f32) -> Block {
        Block {
            height,
            kind: BlockKind::Whole,
        }
    }

    fn rows(height: f32) -> Block {
        Block {
            height,
            kind: BlockKind::Rows,
        }
    }

    /// The pages of `blocks` from the start of the text.
    fn paginate<'rows>(
        blocks: &[Block],
        measures: Measures,
        rows: &dyn Fn(usize) -> Option<&'rows Rows>,
    ) -> Vec<Page> {
        paginate_at(blocks, measures, rows, 0.0)
    }

    fn no_rows(_: usize) -> Option<&'static Rows> {
        None
    }

    fn heading(height: f32) -> Block {
        Block {
            height,
            kind: BlockKind::Heading,
        }
    }

    /// The top of the item `item` in the column of `blocks`.
    fn top_of(blocks: &[Block], item: usize) -> f32 {
        blocks
            .iter()
            .take(item)
            .map(|block| block.height.max(0.0))
            .sum()
    }

    fn tops(pages: &[Page]) -> Vec<f32> {
        pages.iter().map(|page| page.top).collect()
    }

    #[test]
    fn the_first_line_of_a_block_tells_its_kind() {
        assert_eq!(kind_of("Plain words.\nMore."), BlockKind::Text);
        assert_eq!(kind_of("# Title"), BlockKind::Heading);
        assert_eq!(kind_of("  ###### Deep"), BlockKind::Heading);
        assert_eq!(kind_of("#hashtag"), BlockKind::Text);
        assert_eq!(kind_of("####### seven"), BlockKind::Text);
        assert_eq!(kind_of("#"), BlockKind::Heading);
        for rows in [
            "- item",
            "* item",
            "+ item",
            "-",
            "1. one",
            "12) twelve",
            "> quote",
            "| a | b |",
            "```rust",
            "~~~",
            "[^1]: note",
            "<div>",
            "    indented code",
            "\tcode",
        ] {
            assert_eq!(kind_of(rows), BlockKind::Rows, "{rows:?}");
        }
        for whole in ["---", "* * *", "___"] {
            assert_eq!(kind_of(whole), BlockKind::Whole, "{whole:?}");
        }
        assert_eq!(kind_of("-not a list"), BlockKind::Text);
        assert_eq!(kind_of("1.5 is a number"), BlockKind::Text);
        assert_eq!(kind_of("1234567890. too long"), BlockKind::Text);
        assert_eq!(kind_of("**bold** start"), BlockKind::Text);
        assert_eq!(kind_of(""), BlockKind::Text);
    }

    #[test]
    fn a_picture_alone_in_its_paragraph_is_never_divided() {
        for figure in [
            "![A map](img/map.avif)\n",
            "![A map](img/map.avif \"The valley\")",
            "![E = mc²](math/e.tex)",
            "![A map][map]",
        ] {
            assert_eq!(kind_of(figure), BlockKind::Whole, "{figure:?}");
        }
    }

    #[test]
    fn a_paragraph_with_a_picture_among_words_is_divided_between_rows() {
        for mixed in [
            "The train kept ![v = s / t](math/speed.tex) all the way.",
            "![A map](img/map.avif) and the words after it.",
            "![One](a.avif) ![Two](b.avif)",
            "Words first.\n![A map][map]",
            "![A map](img/map.avif)\n===",
        ] {
            assert_eq!(kind_of(mixed), BlockKind::Rows, "{mixed:?}");
        }
    }

    #[test]
    fn a_text_that_fits_is_one_page() {
        let pages = paginate(&[text(3), text(4)], M, &no_rows);
        assert_eq!(pages.len(), 1);
        assert!((pages[0].extent - 78.0).abs() < 0.01);
    }

    #[test]
    fn a_text_without_blocks_is_one_empty_page() {
        let pages = paginate(&[], M, &no_rows);
        assert_eq!(pages.len(), 1);
        assert!(pages[0].extent.abs() < f32::EPSILON);
    }

    #[test]
    fn a_window_without_height_has_one_page() {
        let none = Measures { page: 0.0, ..M };
        assert_eq!(paginate(&[text(50)], none, &no_rows).len(), 1);
    }

    #[test]
    fn a_long_paragraph_is_divided_between_lines() {
        let pages = paginate(&[text(25)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 100.0, 200.0]);
        assert!(pages.iter().all(|page| page.item == 0));
        assert!((pages[1].offset - 100.0).abs() < 0.01);
        assert!((pages[2].extent - 54.0).abs() < 0.01);
    }

    #[test]
    fn a_page_ends_at_the_last_whole_line() {
        let high = Measures { page: 105.0, ..M };
        let pages = paginate(&[text(25)], high, &no_rows);
        assert!((pages[0].extent - 100.0).abs() < 0.01);
        assert!((pages[1].top - 100.0).abs() < 0.01);
    }

    #[test]
    fn the_gap_under_a_paragraph_may_hang_over_the_page() {
        // Ten lines fill the page; the gap under them does not need room.
        let pages = paginate(&[text(10), text(2)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 104.0]);
        assert!((pages[0].extent - 100.0).abs() < 0.01);
    }

    #[test]
    fn one_line_is_not_left_at_the_bottom_of_a_page() {
        // 84 pixels are taken; one line of the next paragraph would fit.
        let pages = paginate(&[text(8), text(5)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 84.0]);
        assert_eq!(pages[1].item, 1);
    }

    #[test]
    fn one_line_is_not_left_at_the_top_of_a_page() {
        // Eleven lines: ten would fit, which would leave one.
        let pages = paginate(&[text(11)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 90.0]);
    }

    #[test]
    fn a_paragraph_of_two_lines_is_not_divided_to_avoid_a_single_line() {
        let pages = paginate(&[text(9), text(2)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 94.0]);
    }

    #[test]
    fn a_block_that_does_not_fit_goes_to_the_next_page_whole() {
        let pages = paginate(&[text(6), whole(60.0), text(2)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 64.0]);
        assert!((pages[0].extent - 64.0).abs() < 0.01);
        assert_eq!(pages[1].item, 1);
    }

    #[test]
    fn a_block_taller_than_a_page_is_cut_on_the_lines_of_the_text() {
        let pages = paginate(&[whole(250.0)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 100.0, 200.0]);
    }

    #[test]
    fn a_tall_block_starts_its_own_page() {
        let pages = paginate(&[text(2), whole(150.0)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 24.0, 124.0]);
    }

    #[test]
    fn a_heading_goes_with_what_follows_it() {
        let pages = paginate(&[text(6), heading(20.0), whole(60.0)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 64.0]);
        assert_eq!(pages[1].item, 1);
    }

    #[test]
    fn headings_in_a_row_go_together() {
        let pages = paginate(
            &[text(4), heading(20.0), heading(20.0), whole(60.0)],
            M,
            &no_rows,
        );
        assert_eq!(tops(&pages), [0.0, 44.0]);
    }

    #[test]
    fn a_heading_at_the_top_of_a_page_stays_there() {
        let pages = paginate(&[heading(30.0), whole(90.0), text(1)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 30.0]);
    }

    #[test]
    fn a_paragraph_whose_height_is_not_lines_is_kept_whole() {
        let odd = Block {
            height: 57.0,
            kind: BlockKind::Text,
        };
        let pages = paginate(&[text(6), odd], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 64.0]);
    }

    #[test]
    fn the_last_paragraph_has_no_gap() {
        let last = Block {
            height: 50.0,
            kind: BlockKind::Text,
        };
        let pages = paginate(&[text(8), last], M, &no_rows);
        // Lines without a gap: one alone would fit, so it starts the next page.
        assert_eq!(tops(&pages), [0.0, 84.0]);
        assert_eq!(lines(50.0, M), Some(5));
        assert_eq!(lines(54.0, M), Some(5));
        assert_eq!(lines(57.0, M), None);
        assert_eq!(lines(4.0, M), None);
    }

    #[test]
    fn a_page_lower_than_a_line_still_moves_on() {
        let low = Measures { page: 6.0, ..M };
        let pages = paginate(&[text(3)], low, &no_rows);
        assert_eq!(pages.len(), 5, "{pages:?}");
        assert!(
            pages
                .windows(2)
                .all(|pair| (pair[1].top - pair[0].top - pair[0].extent).abs() < 0.01)
        );
        let pages = paginate(&[whole(30.0)], low, &no_rows);
        assert!(
            pages
                .windows(2)
                .all(|pair| (pair[1].top - pair[0].top - pair[0].extent).abs() < 0.01)
        );
    }

    #[test]
    fn lines_without_a_height_divide_nothing() {
        let flat = Measures { line: 0.0, ..M };
        assert_eq!(lines(50.0, flat), None);
        let pages = paginate(&[text(30)], flat, &no_rows);
        assert!(pages.windows(2).all(|pair| pair[1].top > pair[0].top));
    }

    #[test]
    fn every_page_but_the_last_ends_where_the_next_starts() {
        let blocks = [
            heading(30.0),
            text(7),
            whole(45.0),
            text(31),
            heading(22.0),
            text(3),
            whole(180.0),
            text(12),
        ];
        let pages = paginate(&blocks, M, &no_rows);
        for pair in pages.windows(2) {
            assert!(pair[0].extent <= M.page + 0.01, "{pair:?}");
            assert!(
                pair[1].top >= pair[0].top + pair[0].extent - 0.01,
                "{pair:?}"
            );
            assert!(
                pair[1].top - pair[0].top <= M.page + M.gap + 0.01,
                "{pair:?}"
            );
        }
        for page in &pages {
            assert!((top_of(&blocks, page.item) + page.offset - page.top).abs() < 0.01);
        }
    }

    #[test]
    fn a_place_of_the_column_is_on_the_page_that_shows_it() {
        let pages = paginate(&[text(25)], M, &no_rows);
        assert_eq!(page_at(&pages, 0.0), 0);
        assert_eq!(page_at(&pages, 99.0), 0);
        assert_eq!(page_at(&pages, 100.0), 1);
        assert_eq!(page_at(&pages, 5000.0), 2);
        assert_eq!(page_at(&pages, -5.0), 0);
        assert_eq!(page_at(&[], 10.0), 0);
    }

    #[test]
    fn the_top_of_an_item_is_the_heights_before_it() {
        let blocks = [text(1), whole(30.0), text(2)];
        assert!(top_of(&blocks, 0).abs() < f32::EPSILON);
        assert!((top_of(&blocks, 2) - 44.0).abs() < 0.01);
        assert!((top_of(&blocks, 9) - 68.0).abs() < 0.01);
    }

    /// The rows of a block, seen from `from` to `to`, with `breaks`.
    fn seen(from: f32, to: f32, breaks: &[f32]) -> Rows {
        let mut rows = Rows::default();
        rows.add(from, to, breaks);
        rows
    }

    #[test]
    fn a_block_of_rows_ends_a_page_at_the_last_row_that_fits() {
        // A list of rows 37 pixels apart after six lines of words: no row
        // fits under them, and then two rows fit on each page.
        let blocks = [text(6), rows(370.0)];
        let breaks: Vec<f32> = (0..10_u8).map(|row| 37.0 * f32::from(row)).collect();
        let known = seen(0.0, 370.0, &breaks);
        let pages = paginate(&blocks, M, &|item| (item == 1).then_some(&known));
        assert_eq!(
            tops(&pages),
            [
                0.0,
                64.0,
                64.0 + 74.0,
                64.0 + 148.0,
                64.0 + 222.0,
                64.0 + 296.0
            ]
        );
        assert!(pages.iter().all(|page| page.settled), "{pages:?}");
    }

    #[test]
    fn a_block_of_rows_is_not_divided_to_leave_less_than_two_lines() {
        // 36 pixels left: a row of 15 would fit, but that is less than two
        // lines, so the block goes to the next page whole.
        let blocks = [text(6), rows(90.0)];
        let known = seen(0.0, 90.0, &[0.0, 15.0, 50.0, 75.0]);
        let pages = paginate(&blocks, M, &|item| (item == 1).then_some(&known));
        assert_eq!(tops(&pages), [0.0, 64.0]);
        assert!(pages[0].settled);
    }

    #[test]
    fn a_block_of_rows_not_yet_seen_goes_whole_and_leaves_the_page_unsettled() {
        let pages = paginate(&[text(6), rows(90.0)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 64.0]);
        assert!(!pages[0].settled);
        assert!(pages[1].settled);
    }

    #[test]
    fn a_tall_block_of_rows_is_cut_on_the_grid_until_its_rows_are_seen() {
        let pages = paginate(&[rows(250.0)], M, &no_rows);
        assert_eq!(tops(&pages), [0.0, 100.0, 200.0]);
        assert!(!pages[0].settled && !pages[1].settled);
        // Rows of 37 pixels: the cut moves up to the top of the row it was
        // in, and the pages start where rows start.
        let breaks: Vec<f32> = (0..7_u8).map(|row| 37.0 * f32::from(row)).collect();
        let known = seen(0.0, 250.0, &breaks);
        let pages = paginate(&[rows(250.0)], M, &|_| Some(&known));
        assert_eq!(tops(&pages), [0.0, 74.0, 148.0, 222.0]);
        assert!(pages.iter().all(|page| page.settled), "{pages:?}");
    }

    #[test]
    fn rows_seen_on_the_page_shown_move_no_page_before_it() {
        // The table was not seen when the first page was made: it went to
        // the second page whole. Rows seen on the second page would let the
        // first reach into it, but the second keeps its start.
        let blocks = [text(5), rows(250.0)];
        let unseen = paginate(&blocks, M, &no_rows);
        assert_eq!(tops(&unseen), [0.0, 54.0, 154.0, 254.0]);
        let breaks: Vec<f32> = (0..7_u8).map(|row| 37.0 * f32::from(row)).collect();
        let known = seen(0.0, 100.0, &breaks);
        let rows_of = |item: usize| (item == 1).then_some(&known);
        assert!((paginate(&blocks, M, &rows_of)[1].top - (54.0 + 37.0)).abs() < 0.01);
        let pages = paginate_at(&blocks, M, &rows_of, 54.0);
        assert_eq!(
            (pages[0].top, pages[0].extent),
            (unseen[0].top, unseen[0].extent)
        );
        assert_eq!(
            (pages[1].item, pages[1].offset, pages[1].top),
            (1, 0.0, 54.0)
        );
        assert!((pages[1].extent - 74.0).abs() < 0.01, "{pages:?}");
        assert!(pages[1].settled, "{pages:?}");
    }

    #[test]
    fn the_page_before_the_one_shown_ends_where_it_starts() {
        let pages = paginate(&[text(25)], M, &no_rows);
        assert_eq!(paginate_at(&[text(25)], M, &no_rows, pages[2].top), pages);
        // A start between the ends of the pages: the pages after follow on
        // from it, those before are divided back from it, and the first
        // page is the shorter one.
        let pages = paginate_at(&[text(25)], M, &no_rows, 130.0);
        assert_eq!(tops(&pages), [0.0, 30.0, 130.0, 230.0]);
        assert!((pages[0].extent - 30.0).abs() < 0.01, "{pages:?}");
        assert!((pages[1].extent - 100.0).abs() < 0.01, "{pages:?}");
        assert!(pages.iter().all(|page| page.settled), "{pages:?}");
        assert_eq!(page_at(&pages, 130.0), 2);
    }

    #[test]
    fn pages_divided_back_leave_no_line_alone() {
        // Ten lines and twenty. The page before the one at the ninth line of
        // the second paragraph would take the last line of the first alone,
        // so it starts at the second; the one before that would leave the
        // first line alone at the bottom of the first page.
        let blocks = [text(10), text(20)];
        let pages = paginate_at(&blocks, M, &no_rows, 184.0);
        assert_eq!(tops(&pages)[..4], [0.0, 20.0, 104.0, 184.0]);
        assert!(pages.iter().all(|page| page.settled), "{pages:?}");
        assert_eq!((pages[2].item, pages[2].offset), (1, 0.0));
    }

    #[test]
    fn pages_divided_back_through_rows_not_seen_are_guesses() {
        let pages = paginate_at(&[rows(300.0)], M, &no_rows, 250.0);
        assert_eq!(tops(&pages)[..4], [0.0, 50.0, 150.0, 250.0]);
        assert!(!pages[1].settled && !pages[2].settled, "{pages:?}");
    }

    #[test]
    fn pages_divided_back_through_rows_seen_start_at_rows() {
        let breaks: Vec<f32> = (0..9_u8).map(|row| 37.0 * f32::from(row)).collect();
        let known = seen(0.0, 300.0, &breaks);
        let rows_of = |_: usize| Some(&known);
        let pages = paginate_at(&[rows(300.0)], M, &rows_of, 259.0);
        assert_eq!(tops(&pages)[..5], [0.0, 37.0, 111.0, 185.0, 259.0]);
        assert!(pages.iter().all(|page| page.settled), "{pages:?}");
    }

    #[test]
    fn a_page_divided_back_cuts_a_figure_taller_than_a_page() {
        let pages = paginate_at(&[whole(300.0), text(10)], M, &no_rows, 250.0);
        assert_eq!(tops(&pages)[..4], [0.0, 50.0, 150.0, 250.0]);
        // Pages that meet the start shown are kept as they are.
        let met = paginate_at(&[whole(300.0), text(10)], M, &no_rows, 300.0);
        assert_eq!(met, paginate(&[whole(300.0), text(10)], M, &no_rows));
    }

    #[test]
    fn a_page_divided_back_leaves_two_lines_of_a_short_block_of_rows() {
        // The block fits a page, so a page starting in it leaves at least
        // two lines of it on each side.
        let known = seen(0.0, 80.0, &[0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0]);
        let rows_of = |item: usize| (item == 0).then_some(&known);
        let pages = paginate_at(&[rows(80.0), text(20)], M, &rows_of, 140.0);
        assert_eq!(tops(&pages)[..3], [0.0, 40.0, 140.0]);
        let pages = paginate_at(&[rows(80.0), text(20)], M, &rows_of, 175.0);
        assert_eq!(tops(&pages)[..2], [0.0, 80.0], "{pages:?}");
    }

    #[test]
    fn a_page_does_not_start_in_a_block_without_height() {
        let empty = Block {
            height: 0.0,
            kind: BlockKind::Rows,
        };
        let blocks = [text(5), empty, text(20)];
        let pages = paginate_at(&blocks, M, &no_rows, 54.0);
        assert_eq!(
            (pages[1].item, pages[1].offset, pages[1].top),
            (2, 0.0, 54.0)
        );
    }

    #[test]
    fn a_text_that_fits_is_one_page_wherever_the_page_shown_starts() {
        let pages = paginate_at(&[text(5)], M, &no_rows, 30.0);
        assert_eq!(tops(&pages), [0.0]);
    }

    #[test]
    fn a_page_shown_starts_on_a_line_of_a_paragraph() {
        let block = text(25);
        assert!((start_at(block, 47.0, M, None, 0.0) - 40.0).abs() < 0.01);
        assert!((start_at(block, 49.8, M, None, 0.0) - 50.0).abs() < 0.01);
        assert!(start_at(block, 0.3, M, None, 0.0).abs() < 0.01);
        assert!(start_at(block, -5.0, M, None, 0.0).abs() < 0.01);
    }

    #[test]
    fn a_page_shown_starts_at_the_top_of_a_figure_that_fits() {
        assert!(start_at(whole(80.0), 30.0, M, None, 0.0).abs() < 0.01);
        assert!(start_at(heading(80.0), 30.0, M, None, 0.0).abs() < 0.01);
        // One taller than a page stays cut where it was.
        assert!((start_at(whole(300.0), 130.0, M, None, 0.0) - 130.0).abs() < 0.01);
    }

    #[test]
    fn a_page_shown_starts_at_the_row_that_holds_its_place() {
        let block = rows(250.0);
        let known = seen(60.0, 160.0, &[37.0, 74.0, 111.0, 148.0]);
        // At a row it stays; inside one, the row moves to it whole.
        assert!((start_at(block, 74.2, M, Some(&known), -54.0) - 74.0).abs() < 0.01);
        assert!((start_at(block, 90.0, M, Some(&known), -54.0) - 74.0).abs() < 0.01);
        // Not when that row starts where the page before does: the page
        // starts at the next row.
        assert!((start_at(block, 90.0, M, Some(&known), 74.0) - 111.0).abs() < 0.01);
        // A row taller than what is left of the block has no next row.
        let tall = seen(0.0, 250.0, &[0.0]);
        assert!((start_at(block, 90.0, M, Some(&tall), 0.0) - 90.0).abs() < 0.01);
    }

    #[test]
    fn a_page_shown_stays_where_it_is_until_its_rows_are_seen() {
        let block = rows(250.0);
        assert!((start_at(block, 90.0, M, None, 0.0) - 90.0).abs() < 0.01);
        let elsewhere = seen(150.0, 250.0, &[160.0, 200.0]);
        assert!((start_at(block, 90.0, M, Some(&elsewhere), 0.0) - 90.0).abs() < 0.01);
        // A page lower than a line is cut anywhere.
        let low = Measures { page: 5.0, ..M };
        let known = seen(60.0, 160.0, &[74.0]);
        assert!((start_at(block, 90.0, low, Some(&known), 0.0) - 90.0).abs() < 0.01);
    }

    /// Rows of a list: `rows` of `height` pixels with `gap` between them,
    /// from 0 down.
    fn list_rows(rows: usize, height: f32, gap: f32) -> impl Fn(f32, f32) -> Option<(f32, f32)> {
        move |_, y| {
            let pitch = height + gap;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a test"
            )]
            let index = ((y / pitch).floor().max(0.0) as usize).min(rows - 1);
            #[expect(clippy::cast_precision_loss, reason = "a test")]
            let top = index as f32 * pitch;
            // The nearest row, as the hit testing of the Kit answers.
            Some((top, top + height))
        }
    }

    #[test]
    fn a_page_inside_a_block_of_rows_is_settled_once_it_starts_at_a_row() {
        let half = seen(100.0, 200.0, &[111.0, 148.0, 185.0]);
        let pages = paginate(&[rows(250.0)], M, &|_| Some(&half));
        // The first page was never seen; its end is a guess on the grid, and
        // so is the start of the second.
        assert!(!pages[0].settled);
        assert!(!pages[1].settled);
    }

    #[test]
    fn a_row_taller_than_what_is_left_starts_the_next_page() {
        // A picture of 80 pixels is one row of a mixed paragraph; it does not
        // fit under five lines, so the page ends above it.
        let blocks = [text(5), rows(32.0 + 80.0 + 32.0)];
        let known = seen(0.0, 144.0, &[0.0, 32.0, 112.0]);
        let pages = paginate(&blocks, M, &|item| (item == 1).then_some(&known));
        assert_eq!(tops(&pages), [0.0, 54.0 + 32.0, 54.0 + 112.0]);
    }

    #[test]
    fn only_rows_and_odd_paragraphs_are_divided_between_rows() {
        assert!(divided_between_rows(rows(40.0), M));
        assert!(!divided_between_rows(text(3), M));
        assert!(divided_between_rows(
            Block {
                height: 57.0,
                kind: BlockKind::Text
            },
            M
        ));
        assert!(!divided_between_rows(whole(40.0), M));
        assert!(!divided_between_rows(heading(40.0), M));
    }

    #[test]
    fn rows_seen_twice_are_joined() {
        let mut rows = seen(0.0, 50.0, &[0.0, 25.0]);
        assert!(rows.add(40.0, 120.0, &[50.0, 75.0, 25.0, f32::NAN]));
        assert_eq!(rows.seen, [(0.0, 120.0)]);
        assert_eq!(rows.breaks, [0.0, 25.0, 50.0, 75.0]);
        assert!(rows.covers(10.0, 110.0));
        assert!(rows.add(300.0, 320.0, &[305.0]));
        assert!(!rows.covers(100.0, 310.0));
        assert!(rows.covers(7.0, 7.0));
    }

    #[test]
    fn a_stretch_where_nothing_was_found_is_not_kept() {
        let mut rows = Rows::default();
        assert!(!rows.add(0.0, 100.0, &[]));
        assert!(!rows.add(50.0, 50.0, &[50.0]));
        assert_eq!(rows, Rows::default());
        assert!(!rows.covers(0.0, 100.0));
    }

    #[test]
    fn scanning_finds_the_top_of_every_row() {
        let breaks = scan(&[10.0], 0.0, 200.0, list_rows(6, 32.0, 5.0));
        assert_eq!(breaks, [0.0, 37.0, 74.0, 111.0, 148.0, 185.0]);
    }

    #[test]
    fn scanning_from_inside_a_row_finds_where_it_starts() {
        let breaks = scan(&[10.0], 50.0, 120.0, list_rows(6, 32.0, 5.0));
        assert_eq!(breaks, [37.0, 74.0, 111.0]);
    }

    #[test]
    fn a_row_that_reaches_past_another_hides_its_top() {
        // Two cells: the left has rows of 20, the right one row of 50.
        let cells = |x: f32, y: f32| {
            if x < 100.0 {
                let top = (y / 20.0).floor() * 20.0;
                Some((top, top + 20.0))
            } else {
                (y < 50.0).then_some((0.0, 50.0))
            }
        };
        let breaks = scan(&[10.0, 150.0], 0.0, 100.0, cells);
        assert_eq!(breaks, [0.0, 60.0, 80.0]);
    }

    #[test]
    fn scanning_steps_over_room_where_nothing_is_drawn() {
        let gap = |_: f32, y: f32| {
            if y < 30.0 {
                Some((0.0, 30.0))
            } else if y >= 70.0 {
                Some((70.0, 100.0))
            } else {
                // The hit testing gives the nearest row, which is not here.
                Some((0.0, 30.0))
            }
        };
        assert_eq!(scan(&[5.0], 0.0, 100.0, gap), [0.0, 70.0]);
        assert_eq!(scan(&[5.0], 0.0, 100.0, |_, _| None), Vec::<f32>::new());
    }
}
