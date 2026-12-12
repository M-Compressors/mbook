//! The text of a chapter, as the reader and the preview of the editor show it.
//!
//! [`ChapterView`] is the Markdown view of GPUI Kit in its virtualised form,
//! set in the typeface, size, line height and page tone of the
//! [`Appearance`]. It knows nothing of files: the owner hands it Markdown,
//! and optionally a way to find the pictures of the text.
//!
//! The text is moved through in one of two ways:
//!
//! * **scrolled**, in the preview of the editor;
//! * **a page at a time**, in the reader. The Kit lays the chapter out as one
//!   column and tells the height of every block; [`pages`] divides that
//!   column into pages that end between two lines, and never inside a
//!   figure or a row of a block. Where the rows of a block are is asked of
//!   the hit testing of the Kit once the block is painted: a page that ends
//!   in such a block waits under a sheet of paper, with the whole sheet
//!   painted, for a frame until its rows are seen. Whatever is learnt after,
//!   rows seen or another height of the window, the pages are divided again
//!   around the start of the page shown, which stays, so a turn forward
//!   always shows what follows. The page shows only its own lines and leaves
//!   the rest of the sheet blank. With motion, the
//!   page that leaves is drawn by a second view of the text over or under
//!   the page turned to, as a leaf of paper (`turn.rs`).
//!
//! # What the Kit does and does not give
//!
//! * **Blocks.** The view lays out one list item for each top-level block of
//!   the document, in source order. The Kit does not say where an item starts
//!   in the source, so the widget keeps the offsets of the blocks (given by
//!   the owner, or found on the background) and maps the top item of the list
//!   to one of them while the counts agree; when they do not, it uses the
//!   position as a fraction of the text ([`blocks`]).
//! * **Pictures.** An image is sized by its pixels, and its source may be a
//!   function that answers `None` while the image is not there. The Kit then
//!   measures the image at a small square, so the text would jump when the
//!   picture arrives. The widget therefore answers with a transparent image of
//!   the size the picture will have until the real one is ready, and the text
//!   keeps its place ([`layout::picture_size`]). A picture the owner does
//!   not know is not fetched: nothing is drawn for it and the view never
//!   reaches the network.
//! * **Diagrams and formulas.** The Kit shows pictures only. A picture whose
//!   destination is a diagram or a formula of the book is taken from it by
//!   two plugins, which draw what the widget drew of its source on the
//!   background ([`figures`]). The text is handed to the Kit when its figures
//!   are drawn, so that it is laid out once, at its final heights.
//! * **Rows.** The Kit does not tell where the lines of a block are. Its hit
//!   testing gives, for a point it painted, the place in the source and the
//!   box of the caret there, which is as tall as its row or as the picture it
//!   stands beside; [`pages::scan`] reads the rows of a block from that.
//! * **Structure for assistive technology.** The Kit's Markdown view reports
//!   no roles of its own (no heading levels, lists or tables), so the widget
//!   wraps the text in one named article. This is a gap of the Kit.
//! * **Language.** GPUI offers no way to give an element a language, so the
//!   language of a book cannot be handed to the text.

mod alt;
mod blocks;
mod enlarge;
mod figures;
mod layout;
mod notes;
mod pages;
mod selection;
#[cfg(test)]
mod tests;
mod turn;
mod wheel;

use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui_kit::assets::IconName;
use gpui_kit::base::animation::{cubic_bezier, ease_out_cubic};
use gpui_kit::base::motion::{Sequence, Transition};
use gpui_kit::base::text::{
    CaretAffinity, MarkdownExtensions, RangeHighlight, TextView, TextViewState, TextViewStyle,
};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, BoxShadow, ClickEvent, Context, DispatchPhase, ElementId,
    Entity, EventEmitter, FontWeight, HitboxBehavior, Hsla, ImageCacheError, ImageSource,
    InteractiveElement as _, IntoElement, ListOffset, ListState, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement as _, Pixels, Point, Render, RenderImage, Role, ScrollDelta,
    ScrollEvent, SharedString, SharedUri, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, TestSupportExt as _, TouchPhase, WeakEntity, Window, canvas, div, point,
    px, relative, rems,
};

use self::blocks::Items;
use self::enlarge::{BlockPictures, SourceOf};
use self::figures::{BlockFigures, LineFigures, Stage, Table};
use self::notes::Footnotes;
use self::pages::{Block, BlockKind, Measures, Page, Rows};
use self::turn::{Layers, Leaf, Progress, Way};
use self::wheel::{Travel, Wheel};
use crate::entities::catalogue::{PageTurn, Settings};
use crate::entities::figure::{FigureSources, Figures, Palette};
use crate::entities::picture::Bitmap;
use crate::features::appearance::Appearance;
use crate::shared::compute;
use crate::shared::ui::page_colors;

pub(crate) use enlarge::{EnlargeHandler, Enlarged};
pub(crate) use figures::fitted;
pub(crate) use layout::picture_size;

/// How dark the shadow a lifted leaf casts is at its strongest, on a light
/// page and on a dark one.
const SHADOW: (f32, f32) = (0.22, 0.6);
/// How many frames the ghost is drawn unseen, at most, to lay its text out.
const WARM_FRAMES: u32 = 8;
/// The room beside the text the Kit draws its scroll bar in, which a paged
/// text does not show: the bar is laid out there and cut off.
const SCROLLBAR_ROOM: f32 = 24.0;
/// The least width of a margin that shows where a click turns the page.
const MARGIN_HINT: f32 = 56.0;
/// How many places across a block its rows are looked for at: enough to find
/// the rows of every cell of a table.
const ROW_PROBES: u16 = 16;
/// How many frames a page waits for its rows to be seen before it is shown
/// as it is.
const SETTLE_FRAMES: u32 = 4;

/// How far a picture has come, as the owner of a text tells the view.
#[derive(Clone)]
pub(crate) enum PictureState {
    /// Not ready; its size in pixels is known from the tables of the book.
    Pending((u32, u32)),
    /// Ready to draw.
    Ready(Arc<RenderImage>),
    /// It cannot be shown; its alternative text is shown instead.
    Failed,
}

/// Finds a picture by its Markdown destination, available column width and,
/// in paged mode, available height in logical pixels. `None` for a destination
/// that is no picture of the book.
///
/// Called when the picture is drawn, so asking for it again is cheap and the
/// first ask is the request.
pub(crate) type PictureResolver = Arc<
    dyn Fn(&str, f32, Option<f32>, &mut Window, &mut App) -> Option<PictureState> + Send + Sync,
>;

/// What happens when a link of the text is followed, with its destination as
/// written.
pub(crate) type LinkHandler = Arc<dyn Fn(&str, &mut Window, &mut App) + Send + Sync>;

/// What follows a footnote: given where its target starts in the source.
type FollowNote = Arc<dyn Fn(u32, &mut Window, &mut App) + Send + Sync>;

/// Which way to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Towards the end of the chapter.
    Forward,
    /// Towards its start.
    Back,
}

/// What the view tells the page around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChapterViewEvent {
    /// The place in the text changed, or the number of its pages.
    Moved,
    /// The reader asked for the next or the previous page with the wheel, a
    /// swipe or a click beside the text. The owner turns it, since past the
    /// last page it is the owner who knows what follows.
    Turn(Direction),
}

/// The change of page that is being drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Turn {
    way: Way,
    /// The page that leaves, drawn by the ghost; `None` when the text
    /// appears with no page before it.
    leaving: Option<Shown>,
    /// Tells this turn from the one before it, for the motion of the Kit.
    id: u64,
}

/// A second view of the text of a paged view, which draws the page that
/// leaves while another is turned to (`turn.rs`). At rest it is not drawn,
/// except for a few frames, unseen, to lay out a text it was given.
struct Ghost {
    state: Entity<TextViewState>,
    /// The text of the view it holds, by [`ChapterView::fed`].
    fed: Option<u64>,
    /// Whether its blocks are laid out as tall as `heights`.
    ready: bool,
    /// The heights of the blocks of the view when the ghost was found ready.
    heights: Vec<f32>,
    /// The page it draws: the one the view showed last, at rest.
    page: Option<Shown>,
    /// Frames it was drawn unseen for the text it holds.
    warming: u32,
}

/// A page as it was shown.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    page: Page,
    /// Whether it was the last page of its text.
    last: bool,
}

/// What the ghost draws in a frame.
#[derive(Debug, Clone, Copy)]
enum GhostDraw {
    None,
    /// Its text, unseen, so that the Kit lays it out.
    Unseen,
    /// A page that leaves.
    Page(Shown),
}

/// What a frame of a paged text draws.
#[derive(Debug, Clone, Copy)]
struct Frame {
    /// The page that is shown.
    page: Option<Page>,
    last_page: bool,
    /// Whether the page waits for the rows of its blocks.
    waiting: bool,
    /// Whether the text is laid out and the page can be seen.
    visible: bool,
    layers: Layers,
    ghost: GhostDraw,
}

