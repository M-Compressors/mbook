//! The menu of the text of the reader: what a right click on it offers, and
//! the floating toolbar of a long-press selection on Android.
//!
//! The commands are actions of the page, so the menu of the platform and the
//! toolbar send them as keys would: Copy, Copy link, Find in book, Share and
//! Select all.

use gpui_kit::base::TextSelection;
use gpui_kit::{
    Action, App, ClipboardItem, Context, InteractiveElement, MouseDownEvent, Pixels, Point, Window,
    actions,
};
use rust_i18n::t;

use super::{Phase, ReaderPage};
use crate::entities::book::chapter::Target;
use crate::features::import_book::error_chain;
use crate::shared::share_text::ShareTextError;
use crate::shared::ui::{TextMenu, announce};
use crate::widgets::chapter_view::ChapterView;

actions!(
    reader,
    [
        /// Copies the selected text.
        CopySelection,
        /// Finds the selected text in the book.
        FindSelection,
        /// Offers the selected text to the share sheet of the platform.
        ShareSelection,
        /// Selects the whole text of the chapter.
        SelectAllText,
    ]
);

/// Copies the address of a web link of the text.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = reader, no_json)]
pub(super) struct CopyLink {
    url: String,
}

/// How the page offers text to the share sheet; a test records it instead.
pub(super) type ShareText = fn(&str) -> Result<(), ShareTextError>;

impl ReaderPage {
    /// The menu of the text for the pointer at `position`, in window pixels:
    /// what can be done with the selection, and Copy link over a web link.
    /// `None` while no chapter is shown.
    pub(super) fn text_menu(&self, position: Point<Pixels>, cx: &App) -> Option<TextMenu> {
        let Phase::Ready(reading) = &self.phase else {
            return None;
        };
        if reading.error.is_some() || reading.prepared.is_none() {
            return None;
        }
        let view = self.view.read(cx);
        let selected = !view.selected_text(cx).trim().is_empty();
        let link = view.link_at(position, cx).and_then(|destination| {
            match reading.prepared.as_ref()?.links.get(&destination)? {
                Target::External(url) => Some(url.clone()),
                _ => None,
            }
        });
        let mut menu = TextMenu::new(self.focus_handle.clone()).command(
            t!("menu.copy"),
            Box::new(CopySelection),
            selected,
        );
        if let Some(url) = link {
            menu = menu.command(t!("reader.copy_link"), Box::new(CopyLink { url }), true);
        }
        Some(
            menu.separator()
                .command(
                    t!("reader.find_selection"),
                    Box::new(FindSelection),
                    selected && reading.source.is_some(),
                )
                .command(
                    t!("reader.share_selection"),
                    Box::new(ShareSelection),
                    selected,
                )
                .separator()
                .command(t!("menu.select_all"), Box::new(SelectAllText), true)
                .keeping_selection(),
        )
    }

    /// Opens the menu of the text where the right button was pressed.
    pub(super) fn open_text_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(menu) = self.text_menu(event.position, cx) {
            self.touch(cx);
            menu.show(event.position, window, cx);
            // The focus stays where it is, inside the page.
            window.prevent_default();
        }
    }

    /// The selected text without the white space around it.
    fn selection(&self, cx: &App) -> String {
        self.view.read(cx).selected_text(cx).trim().to_owned()
    }

    /// `element`, the page, with the commands of the menu of the text.
    pub(super) fn on_selection_actions<E: InteractiveElement>(
        element: E,
        cx: &mut Context<'_, Self>,
    ) -> E {
        element
            .on_action(cx.listener(|this, _: &CopySelection, _, cx| this.copy_selection(cx)))
            .on_action(|link: &CopyLink, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(link.url.clone()));
            })
            .on_action(cx.listener(|this, _: &FindSelection, window, cx| {
                this.find_selection(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShareSelection, window, cx| {
                this.share_selection(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAllText, window, cx| {
                this.select_all_text(window, cx);
            }))
    }

    fn copy_selection(&mut self, cx: &mut Context<'_, Self>) {
        let text = self.selection(cx);
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Selects the whole chapter. A selection made by a long press keeps its
    /// handles and its menu over the result.
    fn select_all_text(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if TextSelection::touch_selection(window, cx).is_some() {
            TextSelection::select_all(window, cx);
        } else {
            self.view.update(cx, ChapterView::select_all);
        }
    }

    /// Opens Find in book with the selected text, its line breaks as spaces.
    pub(super) fn find_selection(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let query = search_query(&self.selection(cx));
        if query.is_empty() {
            return;
        }
        let was_open = self.search.open;
        self.search
            .input
            .update(cx, |input, cx| input.set_value(query, window, cx));
        self.show_search(window, cx);
        if was_open {
            self.search_book(false, false, cx);
        }
    }

    /// Offers the selected text to the share sheet, and announces a failure.
    fn share_selection(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let text = self.selection(cx);
        if text.is_empty() {
            return;
        }
        if let Err(error) = (self.share_text)(&text) {
            announce(share_failure(&error), window, cx);
        }
    }
}

/// The announcement of text that could not be offered to the share sheet.
fn share_failure(error: &ShareTextError) -> String {
    t!("reader.share_failed", reason = error_chain(error)).into_owned()
}

/// The words of `selection` as one line to look for: every run of white
/// space, line breaks included, as one space.
fn search_query(selection: &str) -> String {
    selection.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_has_the_words_of_the_selection_on_one_line() {
        assert_eq!(search_query("  the\nquick \t brown\r\n"), "the quick brown");
    }

    #[test]
    fn a_failed_share_says_why() {
        let error = ShareTextError::from(robius_share::Error::AlreadyOpen);
        assert_eq!(
            share_failure(&error),
            "Could not share the text. the share sheet could not be shown: \
             another share sheet is already open."
        );
    }

    #[test]
    fn a_blank_selection_is_no_query() {
        assert_eq!(search_query(" \n "), "");
    }
}
