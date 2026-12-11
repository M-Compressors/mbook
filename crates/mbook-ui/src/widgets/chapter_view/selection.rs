//! What the menu of the text asks the view: the selection the reader made,
//! and the link under the pointer.

use gpui_kit::base::text::{CaretAffinity, TextViewState};
use gpui_kit::{App, Bounds, Context, Pixels, Point};

use super::ChapterView;
use crate::entities::book::chapter::link_spans;

impl ChapterView {
    /// The text selected in this view, as the Kit copies it; empty when
    /// nothing of it is selected.
    pub(crate) fn selected_text(&self, cx: &App) -> String {
        self.state.read(cx).selected_text()
    }

    /// Selects the whole text of the chapter.
    pub(crate) fn select_all(&mut self, cx: &mut Context<'_, Self>) {
        self.state.update(cx, TextViewState::select_all);
    }

    /// The destination of the link drawn under `position`, in window pixels,
    /// as written in the text; `None` beside every link and while the text is
    /// not painted. The links are found in the source the first time one is
    /// asked for.
    pub(crate) fn link_at(&self, position: Point<Pixels>, cx: &App) -> Option<String> {
        let state = self.state.read(cx);
        let hit = state.source_offset_for_point(position)?;
        let offset = u32::try_from(hit.offset()).ok()?;
        let links = self.links.get_or_init(|| link_spans(&self.text));
        links
            .iter()
            .filter(|(span, _)| span.start <= offset && offset <= span.end)
            .find(|(span, _)| {
                let start =
                    state.bounds_for_source_offset(span.start as usize, CaretAffinity::Downstream);
                let end =
                    state.bounds_for_source_offset(span.end as usize, CaretAffinity::Upstream);
                start
                    .zip(end)
                    .is_some_and(|(start, end)| covers(start, end, position))
            })
            .map(|(_, url)| url.clone())
    }

    /// A point just after the caret at the byte `offset` of the source, on
    /// the middle of its row, in window pixels, for tests. `None` while it
    /// is not painted.
    #[cfg(test)]
    pub(crate) fn point_after(&self, offset: u32, cx: &App) -> Option<Point<Pixels>> {
        let caret = self
            .state
            .read(cx)
            .bounds_for_source_offset(offset as usize, CaretAffinity::Downstream)?;
        Some(gpui_kit::point(
            caret.left() + gpui_kit::px(2.0),
            (caret.top() + caret.bottom()) / 2.0,
        ))
    }
}

/// Whether text that runs from the caret `start` to the caret `end`, over one
/// row or several, is drawn under `position`: within its rows, after `start`
/// on the first and before `end` on the last.
fn covers(start: Bounds<Pixels>, end: Bounds<Pixels>, position: Point<Pixels>) -> bool {
    if position.y < start.top() || position.y > end.bottom() {
        return false;
    }
    let first = position.y <= start.bottom();
    let last = position.y >= end.top();
    (!first || position.x >= start.left()) && (!last || position.x <= end.right())
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px, size};

    use super::*;

    fn caret(x: f32, top: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(top)), size(px(0.0), px(20.0)))
    }

    #[test]
    fn a_point_between_the_carets_of_one_row_is_covered() {
        assert!(covers(
            caret(10.0, 0.0),
            caret(60.0, 0.0),
            point(px(30.0), px(10.0))
        ));
    }

    #[test]
    fn a_point_before_or_after_a_link_of_one_row_is_not_covered() {
        let (start, end) = (caret(10.0, 0.0), caret(60.0, 0.0));
        assert!(!covers(start, end, point(px(5.0), px(10.0))));
        assert!(!covers(start, end, point(px(65.0), px(10.0))));
    }

    #[test]
    fn a_point_above_or_below_the_rows_is_not_covered() {
        let (start, end) = (caret(10.0, 20.0), caret(60.0, 20.0));
        assert!(!covers(start, end, point(px(30.0), px(10.0))));
        assert!(!covers(start, end, point(px(30.0), px(50.0))));
    }

    #[test]
    fn a_link_over_two_rows_covers_the_end_of_the_first_and_the_start_of_the_second() {
        let (start, end) = (caret(200.0, 0.0), caret(40.0, 20.0));
        assert!(covers(start, end, point(px(250.0), px(10.0))));
        assert!(covers(start, end, point(px(20.0), px(30.0))));
        assert!(!covers(start, end, point(px(100.0), px(10.0))));
        assert!(!covers(start, end, point(px(100.0), px(30.0))));
    }

    #[test]
    fn a_middle_row_of_a_long_link_is_covered_across() {
        let (start, end) = (caret(200.0, 0.0), caret(40.0, 40.0));
        assert!(covers(start, end, point(px(5.0), px(30.0))));
        assert!(covers(start, end, point(px(300.0), px(30.0))));
    }
}