impl Frame {
    /// A frame of a text that is not divided into pages yet.
    fn unmade() -> Self {
        Self {
            page: None,
            last_page: true,
            waiting: false,
            visible: false,
            layers: turn::layers(None, 1.0, false, 0.0),
            ghost: GhostDraw::None,
        }
    }
}

/// The pages of a text that is shown a page at a time.
#[derive(Default)]
struct Paging {
    /// Available sheet height, independent of the visible page's extent.
    height: Rc<Cell<Pixels>>,
    /// The heights of the list items the pages were made from.
    heights: Vec<f32>,
    /// What the pages were divided by; `None` until they are made.
    measures: Option<Measures>,
    pages: Vec<Page>,
    /// The page that is shown.
    page: usize,
    /// Where the page is found again when the pages change: a list item and
    /// how far into it, from 0 to 1.
    anchor: (usize, f32),
    /// Whether the text has been shown since it was set.
    arrived: bool,
    turn: Option<Turn>,
    turns: u64,
    wheel: Wheel,
    /// The rows seen of the blocks divided between rows, by item, for the
    /// heights and the lines the pages were made from.
    rows: HashMap<usize, Rows>,
    /// Whether the lines of the text changed since the pages were made: the
    /// column, the typeface, its size, the line or the paragraph gap.
    reflowed: bool,
    /// Frames the page that is shown has waited to be settled.
    unsettled: u32,
}

/// Where the text is to be put once it is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Landing {
    Offset(u32),
    Start,
    End,
}

/// How many frames a landing waits for the text before it gives up.
const LANDING_FRAMES: u32 = 180;

/// A failed picture is found while drawing, so it is collected where the
/// closure of the Kit can reach it.
type Failures = Arc<Mutex<HashSet<String>>>;
type Placeholders = Arc<Mutex<HashMap<(u32, u32), Arc<RenderImage>>>>;

/// The text of one chapter.
pub(crate) struct ChapterView {
    state: Entity<TextViewState>,
    /// The Markdown the owner gave.
    text: SharedString,
    /// What the Kit shows: `text`, with failed pictures written as their
    /// alternative text. It has the length of `text`.
    shown: SharedString,
    /// How the blocks of `text` are laid out in the items of the Kit.
    items: Items,
    /// The kind of each item, for dividing pages, found from `shown` and
    /// `items` when first asked for.
    kinds: Option<Rc<[BlockKind]>>,
    /// Whether `items` and `notes` are those of `text`.
    blocks_ready: bool,
    /// The footnotes of `text`, as the Kit numbers them.
    notes: Arc<Footnotes>,
    /// Where the footnote reference that a press of the pointer fell on
    /// leads, until the pointer is let go.
    pressed_note: Option<u32>,
    /// The links of `text`, found when first asked for (`selection`).
    links: OnceCell<Vec<(Range<u32>, String)>>,
    label: SharedString,
    pictures: Option<PictureResolver>,
    picture_height: Option<f32>,
    /// The diagrams and formulas the text shows, as the owner gave them.
    figure_sources: Arc<FigureSources>,
    /// What was drawn of them, where the plugins of the Kit reach it.
    figures: Table,
    /// The colours the figures in the table were drawn in; `None` while
    /// those of `figure_sources` are not drawn.
    drawn_in: Option<Palette>,
    /// The colours the figures are being drawn in.
    drawing_in: Option<Palette>,
    /// The text is kept from the Kit until its figures are drawn.
    held: bool,
    figure_task: Option<Task<()>>,
    on_link: Option<LinkHandler>,
    on_enlarge: Option<EnlargeHandler>,
    on_note: Option<FollowNote>,
    placeholders: Placeholders,
    failures: Failures,
    landing: Option<Landing>,
    /// Frames spent waiting for the landing, and whether the text was seen
    /// laid out.
    waited: u32,
    laid_out: bool,
    /// Tells a result of the background from one for a text that is gone.
    generation: u64,
    /// `Some` when the text is shown a page at a time.
    paging: Option<Paging>,
    /// Draws the page that leaves while a paged text is turned.
    ghost: Option<Ghost>,
    /// Counts the texts handed to the Kit.
    fed: u64,
    /// The text last handed to the Kit.
    fed_text: SharedString,
    /// How wide the text and its margins were laid out.
    stage: Rc<Cell<f32>>,
    /// Only a geometry change invalidates measured text.
    geometry: Option<Geometry>,
    search: Option<Range<usize>>,
    applied_search: Option<Hsla>,
    observed_scroll: Rc<Cell<Option<ListOffset>>>,
    blocks_task: Option<Task<()>>,
    alt_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

#[derive(PartialEq)]
struct Geometry {
    column: f32,
    size: f32,
    line: f32,
    gap: f32,
    weight: FontWeight,
    font: SharedString,
}

impl Paging {
    /// The page that shows the anchor, in the pages as they are now.
    fn page_of_anchor(&self, measures: Measures) -> usize {
        let (item, part) = self.anchor;
        let height = self.heights.get(item).copied().unwrap_or(0.0).max(0.0);
        let top: f32 = self.heights.iter().take(item).map(|h| h.max(0.0)).sum();
        // A little way into the line the anchor is on: a place that was kept
        // as a byte offset comes back a fraction of a line early.
        let into = (measures.line / 2.0)
            .min(height * (1.0 - part) / 2.0)
            .max(0.0);
        pages::page_at(&self.pages, top + height * part + into)
    }

    /// Where the page that is shown starts in the column of `blocks`, the
    /// blocks as they are now laid out, which the pages are divided around:
    /// as far into its block as it started, or as far in proportion when the
    /// block changed its height, and on a line or a row of it
    /// ([`pages::start_at`]). `None` while there are no pages.
    fn pivot(&self, blocks: &[Block], measures: Measures) -> Option<f32> {
        let shown = self.pages.get(self.page)?;
        let block = *blocks.get(shown.item)?;
        let top_of =
            |item: usize| -> f32 { blocks.iter().take(item).map(|b| b.height.max(0.0)).sum() };
        let before = self.heights.get(shown.item).copied().unwrap_or(0.0);
        let offset = if (before - block.height).abs() <= pages::EPSILON || before <= 0.0 {
            shown.offset
        } else {
            shown.offset / before * block.height
        };
        let top = top_of(shown.item);
        // Where the page before starts, from the top of this block.
        let above = self
            .page
            .checked_sub(1)
            .and_then(|page| self.pages.get(page))
            .map_or(f32::NEG_INFINITY, |page| {
                top_of(page.item) + page.offset - top
            });
        let rows = self.rows.get(&shown.item);
        Some(top + pages::start_at(block, offset, measures, rows, above))
    }

    /// Remembers where the page that is shown starts.
    fn keep_anchor(&mut self) {
        let Some(page) = self.pages.get(self.page) else {
            self.anchor = (0, 0.0);
            return;
        };
        let height = self.heights.get(page.item).copied().unwrap_or(0.0);
        let part = if height > 0.0 {
            (page.offset / height).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.anchor = (page.item, part);
    }
}

/// Scrolls `list` to the top of `page`, unless it is there.
fn show_page(list: &ListState, page: Page) {
    let top = ListOffset {
        item_ix: page.item,
        offset_in_item: px(page.offset),
    };
    let at = list.logical_scroll_top();
    if at.item_ix != top.item_ix || at.offset_in_item != top.offset_in_item {
        list.scroll_to(top);
    }
}

/// The height of every item of `list`, or `None` while one of them has not
/// been measured. The list answers for the items from its top on, so it is
/// asked from the first item and put back where it was.
fn measured_heights(list: &ListState) -> Option<Vec<f32>> {
    let at = list.logical_scroll_top();
    let start = ListOffset {
        item_ix: 0,
        offset_in_item: px(0.0),
    };
    let moved = at.item_ix != 0 || at.offset_in_item != px(0.0);
    if moved {
        list.scroll_to(start);
    }
    let heights = (0..list.item_count())
        .map(|item| {
            list.bounds_for_item(item)
                .map(|bounds| bounds.size.height.as_f32())
        })
        .collect();
    if moved {
        list.scroll_to(at);
    }
    heights
}

/// Looks at the rows the last frame painted of the blocks of `blocks` on the
/// page of `paging` that is shown, when that page is not settled, and keeps
/// them in `paging`. `true` when rows were seen that were not known.
fn see_rows(
    paging: &mut Paging,
    state: &TextViewState,
    blocks: &[Block],
    measures: Measures,
) -> bool {
    let Some(&page) = paging.pages.get(paging.page).filter(|page| !page.settled) else {
        paging.unsettled = 0;
        return false;
    };
    paging.unsettled += 1;
    let list = state.list_state();
    // Only what the last frame painted can be asked about.
    let at = list.logical_scroll_top();
    if at.item_ix != page.item || (at.offset_in_item.as_f32() - page.offset).abs() > 0.5 {
        return false;
    }
    let view = state.bounds();
    let mut seen = false;
    for (item, &block) in blocks.iter().enumerate().skip(page.item) {
        let Some(bounds) = list
            .bounds_for_item(item)
            .filter(|bounds| bounds.top() < view.bottom())
        else {
            break;
        };
        let top = bounds.top().as_f32();
        let from = bounds.top().max(view.top()).as_f32();
        let to = bounds.bottom().min(view.bottom()).as_f32();
        let rows = paging.rows.entry(item).or_default();
        let wanted = pages::divided_between_rows(block, measures)
            && to - from >= 1.0
            && !rows.covers(from - top, to - top);
        if !wanted {
            continue;
        }
        let left = bounds.left().as_f32();
        let width = bounds.size.width.as_f32();
        let xs: Vec<f32> = (0..ROW_PROBES)
            .map(|probe| left + width * (f32::from(probe) + 0.5) / f32::from(ROW_PROBES))
            .collect();
        let breaks: Vec<f32> = pages::scan(&xs, from, to, |x, y| {
            let hit = state.source_offset_for_point(point(px(x), px(y)))?;
            let caret = state.bounds_for_source_offset(hit.offset(), hit.affinity())?;
            Some((caret.top().as_f32(), caret.bottom().as_f32()))
        })
        .into_iter()
        .map(|at| at - top)
        .collect();
        seen |= rows.add(from - top, to - top, &breaks);
    }
    seen
}

impl EventEmitter<ChapterViewEvent> for ChapterView {}

impl ChapterView {
    /// An empty view whose text is scrolled.
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        Self::build(None, cx)
    }

    /// An empty view whose text is shown a page at a time.
    pub(crate) fn paged(_window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        Self::build(Some(Paging::default()), cx)
    }

    fn build(paging: Option<Paging>, cx: &mut Context<'_, Self>) -> Self {
        // Hit testing tells which footnote reference a click falls on.
        let state = cx.new(|cx| TextViewState::markdown("", cx).hit_testable(true));
        let mut subscriptions = vec![cx.observe(&state, |_, _, cx| cx.notify())];
        if let Some(appearance) = Appearance::try_global(cx) {
            subscriptions.push(cx.observe(&appearance, |_, _, cx| cx.notify()));
        }
        let ghost = paging.is_some().then(|| {
            let state = cx.new(|cx| TextViewState::markdown("", cx));
            subscriptions.push(cx.observe(&state, |_, _, cx| cx.notify()));
            Ghost {
                state,
                fed: None,
                ready: false,
                heights: Vec::new(),
                page: None,
                warming: 0,
            }
        });
        Self {
            state,
            text: SharedString::default(),
            shown: SharedString::default(),
            items: Items::default(),
            kinds: None,
            blocks_ready: true,
            notes: Arc::default(),
            pressed_note: None,
            links: OnceCell::new(),
            label: SharedString::default(),
            pictures: None,
            picture_height: None,
            figure_sources: Arc::default(),
            figures: Table::default(),
            drawn_in: None,
            drawing_in: None,
            held: false,
            figure_task: None,
            on_link: None,
            on_enlarge: None,
            on_note: None,
            placeholders: Arc::default(),
            failures: Arc::default(),
            landing: None,
            waited: 0,
            laid_out: false,
            generation: 0,
            paging,
            ghost,
            fed: 0,
            fed_text: SharedString::default(),
            stage: Rc::default(),
            geometry: None,
            search: None,
            applied_search: None,
            observed_scroll: Rc::default(),
            blocks_task: None,
            alt_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// Whether the text is shown a page at a time.
    pub(crate) fn is_paged(&self) -> bool {
        self.paging.is_some()
    }

    /// Shows `markdown`. The blocks are found on the background; until they
    /// are, a place in the text is kept for later.
    pub(crate) fn set_text(&mut self, markdown: &str, cx: &mut Context<'_, Self>) {
        self.install(markdown, None, cx);
    }

    /// Shows `markdown` whose top-level blocks start at `blocks`, as `mbook`
    /// found them (`PreparedChapter::blocks`).
    pub(crate) fn set_chapter(
        &mut self,
        markdown: &str,
        blocks: Vec<u32>,
        cx: &mut Context<'_, Self>,
    ) {
        self.install(markdown, Some(blocks), cx);
    }

    /// Names the text for assistive technology: the title of the chapter.
    pub(crate) fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<'_, Self>) {
        let label = label.into();
        if self.label != label {
            self.label = label;
            cx.notify();
        }
    }

    /// Highlights a search match in the current chapter's source.
    pub(crate) fn set_search(&mut self, range: Option<Range<usize>>, cx: &mut Context<'_, Self>) {
        self.search = range;
        self.applied_search = None;
        self.state.update(cx, TextViewState::clear_range_highlights);
        cx.notify();
    }

    fn sync_search(&mut self, color: Hsla, cx: &mut Context<'_, Self>) {
        let Some(source) = self.search.clone() else {
            return;
        };
        if self.applied_search == Some(color) || self.landing.is_some() || !self.parsed(cx) {
            return;
        }
        let first = self.applied_search.is_none();
        let scroll = self.paging.is_none() && first;
        self.applied_search = Some(color);
        self.state.update(cx, |state, cx| {
            let document = state.rendered_text();
            if let Some(range) = document.range_for_source(source) {
                if scroll {
                    state.reveal_range(range.clone(), cx).ok();
                }
                state
                    .set_range_highlights([RangeHighlight::new(range, color)], cx)
                    .ok();
            }
        });
    }

    /// Tells what to do when a footnote reference or a link back to one is
    /// followed: it is given where the footnote or the reference starts in
    /// the source. Without it the Kit follows them in a scrolling text.
    pub(crate) fn on_note(
        &mut self,
        follow: impl Fn(u32, &mut Window, &mut App) + Send + Sync + 'static,
    ) {
        self.on_note = Some(Arc::new(follow));
    }

    /// Tells where the pictures of the text come from.
    pub(crate) fn set_pictures(&mut self, resolver: PictureResolver, cx: &mut Context<'_, Self>) {
        self.pictures = Some(resolver);
        cx.notify();
    }

    /// Tells which diagrams and formulas the text shows and what their
    /// sources are. They are drawn on the background, in the colours of the
    /// page. Call it before the text is set: a text that is set while its
    /// figures are not drawn is shown when they are.
    pub(crate) fn set_figures(&mut self, sources: FigureSources, cx: &mut Context<'_, Self>) {
        if *self.figure_sources == sources {
            return;
        }
        self.figure_sources = Arc::new(sources);
        self.drawn_in = None;
        self.drawing_in = None;
        drop(self.figure_task.take());
        if self.figure_sources.is_empty() {
            // Nothing to draw: the text is parsed again without figures.
            self.figures_drawn(None, Figures::default(), cx);
        }
        cx.notify();
    }

    /// Tells what to do when a link is followed.
    pub(crate) fn on_link(
        &mut self,
        handler: impl Fn(&str, &mut Window, &mut App) + Send + Sync + 'static,
    ) {
        self.on_link = Some(Arc::new(handler));
    }

    /// Tells what to do when a picture or a figure that stands alone in a
    /// paragraph is clicked or tapped. Without it they answer no click.
    pub(crate) fn on_enlarge(
        &mut self,
        handler: impl Fn(Enlarged, &mut Window, &mut App) + Send + Sync + 'static,
    ) {
        self.on_enlarge = Some(Arc::new(handler));
    }

    /// Draws the text again: a picture arrived.
    pub(crate) fn pictures_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.state.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// Shows the place of the byte `offset` of the source: scrolled, the
    /// block that contains it is at the top; paged, the page that shows it is
    /// the page. Done as soon as the text is laid out.
    pub(crate) fn reveal(&mut self, offset: u32, cx: &mut Context<'_, Self>) {
        self.land(Landing::Offset(offset), cx);
    }

    /// Goes to the start of the text.
    pub(crate) fn reveal_start(&mut self, cx: &mut Context<'_, Self>) {
        self.land(Landing::Start, cx);
    }

    /// Goes to the end of the text: scrolled, its last line is at the bottom;
    /// paged, the last page is the page.
    pub(crate) fn reveal_end(&mut self, cx: &mut Context<'_, Self>) {
        self.land(Landing::End, cx);
    }

    /// The byte offset of the reading place, estimated within the top block.
    /// A paged view can also retain a target within the visible page. While
    /// the text is being laid out, returns its pending destination.
    pub(crate) fn top_offset(&self, cx: &App) -> u32 {
        match self.landing {
            Some(Landing::Offset(offset)) => return offset,
            Some(Landing::Start) => return 0,
            Some(Landing::End) => return u32::try_from(self.text.len()).unwrap_or(u32::MAX),
            None => {}
        }
        let list = self.state.read(cx).list_state();
        if let Some(paging) = &self.paging {
            let (item, part) = paging.anchor;
            return self
                .items
                .offset_of_place(self.text.len(), list.item_count(), item, part);
        }
        let top = list.logical_scroll_top();
        let items = list.item_count();
        if items > 0 && top.item_ix >= items {
            // Only the room after the text is at the top.
            return u32::try_from(self.text.len()).unwrap_or(u32::MAX);
        }
        let part = list.bounds_for_item(top.item_ix).map_or(0.0, |bounds| {
            let height = bounds.size.height.as_f32();
            if height > 0.0 {
                top.offset_in_item.as_f32() / height
            } else {
                0.0
            }
        });
        self.items
            .offset_of_place(self.text.len(), items, top.item_ix, part)
    }

    /// Moves on: paged, to the next or the previous page, which does nothing
    /// on the last or the first; scrolled, by a screen less a line of the
    /// text, so that the eye keeps its place.
    pub(crate) fn turn_page(&mut self, direction: Direction, cx: &mut Context<'_, Self>) {
        if self.paging.is_some() {
            self.turn_to_neighbour(direction, cx);
            return;
        }
        let list = self.state.read(cx).list_state().clone();
        let line = Appearance::try_global(cx).map_or(px(0.0), |appearance| {
            let settings = appearance.read(cx).settings();
            px(settings.text_size * settings.line_height)
        });
        let screen: Pixels = (list.viewport_bounds().size.height - line).max(px(1.0));
        list.scroll_by(match direction {
            Direction::Forward => screen,
            Direction::Back => -screen,
        });
        self.landing = None;
        cx.emit(ChapterViewEvent::Moved);
        cx.notify();
    }

    /// The page that is shown, counted from one, and how many the text has.
    /// `None` for a text that is scrolled, or not divided into pages yet.
    pub(crate) fn page_number(&self) -> Option<(usize, usize)> {
        let paging = self.paging.as_ref()?;
        (paging.measures.is_some() && self.landing.is_none())
            .then(|| (paging.page + 1, paging.pages.len().max(1)))
    }

    /// Whether the end of the text is in the window: paged, whether the last
    /// page is the page. A text that is not laid out yet is not at its end.
    pub(crate) fn at_end(&self, cx: &App) -> bool {
        if self.landing.is_some() || !self.parsed(cx) {
            return false;
        }
        if let Some(paging) = &self.paging {
            return paging.measures.is_some() && paging.page + 1 >= paging.pages.len();
        }
        let list = self.state.read(cx).list_state();
        if list.viewport_bounds().size.height <= px(0.0) {
            return false;
        }
        list.is_scrolled_to_end()
            .unwrap_or_else(|| list.max_offset_for_scrollbar().y <= px(1.0))
    }

    /// Whether the Kit has parsed the text that was set last.
    fn parsed(&self, cx: &App) -> bool {
        self.state.read(cx).rendered_text().source() == self.shown.as_ref()
    }

    /// Whether the start of the text is at the top of the window.
    pub(crate) fn at_start(&self, cx: &App) -> bool {
        if matches!(self.landing, Some(Landing::Start)) {
            return true;
        }
        if self.landing.is_some() {
            return false;
        }
        if let Some(paging) = &self.paging {
            return paging.page == 0;
        }
        let top = self.state.read(cx).list_state().logical_scroll_top();
        top.item_ix == 0 && top.offset_in_item <= px(0.5)
    }

    /// The Markdown the owner gave last, for tests.
    #[cfg(test)]
    pub(crate) fn source(&self) -> &SharedString {
        &self.text
    }

    /// The text the Kit shows, as it renders it, for tests.
    #[cfg(test)]
    pub(crate) fn shown_text(&self, cx: &App) -> String {
        self.state.read(cx).rendered_text().as_str().to_owned()
    }

    /// The middle of the number the Kit drew for the footnote reference
    /// written at the byte `offset`, in window pixels, for tests. `None`
    /// while it is not painted.
    #[cfg(test)]
    pub(crate) fn note_reference_point(&self, offset: u32, cx: &App) -> Option<Point<Pixels>> {
        let (span, _) = self
            .notes
            .references
            .iter()
            .find(|(span, _)| span.start == offset)?;
        let state = self.state.read(cx);
        let start =
            state.bounds_for_source_offset(span.start as usize, CaretAffinity::Downstream)?;
        let end = state.bounds_for_source_offset(span.end as usize, CaretAffinity::Upstream)?;
        Some(point(
            (start.left() + end.right()) / 2.0,
            (start.top() + start.bottom()) / 2.0,
        ))
    }

    /// The sizes of the placeholders made so far, for tests.
    #[cfg(test)]
    fn placeholder_sizes(&self) -> Vec<(u32, u32)> {
        self.placeholders.lock().map_or_else(
            |_| Vec::new(),
            |placeholders| placeholders.keys().copied().collect(),
        )
    }

    /// The number of list items of the Kit's view that show the text, for
    /// tests.
    #[cfg(test)]
    fn item_count(&self, cx: &App) -> usize {
        self.state.read(cx).list_state().item_count()
    }

    fn install(&mut self, markdown: &str, blocks: Option<Vec<u32>>, cx: &mut Context<'_, Self>) {
        self.generation += 1;
        self.text = markdown.to_owned().into();
        self.observed_scroll.set(None);
        self.shown = self.text.clone();
        self.kinds = None;
        // A paged text is hidden until it is divided, so it always has a
        // place to be put at.
        self.landing = self.paging.is_some().then_some(Landing::Start);
        if let Some(paging) = &mut self.paging {
            let turns = paging.turns;
            *paging = Paging {
                turns,
                ..Paging::default()
            };
        }
        self.laid_out = false;
        self.waited = 0;
        drop(self.alt_task.take());
        if let Ok(mut failures) = self.failures.lock() {
            failures.clear();
        }
        if let Ok(mut placeholders) = self.placeholders.lock() {
            placeholders.clear();
        }
        self.pressed_note = None;
        self.links = OnceCell::new();
        let text = self.text.clone();
        match blocks {
            // No footnotes to look for: the blocks are all there is to know.
            Some(given) if !text.contains("[^") => {
                self.notes = Arc::default();
                self.items = Items::new(given, &self.notes);
                self.kinds = None;
                self.blocks_ready = true;
                drop(self.blocks_task.take());
            }
            given => {
                self.notes = Arc::default();
                self.items = Items::default();
                self.kinds = None;
                self.blocks_ready = false;
                let generation = self.generation;
                self.blocks_task = Some(cx.spawn(async move |this, cx| {
                    let (items, notes) = cx
                        .background_spawn(compute::spawn(move || {
                            let notes = Footnotes::of(&text);
                            let blocks = given.unwrap_or_else(|| blocks::block_offsets(&text));
                            (Items::new(blocks, &notes), notes)
                        }))
                        .await;
                    this.update(cx, |this, cx| {
                        if this.generation == generation {
                            this.found_blocks(items, notes, cx);
                        }
                    })
                    .ok();
                }));
            }
        }
        self.held = !self.figure_sources.is_empty() && self.drawn_in.is_none();
        self.feed(cx);
        cx.notify();
    }

    /// Takes the blocks and the footnotes of the text, found in the
    /// background.
    fn found_blocks(&mut self, items: Items, notes: Footnotes, cx: &mut Context<'_, Self>) {
        self.items = items;
        self.kinds = None;
        self.notes = Arc::new(notes);
        self.blocks_ready = true;
        cx.notify();
    }

    /// Hands the Kit the text to show: nothing while the figures of the text
    /// are not drawn.
    fn feed(&mut self, cx: &mut Context<'_, Self>) {
        let shown = if self.held {
            SharedString::default()
        } else {
            self.shown.clone()
        };
        self.state
            .update(cx, |state, cx| state.set_text(&shown, cx));
        self.fed += 1;
        self.fed_text = shown;
    }

    /// Draws the figures of the text in the colours of the page, unless they
    /// are drawn in them or are being drawn.
    fn draw_figures(&mut self, palette: Palette, cx: &mut Context<'_, Self>) {
        if self.figure_sources.is_empty()
            || self.drawn_in == Some(palette)
            || self.drawing_in == Some(palette)
        {
            return;
        }
        self.drawing_in = Some(palette);
        let sources = Arc::clone(&self.figure_sources);
        self.figure_task = Some(cx.spawn(async move |this, cx| {
            let wanted = Arc::clone(&sources);
            let figures = cx
                .background_spawn(compute::spawn(move || Figures::draw(&wanted, palette)))
                .await;
            this.update(cx, |this, cx| {
                // The owner may have named other figures meanwhile.
                if Arc::ptr_eq(&this.figure_sources, &sources) {
                    this.figures_drawn(Some(palette), figures, cx);
                }
            })
            .ok();
        }));
    }

    /// Takes the figures that were drawn. The Kit parses the text again, since
    /// which of its pictures are figures is decided while it is parsed, and
    /// the text keeps its place.
    fn figures_drawn(
        &mut self,
        palette: Option<Palette>,
        figures: Figures,
        cx: &mut Context<'_, Self>,
    ) {
        self.drawing_in = None;
        self.drawn_in = palette;
        self.figures.set(Arc::new(figures));
        let at = self.top_offset(cx);
        let waited = std::mem::take(&mut self.held);
        let shown = self.shown.clone();
        self.state.update(cx, |state, cx| {
            // The same text is no new text to the Kit: it is taken away first.
            state.set_text("", cx);
            state.set_text(&shown, cx);
        });
        self.fed += 1;
        self.fed_text = shown;
        if waited {
            // The text was never shown: the place it waits for stands.
            if self.landing.is_none() {
                self.land(Landing::Start, cx);
            }
        } else if self.landing.is_none() {
            self.land(Landing::Offset(at), cx);
        }
        cx.notify();
    }

    fn land(&mut self, landing: Landing, cx: &mut Context<'_, Self>) {
        self.landing = Some(landing);
        self.laid_out = false;
        self.waited = 0;
        cx.notify();
    }

    /// A picture of the text cannot be shown: write its alternative text.
    fn failures_changed(&mut self, cx: &mut Context<'_, Self>) {
        let failed: HashSet<String> = self
            .failures
            .lock()
            .map_or_else(|_| HashSet::new(), |failures| failures.clone());
        let text = self.text.clone();
        let generation = self.generation;
        self.alt_task = Some(cx.spawn(async move |this, cx| {
            let replaced = cx
                .background_spawn(compute::spawn(move || alt::with_alt_text(&text, &failed)))
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let Some(replaced) = replaced else {
                    return;
                };
                let at = this.top_offset(cx);
                this.shown = replaced.into();
                this.kinds = None;
                this.feed(cx);
                this.land(Landing::Offset(at), cx);
            })
            .ok();
        }));
    }

    /// Puts the text where it is to be, once it is laid out. Runs before the
    /// Kit lays the text out in each frame.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(landing) = self.landing else {
            return;
        };
        if self.held {
            // The figures of the text are being drawn; their arrival draws
            // the next frame.
            return;
        }
        self.waited += 1;
        if self.waited > LANDING_FRAMES {
            self.landing = None;
            return;
        }
        let ready = self.blocks_ready
            && self.parsed(cx)
            && (self.shown.is_empty() || self.state.read(cx).list_state().item_count() > 0);
        if !ready {
            window.request_animation_frame();
            return;
        }
        if !self.laid_out {
            // The Kit resets its list while it lays out the first frame of
            // new text, which is after this; the place is set in the next.
            self.laid_out = true;
            window.request_animation_frame();
            return;
        }
        let list = self.state.read(cx).list_state().clone();
        if self.paging.is_some() {
            if !self.land_on_page(landing, &list) {
                window.request_animation_frame();
                return;
            }
            self.landing = None;
            cx.emit(ChapterViewEvent::Moved);
            cx.notify();
            return;
        }
        match landing {
            Landing::Start => list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.0),
            }),
            Landing::End => list.scroll_to_end(),
            Landing::Offset(offset) => {
                let (item_ix, part) =
                    self.items
                        .place_of_offset(self.text.len(), list.item_count(), offset);
                list.scroll_to(ListOffset {
                    item_ix,
                    offset_in_item: px(0.0),
                });
                if let Some(bounds) = list.bounds_for_item(item_ix) {
                    list.scroll_to(ListOffset {
                        item_ix,
                        offset_in_item: bounds.size.height * part,
                    });
                } else if part > 0.0 && self.waited < LANDING_FRAMES {
                    window.request_animation_frame();
                    return;
                }
            }
        }
        self.landing = None;
        cx.emit(ChapterViewEvent::Moved);
        cx.notify();
    }

    /// Puts a paged text at `landing`. `false` while the text is not divided
    /// into pages yet.
    fn land_on_page(&mut self, landing: Landing, list: &ListState) -> bool {
        let (len, items) = (self.text.len(), list.item_count());
        let Some(paging) = &mut self.paging else {
            return false;
        };
        let Some(measures) = paging.measures else {
            return false;
        };
        if paging.heights.len() != items {
            return false;
        }
        paging.page = match landing {
            Landing::Start => 0,
            Landing::End => paging.pages.len().saturating_sub(1),
            Landing::Offset(offset) => {
                paging.anchor = self.items.place_of_offset(len, items, offset);
                paging.page_of_anchor(measures)
            }
        };
        paging.unsettled = 0;
        if !matches!(landing, Landing::Offset(_)) {
            paging.keep_anchor();
        }
        if !paging.arrived {
            // The text is shown for the first time. The page of the text
            // before it gives way: turned over at the start or the end of a
            // neighbouring chapter, faded into any other place.
            paging.arrived = true;
            paging.turns += 1;
            let leaving = self
                .ghost
                .as_ref()
                .filter(|ghost| ghost.ready)
                .and_then(|ghost| ghost.page);
            let way = match landing {
                _ if leaving.is_none() => Way::Appear,
                Landing::Start => Way::Turn(Direction::Forward),
                Landing::End => Way::Turn(Direction::Back),
                Landing::Offset(_) => Way::Jump,
            };
            paging.turn = Some(Turn {
                way,
                leaving,
                id: paging.turns,
            });
        }
        true
    }

    /// Turns to the page after or before the one that is shown.
    fn turn_to_neighbour(&mut self, direction: Direction, cx: &mut Context<'_, Self>) {
        if self.landing.is_some() {
            return;
        }
        let Some(paging) = &mut self.paging else {
            return;
        };
        let target = match direction {
            Direction::Forward => paging.page + 1,
            Direction::Back => match paging.page.checked_sub(1) {
                Some(page) => page,
                None => return,
            },
        };
        if paging.measures.is_none() || target >= paging.pages.len() {
            return;
        }
        paging.turns += 1;
        // The ghost draws the page that is shown while it leaves, when it
        // holds this text laid out; otherwise the page changes at once.
        let shown = paging.pages.get(paging.page).copied();
        let last = paging.page + 1 >= paging.pages.len();
        let ready = self
            .ghost
            .as_ref()
            .is_some_and(|ghost| ghost.fed == Some(self.fed) && ghost.ready);
        paging.turn = shown.filter(|_| ready).map(|page| Turn {
            way: Way::Turn(direction),
            leaving: Some(Shown { page, last }),
            id: paging.turns,
        });
        paging.page = target;
        paging.unsettled = 0;
        paging.keep_anchor();
        cx.emit(ChapterViewEvent::Moved);
        cx.notify();
    }

    /// Divides a paged text into pages again when the heights of its blocks,
    /// the height of the window or the lines of the text are not what the
    /// pages were made from, or when rows of a block were seen that the pages
    /// did not know. Runs before a frame is drawn, on what the frame before
    /// laid out and painted.
    fn repaginate(&mut self, line: f32, gap: f32, cx: &mut Context<'_, Self>) {
        let Some(mut paging) = self.paging.take() else {
            return;
        };
        let moved = self.divide(&mut paging, line, gap, cx);
        self.paging = Some(paging);
        if moved {
            cx.emit(ChapterViewEvent::Moved);
        }
    }

    /// Does the work of [`Self::repaginate`] on `paging`, taken out of the
    /// view. `true` when the page shown or the number of pages changed.
    fn divide(
        &mut self,
        paging: &mut Paging,
        line: f32,
        gap: f32,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        // The list still holds the text before this one until the Kit has
        // laid the new one out.
        let stale = paging.measures.is_none() && !self.laid_out;
        if stale || !self.parsed(cx) {
            return false;
        }
        let list = self.state.read(cx).list_state().clone();
        let page = paging.height.get().as_f32();
        let Some(heights) = measured_heights(&list) else {
            return false;
        };
        if page < 1.0 {
            return false;
        }
        let measures = Measures { page, line, gap };
        let kinds = self.kinds(heights.len());
        let blocks: Vec<Block> = heights
            .iter()
            .zip(kinds.iter())
            .map(|(&height, &kind)| Block { height, kind })
            .collect();
        // A height that moved by less than a sub-pixel is the same height.
        let moved: Vec<bool> = heights
            .iter()
            .enumerate()
            .map(|(item, &height)| {
                paging
                    .heights
                    .get(item)
                    .is_none_or(|&before| (before - height).abs() > pages::EPSILON)
            })
            .collect();
        let resized = paging.heights.len() != heights.len() || moved.contains(&true);
        let remade = paging.measures != Some(measures) || resized;
        // Where the rows of a block lie depends on its lines alone: a window
        // that is only taller or shorter keeps them, and so do the blocks
        // whose height stays.
        let reflowed = paging.reflowed
            || paging.measures.is_none_or(|before| {
                before
                    != Measures {
                        page: before.page,
                        ..measures
                    }
            });
        if reflowed || paging.heights.len() != heights.len() {
            paging.rows.clear();
        } else {
            paging
                .rows
                .retain(|item, _| !moved.get(*item).copied().unwrap_or(true));
        }
        let seen = !remade
            && self.landing.is_none()
            && see_rows(paging, self.state.read(cx), &blocks, measures);
        if !remade && !seen {
            return false;
        }
        let before = (paging.page, paging.pages.len());
        // The page shown keeps its start, unless the lines of the text
        // changed or the text is still being put at its place.
        let pivot = (!reflowed && self.landing.is_none())
            .then(|| paging.pivot(&blocks, measures))
            .flatten();
        let rows = &paging.rows;
        paging.pages = pages::paginate_at(
            &blocks,
            measures,
            &|item| rows.get(&item),
            pivot.unwrap_or(0.0),
        );
        paging.heights = heights;
        paging.measures = Some(measures);
        paging.reflowed = false;
        match pivot {
            Some(at) => {
                paging.page = pages::page_at(&paging.pages, at);
                // The place kept stays while it is on the page shown.
                if paging.page_of_anchor(measures) != paging.page {
                    paging.keep_anchor();
                }
            }
            None => paging.page = paging.page_of_anchor(measures),
        }
        before != (paging.page, paging.pages.len())
    }

    /// The kind of each of the `items` blocks of the list, by its source.
    /// When the Kit and the owner do not agree on the blocks, each counts as
    /// a paragraph, and is divided only if its height is whole lines.
    fn kinds(&mut self, items: usize) -> Rc<[BlockKind]> {
        if let Some(kinds) = self.kinds.as_ref().filter(|kinds| kinds.len() == items) {
            return Rc::clone(kinds);
        }
        let kinds: Rc<[BlockKind]> = if self.items.agree(items) {
            let shown = self.shown.as_ref();
            let mut kinds: Vec<BlockKind> = self
                .items
                .spans(shown.len())
                .map(|span| shown.get(span).map_or(BlockKind::Text, pages::kind_of))
                .collect();
            if self.items.has_list() {
                // The list of footnotes.
                kinds.push(BlockKind::Rows);
            }
            kinds.into()
        } else {
            vec![BlockKind::Text; items].into()
        };
        self.kinds = Some(Rc::clone(&kinds));
        kinds
    }

    /// What this frame of a paged text draws: the page that is shown, how
    /// far the change to it has gone, and what the ghost draws.
    fn frame(&mut self, column: f32, window: &mut Window, cx: &mut Context<'_, Self>) -> Frame {
        let slide = Appearance::try_global(cx).is_some_and(|appearance| {
            appearance.read(cx).settings().reading.page_turn == PageTurn::Slide
        });
        let ready = self.landing.is_none();
        let width = self.stage.get().max(column);
        let Some(paging) = self
            .paging
            .as_mut()
            .filter(|paging| paging.measures.is_some())
        else {
            return Frame::unmade();
        };
        if !slide {
            paging.turn = None;
        }
        let page = paging.pages.get(paging.page).copied();
        let last_page = paging.page + 1 >= paging.pages.len();
        // A page whose rows are being looked for waits a frame or two.
        let waiting = paging.unsettled < SETTLE_FRAMES && page.is_some_and(|page| !page.settled);
        if waiting {
            window.request_animation_frame();
        }
        let visible = ready && page.is_some();
        // A change waits for its page, which is laid out under the ghost.
        let held = !visible || waiting;
        let (mut way, mut progress, mut leaving) = (None, 1.0, None);
        if let Some(turn) = paging.turn {
            if held {
                (way, progress, leaving) = (Some(turn.way), 0.0, turn.leaving);
            } else {
                let transition = Transition::new(turn.way.duration());
                let transition = match turn.way {
                    // Quick to lift, slow to land, as a leaf of paper.
                    Way::Turn(_) => transition.ease(cubic_bezier(0.2, 0.75, 0.25, 1.0)),
                    Way::Jump | Way::Appear => transition.ease(ease_out_cubic),
                };
                let id = ElementId::NamedInteger("page-turn".into(), turn.id);
                let sample = Sequence::new(id, Progress(0.0))
                    .with_step(Progress(1.0), transition)
                    .sample(window, cx);
                if sample.is_finished() {
                    paging.turn = None;
                } else {
                    (way, progress, leaving) = (Some(turn.way), sample.value().0, turn.leaving);
                }
            }
        }
        let layers = turn::layers(way, progress, held, width);
        let ghost = match (&mut self.ghost, way, leaving) {
            (Some(_), _, Some(shown)) => GhostDraw::Page(shown),
            (Some(ghost), None, None) if slide && !held => {
                // At rest the ghost takes the text and the page that are
                // shown, and lays the text out unseen when it is new to it.
                let text = self.fed_text.clone();
                if ghost.fed != Some(self.fed) {
                    ghost
                        .state
                        .update(cx, |state, cx| state.set_text(&text, cx));
                    (ghost.fed, ghost.ready, ghost.warming) = (Some(self.fed), false, 0);
                }
                ghost.page = page.map(|page| Shown {
                    page,
                    last: last_page,
                });
                if ghost.ready && ghost.heights != paging.heights {
                    (ghost.ready, ghost.warming) = (false, 0);
                }
                if !ghost.ready
                    && measured_heights(ghost.state.read(cx).list_state())
                        .is_some_and(|heights| heights == paging.heights)
                {
                    ghost.ready = true;
                    ghost.heights.clone_from(&paging.heights);
                }
                // The Kit parses the text on the background, and lets the
                // view know when it is done.
                let parsed = ghost.state.read(cx).rendered_text().source() == text.as_ref();
                if ghost.ready || !parsed || ghost.warming >= WARM_FRAMES {
                    GhostDraw::None
                } else {
                    ghost.warming += 1;
                    window.request_animation_frame();
                    GhostDraw::Unseen
                }
            }
            _ => GhostDraw::None,
        };
        Frame {
            page,
            last_page,
            waiting,
            visible,
            layers,
            ghost,
        }
    }

    /// The wheel moved over a paged text: it does not scroll, it asks for a
    /// page.
    fn on_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<'_, Self>) {
        let Some(paging) = &mut self.paging else {
            return;
        };
        let travel = match event.delta {
            ScrollDelta::Lines(lines) => Travel::Lines(wheel::dominant(lines.x, lines.y)),
            ScrollDelta::Pixels(pixels) => {
                Travel::Pixels(wheel::dominant(pixels.x.as_f32(), pixels.y.as_f32()))
            }
        };
        let begins = event.touch_phase == TouchPhase::Started;
        let now = cx.background_executor().now();
        if let Some(direction) = paging.wheel.feed(travel, begins, now) {
            cx.emit(ChapterViewEvent::Turn(direction));
        }
    }

    /// The source of one image of the text.
    fn image_source(
        &self,
        column: f32,
        cx: &Context<'_, Self>,
    ) -> impl Fn(&SharedUri) -> ImageSource + Send + Sync + 'static + use<> {
        let resolver = self.pictures.clone();
        let height = self.picture_height;
        let placeholders = Arc::clone(&self.placeholders);
        let failures = Arc::clone(&self.failures);
        let this = cx.entity().downgrade();
        move |uri| {
            let destination = uri.to_string();
            let resolver = resolver.clone();
            let placeholders = Arc::clone(&placeholders);
            let failures = Arc::clone(&failures);
            let this = this.clone();
            ImageSource::Custom(Arc::new(move |window, cx| {
                if column < 1.0 || height.is_some_and(|height| height < 1.0) {
                    return None;
                }
                let state = resolver
                    .as_ref()
                    .and_then(|resolver| resolver(&destination, column, height, window, cx));
                picture_image(
                    state,
                    (column, height),
                    &destination,
                    &placeholders,
                    &failures,
                    &this,
                    cx,
                )
            }))
        }
    }
}

/// What the Kit is given for a picture in `state`.
fn picture_image(
    state: Option<PictureState>,
    (column, height): (f32, Option<f32>),
    destination: &str,
    placeholders: &Placeholders,
    failures: &Failures,
    view: &WeakEntity<ChapterView>,
    cx: &mut App,
) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
    match state {
        Some(PictureState::Ready(image)) => Some(Ok(image)),
        Some(PictureState::Pending(known)) => {
            let size = picture_size(known, column, height)?;
            let mut placeholders = placeholders.lock().ok()?;
            let image = placeholders
                .entry(size)
                .or_insert_with(|| placeholder_image(size));
            Some(Ok(Arc::clone(image)))
        }
        Some(PictureState::Failed) => {
            let new = failures
                .lock()
                .is_ok_and(|mut failures| failures.insert(destination.to_owned()));
            if new {
                let view = view.clone();
                cx.defer(move |cx| {
                    view.update(cx, ChapterView::failures_changed).ok();
                });
            }
            Some(Err(ImageCacheError::Asset(
                "the picture cannot be shown".into(),
            )))
        }
        // Not a picture of the book: never fetched from the network.
        None => Some(Err(ImageCacheError::Asset(
            "the picture is not part of the book".into(),
        ))),
    }
}

/// A transparent image of `size` pixels, to hold the place of a picture.
pub(crate) fn placeholder_image(size: (u32, u32)) -> Arc<RenderImage> {
    let pixels = vec![0; size.0 as usize * size.1 as usize * 4];
    Bitmap::from_rgba(size.0, size.1, pixels).map_or_else(
        || Arc::new(RenderImage::new(Vec::new())),
        Bitmap::into_render_image,
    )
}

pub(crate) fn reading_column(
    window: &Window,
    cx: &App,
    settings: &Settings,
    class: crate::shared::layout::SizeClass,
    family: &SharedString,
) -> f32 {
    let mut font = gpui_kit::font(family.clone());
    font.weight = reading_weight(settings);
    let system = cx.text_system();
    let zero = system
        .advance(system.resolve_font(&font), px(settings.text_size), '0')
        .map_or(settings.text_size * 0.54, |advance| advance.width.as_f32());
    let insets = crate::shared::safe_area::insets(window);
    let viewport = (window.viewport_size().width - insets.left - insets.right).as_f32();
    layout::column_width(viewport, zero, settings.reading.column, class)
}

fn reading_weight(settings: &Settings) -> FontWeight {
    if settings.reading.heavier {
        FontWeight::MEDIUM
    } else {
        FontWeight::NORMAL
    }
}

impl ChapterView {
    fn measure(&mut self, geometry: Geometry, cx: &App) {
        let line = geometry.line;
        let gap = geometry.gap;
        if self.geometry.as_ref() != Some(&geometry) {
            if self.geometry.is_some()
                && let Some(paging) = &mut self.paging
            {
                paging.reflowed = true;
            }
            self.geometry = Some(geometry);
            self.state.read(cx).list_state().remeasure();
        }
        if let Some(paging) = &self.paging
            && (self.pictures.is_some() || !self.figure_sources.is_empty())
        {
            let list = self.state.read(cx).list_state();
            let page = paging.height.get().as_f32();
            // Leave room for the paragraph gap and the line that can precede an inline image.
            let height = if page >= 1.0 {
                (page - gap - line).max(1.0)
            } else {
                0.0
            };
            if self.picture_height != Some(height) {
                self.picture_height = Some(height);
                list.remeasure();
            }
        }
    }
}

impl Render for ChapterView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let (settings, tone, class, font) = match Appearance::try_global(cx) {
            Some(appearance) => {
                let appearance = appearance.read(cx);
                (
                    appearance.settings().clone(),
                    Some(appearance.page_tone(window)),
                    appearance.size_class(window),
                    appearance.reading_font(cx),
                )
            }
            None => (
                Settings::default(),
                None,
                crate::shared::layout::SizeClass::Expanded,
                cx.theme().font_family.clone(),
            ),
        };
        // What GPUI makes of a relative line height: whole pixels.
        let line = (settings.text_size * settings.line_height).round();
        let gap = settings.text_size * settings.reading.paragraph_gap;
        let weight = reading_weight(&settings);
        let column = reading_column(window, cx, &settings, class, &font);
        self.measure(
            Geometry {
                column,
                size: settings.text_size,
                line,
                gap,
                weight,
                font: font.clone(),
            },
            cx,
        );
        self.repaginate(line, gap, cx);
        self.settle(window, cx);
        let (page, ink) = tone.map_or((cx.theme().background, cx.theme().foreground), page_colors);
        self.draw_figures(
            tone.map_or_else(|| Palette::of(page, ink), Palette::from),
            cx,
        );
        let viewport = window.viewport_size().width.as_f32();
        let stage = Stage {
            table: self.figures.clone(),
            column,
            page: self.picture_height,
            text_size: settings.text_size,
            gap,
            enlarge: self.on_enlarge.clone(),
        };
        let source: SourceOf = Arc::new(self.image_source(column, cx));
        let extensions = Self::extensions(stage, Arc::clone(&source));
        let style = self.page_style(tone, gap, (page, ink), window, cx);
        let frame = self.frame(column, window, cx);
        // The ghost is drawn as the text is, so that its blocks are as tall.
        let text_view = |state: &Entity<TextViewState>| {
            let source = Arc::clone(&source);
            TextView::new(state)
                .style(style.clone())
                .scrollable(true)
                .markdown_extensions(extensions.clone())
                .image_source(move |uri| source(uri))
                .text_size(px(settings.text_size))
                .line_height(relative(settings.line_height))
                .font_family(font.clone())
                .font_weight(weight)
                .text_color(ink)
        };
        let ghost_view = self
            .ghost
            .as_ref()
            .filter(|_| !matches!(frame.ghost, GhostDraw::None))
            .map(|ghost| text_view(&ghost.state));
        let view = self.following_links(text_view(&self.state).selectable(true));
        let article = div()
            .id("chapter-text")
            .role(Role::Article)
            .aria_label(self.label.clone())
            .test_support()
            .size_full()
            .flex()
            .bg(page)
            .capture_any_mouse_down(cx.listener(Self::press_note))
            .capture_any_mouse_up(cx.listener(Self::release_note));
        if self.paging.is_none() {
            return article
                .relative()
                .justify_center()
                .child(div().h_full().w(px(column)).child(view))
                .child(self.watch_scroll(cx));
        }
        let hints = (viewport - column) / 2.0 >= MARGIN_HINT;
        article
            .relative()
            // A leaf that is lifted off goes out of the stage.
            .overflow_hidden()
            .child(self.measure_stage())
            .child(Self::wheel_catcher(cx))
            .child(Self::margin(Direction::Back, hints, ink, cx))
            .child(self.sheet((view, ghost_view), frame, (column, page), cx))
            .child(Self::margin(Direction::Forward, hints, ink, cx))
    }
}

impl ChapterView {
    /// What following a link of the text does, when the owner follows links
    /// or footnotes: a link the Kit made to a footnote or back to its
    /// reference goes to [`Self::on_note`], any other to [`Self::on_link`].
    /// The Kit follows a click on a link to a footnote itself; what comes
    /// here is the keyboard, assistive technology and the middle button.
    pub(crate) fn link_follower(
        &self,
    ) -> Option<impl Fn(&str, &mut Window, &mut App) + 'static + use<>> {
        let (notes, on_note, on_link) = (
            Arc::clone(&self.notes),
            self.on_note.clone(),
            self.on_link.clone(),
        );
        (on_link.is_some() || on_note.is_some()).then_some(
            move |destination: &str, window: &mut Window, cx: &mut App| {
                if let Some(on_note) = &on_note
                    && let Some(target) = notes.target(destination)
                {
                    on_note(target, window, cx);
                } else if let Some(on_link) = &on_link {
                    on_link(destination, window, cx);
                }
            },
        )
    }

    /// Where the footnote reference drawn under `position` leads, when the
    /// owner follows footnotes: the number the Kit draws for a reference
    /// spans the carets at the two ends of its source.
    fn note_at(&self, position: Point<Pixels>, cx: &App) -> Option<u32> {
        if self.on_note.is_none() || self.notes.references.is_empty() {
            return None;
        }
        let state = self.state.read(cx);
        let hit = state.source_offset_for_point(position)?;
        let offset = u32::try_from(hit.offset()).ok()?;
        self.notes.references_at(offset).find_map(|(span, target)| {
            let start = state.bounds_for_source_offset(
                usize::try_from(span.start).ok()?,
                CaretAffinity::Downstream,
            )?;
            let end = state.bounds_for_source_offset(
                usize::try_from(span.end).ok()?,
                CaretAffinity::Upstream,
            )?;
            let across = start.left() <= position.x && position.x <= end.right();
            let down = start.top() <= position.y && position.y <= start.bottom();
            (across && down).then_some(target)
        })
    }

    /// A press on a footnote reference is the reader's: the Kit neither
    /// starts a selection with it nor follows the link inside its list.
    fn press_note(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.pressed_note = None;
        if event.button != MouseButton::Left {
            return;
        }
        self.pressed_note = self.note_at(event.position, cx);
        if self.pressed_note.is_some() {
            cx.stop_propagation();
        }
    }

    /// Follows the footnote reference the pointer was pressed and let go on.
    fn release_note(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(pressed) = self.pressed_note.take() else {
            return;
        };
        cx.stop_propagation();
        if event.button != MouseButton::Left || self.note_at(event.position, cx) != Some(pressed) {
            return;
        }
        if let Some(on_note) = self.on_note.clone() {
            // The owner moves this view: not while it is being updated.
            window.defer(cx, move |window, cx| on_note(pressed, window, cx));
        }
    }

    fn extensions(stage: Stage, source: SourceOf) -> MarkdownExtensions {
        // The plugins read the table when the text is parsed, so the parser
        // is the same whatever the table holds: its revision never changes.
        let pictures = stage.enlarge.clone().map(|enlarge| BlockPictures {
            figures: stage.table.clone(),
            source,
            enlarge,
        });
        let extensions = MarkdownExtensions::default().plugin(BlockFigures(stage.clone()));
        // After the figures, which take the pictures that show one.
        let extensions = match pictures {
            Some(pictures) => extensions.plugin(pictures),
            None => extensions,
        };
        extensions.plugin(LineFigures(stage)).parser_revision(1)
    }

    fn page_style(
        &mut self,
        tone: Option<crate::shared::theme::PageTone>,
        gap: f32,
        (page, ink): (Hsla, Hsla),
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> TextViewStyle {
        let mut style =
            TextViewStyle::default().with_paragraph_gap(rems(gap / window.rem_size().as_f32()));
        if let Some(tone) = tone {
            let colors = tone.colors();
            self.sync_search(colors.search.into(), cx);
            style = style
                .with_dark(tone.is_dark())
                .with_code_background(page)
                .with_inline_code(gpui_kit::HighlightStyle {
                    background_color: Some(page),
                    ..Default::default()
                })
                .with_border(colors.muted.into())
                .with_foreground(ink)
                .with_muted_foreground(ink)
                .with_link(colors.link.into())
                .with_selection(colors.selection.into());
        }
        style
    }

    /// Samples the list after it lays out. The Kit can update its list
    /// directly, for example during a scrollbar drag or a touch gesture.
    fn watch_scroll(&self, cx: &Context<'_, Self>) -> impl IntoElement {
        let entity = cx.entity().downgrade();
        let previous = self.observed_scroll.clone();
        let list = self.state.read(cx).list_state().clone();
        canvas(
            move |_, window, cx| {
                let offset = list.logical_scroll_top();
                if previous.replace(Some(offset)) != Some(offset) {
                    let entity = entity.clone();
                    window.defer(cx, move |_, cx| {
                        entity
                            .update(cx, |view, cx| {
                                if !view.is_paged() && view.landing.is_none() {
                                    cx.emit(ChapterViewEvent::Moved);
                                }
                            })
                            .ok();
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_0()
    }

    /// Shows one page at the top of a sheet of the available height, and
    /// the page that leaves while the page is turned.
    fn sheet(
        &mut self,
        (view, ghost_view): (TextView, Option<TextView>),
        frame: Frame,
        (column, paper): (f32, Hsla),
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let Frame {
            page,
            last_page,
            waiting,
            visible,
            layers,
            ghost,
        } = frame;
        let list = self.state.read(cx).list_state().clone();
        if let Some(page) = page {
            show_page(&list, page);
        }
        let height = self.paging.as_ref().map(|paging| paging.height.clone());
        let sheet = height.as_ref().map_or(px(0.0), |height| height.get());
        let seen_offset = list.max_offset_for_scrollbar().y;
        let watch = canvas(
            move |bounds, window, _| {
                let resized = height
                    .as_ref()
                    .is_some_and(|height| height.replace(bounds.size.height) != bounds.size.height);
                if resized || list.max_offset_for_scrollbar().y != seen_offset {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0();
        let widths = (column, self.stage.get().max(column));
        let dark = paper.l < 0.5;
        // Leaves are paper while one lies over the other.
        let paper_of = layers.ghost.is_some().then_some(paper);
        let own = Self::page_frame(view, page, last_page, waiting, sheet, column)
            // The text under it is painted, so that its rows can be looked
            // at, but not seen until its page is settled.
            .when(waiting, |frame| {
                frame.child(div().absolute().inset_0().bg(paper))
            });
        let own = Self::leaf(
            own,
            Leaf {
                opacity: if visible { layers.page.opacity } else { 0.0 },
                ..layers.page
            },
            widths,
            paper_of,
            dark,
        );
        let ghost = match (ghost, ghost_view, &self.ghost) {
            (GhostDraw::Page(shown), Some(ghost_view), Some(state)) => {
                show_page(state.state.read(cx).list_state(), shown.page);
                let frame = Self::page_frame(
                    ghost_view,
                    Some(shown.page),
                    shown.last,
                    false,
                    sheet,
                    column,
                );
                Some(Self::leaf(
                    frame,
                    layers.ghost.unwrap_or(turn::STILL),
                    widths,
                    paper_of,
                    dark,
                ))
            }
            (GhostDraw::Unseen, Some(ghost_view), _) => Some(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(0.0)
                    .child(Self::page_frame(
                        ghost_view, None, false, false, sheet, column,
                    )),
            ),
            _ => None,
        };
        let (below, above) = if layers.ghost_above {
            (None, ghost)
        } else {
            (ghost, None)
        };
        div()
            .relative()
            .flex_none()
            .w(px(column))
            .h_full()
            .children(below)
            .child(own)
            .children(above)
            .child(watch)
            .into_any_element()
    }

    /// `view`, which follows the links of its text when the owner does.
    fn following_links(&self, view: TextView) -> TextView {
        match self.link_follower() {
            Some(follow) => view.on_link_click(move |destination, event, window, cx| {
                if followed(event) {
                    follow(destination, window, cx);
                }
            }),
            None => view,
        }
    }

    /// Keeps how wide the stage of the leaves is.
    fn measure_stage(&self) -> impl IntoElement + use<> {
        let stage = Rc::clone(&self.stage);
        canvas(
            move |bounds, window, _| {
                let width = bounds.size.width.as_f32();
                if (stage.replace(width) - width).abs() > 0.5 {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// A page of `view` at the top of the sheet. The page shows only its own
    /// lines. Its list is as tall as the sheet, so that while the page waits,
    /// the rows of the block after it are painted too and can be looked at:
    /// the Kit answers only for what showed. On the last page it is as tall
    /// as the page, since a list backfills a viewport taller than the
    /// remaining text with the page before.
    fn page_frame(
        view: TextView,
        page: Option<Page>,
        last_page: bool,
        waiting: bool,
        sheet: Pixels,
        column: f32,
    ) -> gpui_kit::Div {
        div()
            .relative()
            .size_full()
            .when_some(
                page.filter(|page| page.extent > 0.0 && (last_page || !waiting)),
                |clip, page| clip.h(px(page.extent)),
            )
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .h_full()
                    .when(page.is_some() && !last_page, |list| list.h(sheet))
                    .child(view.w(px(column + SCROLLBAR_ROOM)).pr(px(SCROLLBAR_ROOM))),
            )
    }

    /// A leaf as wide as the stage, `width`, with `content` in the column at
    /// its middle, drawn as `leaf` says, on `paper` when it is given.
    fn leaf(
        content: impl IntoElement,
        leaf: Leaf,
        (column, width): (f32, f32),
        paper: Option<Hsla>,
        dark: bool,
    ) -> gpui_kit::Div {
        let side = ((width - column) / 2.0).max(0.0);
        let shadow = if dark { SHADOW.1 } else { SHADOW.0 };
        let black = |alpha: f32| Hsla {
            h: 0.0,
            s: 0.0,
            l: 0.0,
            a: alpha,
        };
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(leaf.x - side))
            .w(px(column + 2.0 * side))
            .opacity(leaf.opacity)
            .when_some(paper, gpui_kit::Styled::bg)
            .when(leaf.shadow > 0.0, |sheet| {
                sheet.shadow(vec![BoxShadow {
                    color: black(shadow * leaf.shadow),
                    offset: point(px(6.0), px(0.0)),
                    blur_radius: px(32.0),
                    spread_radius: px(0.0),
                    inset: false,
                }])
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(side))
                    .w(px(column))
                    .child(content),
            )
    }

    /// Takes the wheel before the text does. The Kit scrolls its list while
    /// an event is on its way down, so the view claims the event earlier: a
    /// listener of an element that is painted first is asked first.
    fn wheel_catcher(cx: &mut Context<'_, Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && hitbox.should_handle_scroll(window) {
                        cx.stop_propagation();
                        view.update(cx, |view, cx| view.on_wheel(event, cx)).ok();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// The margin beside a paged text: a click on it turns the page, and
    /// while the pointer is over it, it shows which way.
    fn margin(
        direction: Direction,
        hints: bool,
        ink: Hsla,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let (group, icon) = match direction {
            Direction::Back => ("margin-back", IconName::ChevronLeft),
            Direction::Forward => ("margin-forward", IconName::ChevronRight),
        };
        div()
            .group(group)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, _, cx| cx.emit(ChapterViewEvent::Turn(direction))),
            )
            .children(hints.then(|| {
                div()
                    .text_color(ink)
                    .opacity(0.0)
                    .group_hover(group, |style| style.opacity(0.45))
                    .child(Icon::new(icon).large())
            }))
            .into_any_element()
    }
}

/// Whether a click on a link follows it: the main or middle button, a key, or
/// a tap that is not a long press. The Kit's own rule.
fn followed(event: &ClickEvent) -> bool {
    match event {
        ClickEvent::Mouse(click) => {
            matches!(click.up.button, MouseButton::Left | MouseButton::Middle)
        }
        ClickEvent::Keyboard(_) => true,
        ClickEvent::Touch(click) => !click.long_press,
    }
}
