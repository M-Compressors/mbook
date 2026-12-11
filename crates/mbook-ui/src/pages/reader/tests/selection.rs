//! The menu of the text: a right click, and the toolbar of a long press.

use std::cell::RefCell;

use gpui_kit::{
    LongPressEvent, MouseButton, Pixels, PlatformInput, Point, TestAppContext, TouchPhase,
};

use super::*;
use crate::shared::share_text::ShareTextError;
use crate::shared::ui::TextMenu;
use crate::shared::ui::selection_toolbar::{self, DISMISSED, Presented, Request};
use crate::widgets::chapter_view::ChapterView;

/// Where the words `needle` of the first chapter are drawn: just after the
/// caret before them.
fn point_of(started: &Started, needle: &str, cx: &TestAppContext) -> Point<Pixels> {
    let offset = u32::try_from(CH01.find(needle).unwrap()).unwrap();
    started
        .page
        .read_with(cx, |page, cx| page.view.read(cx).point_after(offset, cx))
        .unwrap()
}

fn right_click(started: &Started, at: Point<Pixels>, cx: &mut TestAppContext) {
    testing::frame(cx, started.window, move |window, cx| {
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    });
    settle(started, cx);
}

fn shown(cx: &TestAppContext) -> Vec<String> {
    cx.read(TextMenu::shown_labels).unwrap_or_default()
}

fn choose(started: &Started, label: &str, cx: &mut TestAppContext) {
    let wanted = label.to_owned();
    let chosen = testing::frame(cx, started.window, move |window, cx| {
        TextMenu::choose_shown(&wanted, window, cx)
    });
    assert!(chosen, "no command {label} in {:?}", shown(cx));
    settle(started, cx);
}

fn select_all(started: &Started, cx: &mut TestAppContext) {
    started
        .page
        .update(cx, |page, cx| page.view.update(cx, ChapterView::select_all));
    settle(started, cx);
}

fn selected(started: &Started, cx: &TestAppContext) -> String {
    started
        .page
        .read_with(cx, |page, cx| page.view.read(cx).selected_text(cx))
}

fn clipboard(cx: &TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

/// The book of two chapters, open at the first, [`CH01`].
fn plain(cx: &mut TestAppContext) -> TestResult<Started> {
    start(cx, 800.0)
}

#[gpui_kit::test]
fn a_right_click_without_a_selection_offers_only_select_all(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "One", cx);
    right_click(&started, at, cx);
    assert_eq!(
        shown(cx),
        [
            "[Copy]",
            "-",
            "[Find in book]",
            "[Share…]",
            "-",
            "Select all"
        ]
    );
}

#[gpui_kit::test]
fn a_right_click_on_a_web_link_copies_its_address(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "web]", cx);
    right_click(&started, at, cx);
    assert_eq!(shown(cx)[1], "Copy link");
    choose(&started, "Copy link", cx);
    assert_eq!(clipboard(cx).as_deref(), Some("https://example.org"));
}

#[gpui_kit::test]
fn a_link_to_another_chapter_has_no_address_to_copy(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "two]", cx);
    right_click(&started, at, cx);
    assert!(!shown(cx).iter().any(|label| label == "Copy link"));
}

#[gpui_kit::test]
fn select_all_in_the_menu_selects_the_chapter(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "One", cx);
    right_click(&started, at, cx);
    choose(&started, "Select all", cx);
    assert!(selected(&started, cx).contains("A named paragraph."));
}

#[gpui_kit::test]
fn copy_puts_the_selection_on_the_clipboard_without_its_outer_space(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    select_all(&started, cx);
    let at = point_of(&started, "One", cx);
    right_click(&started, at, cx);
    assert_eq!(
        shown(cx),
        ["Copy", "-", "Find in book", "Share…", "-", "Select all"]
    );
    choose(&started, "Copy", cx);
    let copied = clipboard(cx).unwrap();
    assert!(copied.starts_with("One"), "{copied:?}");
    assert!(copied.ends_with("A named paragraph."), "{copied:?}");
}

#[gpui_kit::test]
fn find_in_book_looks_for_the_selection_on_one_line(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    select_all(&started, cx);
    let at = point_of(&started, "One", cx);
    right_click(&started, at, cx);
    choose(&started, "Find in book", cx);
    let (open, query) = started.page.read_with(cx, |page, cx| {
        (
            page.search.open,
            page.search.input.read(cx).value().to_string(),
        )
    });
    assert!(open);
    assert!(query.starts_with("One See two"), "{query:?}");
    assert!(!query.contains('\n'));
}

#[gpui_kit::test]
fn find_in_book_with_the_bar_open_looks_for_the_new_selection(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let page = started.page.clone();
    cx.update_window(started.window, |_, window, cx| {
        page.update(cx, |page, cx| page.show_search(window, cx));
    })
    .unwrap();
    settle(&started, cx);
    assert!(started.page.read_with(cx, |page, _| page.search.open));
    select_all(&started, cx);
    let page = started.page.clone();
    cx.update_window(started.window, |_, window, cx| {
        page.update(cx, |page, cx| page.find_selection(window, cx));
    })
    .unwrap();
    settle(&started, cx);
    let query = started.page.read_with(cx, |page, cx| {
        page.search.input.read(cx).value().to_string()
    });
    assert!(query.starts_with("One"), "{query:?}");
}

thread_local! {
    static SHARED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "it stands in for the share sheet, which can fail"
)]
fn record_share(text: &str) -> Result<(), ShareTextError> {
    SHARED.with(|shared| shared.borrow_mut().push(text.to_owned()));
    Ok(())
}

fn refuse_share(_: &str) -> Result<(), ShareTextError> {
    Err(ShareTextError::from(robius_share::Error::AlreadyOpen))
}

#[gpui_kit::test]
fn share_offers_the_selection_to_the_share_sheet(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    started
        .page
        .update(cx, |page, _| page.share_text = record_share);
    select_all(&started, cx);
    let at = point_of(&started, "One", cx);
    right_click(&started, at, cx);
    choose(&started, "Share…", cx);
    let shared = SHARED.with(|shared| shared.borrow().clone());
    assert_eq!(shared.len(), 1);
    assert!(shared[0].ends_with("A named paragraph."));
}

#[gpui_kit::test]
fn a_share_sheet_that_cannot_be_shown_is_announced(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    started
        .page
        .update(cx, |page, _| page.share_text = refuse_share);
    select_all(&started, cx);
    let at = point_of(&started, "One", cx);
    right_click(&started, at, cx);
    choose(&started, "Share…", cx);
    let told = testing::frame(cx, started.window, |window, cx| {
        gpui_kit::component::WindowExt::notifications(window, cx).len()
    });
    assert_eq!(told, 1);
}

#[gpui_kit::test]
fn a_right_click_beside_an_open_book_opens_no_menu(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    let at = gpui_kit::point(gpui_kit::px(400.0), gpui_kit::px(300.0));
    right_click(&started, at, cx);
    started.page.update(cx, |page, _| {
        page.phase = Phase::Failed("gone".to_owned());
    });
    right_click(&started, at, cx);
    assert_eq!(shown(cx), Vec::<String>::new());
}

#[gpui_kit::test]
fn a_chapter_that_could_not_be_read_opens_no_menu(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    started.page.update(cx, |page, cx| {
        let generation = page.chapter_generation;
        page.chapter_ready(
            generation,
            Arrival::Start,
            Err(BookError::NoSuchChapter(9)),
            cx,
        );
    });
    settle(&started, cx);
    right_click(
        &started,
        gpui_kit::point(gpui_kit::px(400.0), gpui_kit::px(300.0)),
        cx,
    );
    assert_eq!(shown(cx), Vec::<String>::new());
}

#[gpui_kit::test]
fn the_commands_of_the_selection_do_nothing_without_one(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".to_owned()));
    started
        .page
        .update(cx, |page, _| page.share_text = record_share);
    let page = started.page.clone();
    cx.update_window(started.window, |_, window, cx| {
        let focus = page.focus_handle(cx);
        for action in [
            crate::pages::reader::selection::CopySelection.boxed_clone(),
            crate::pages::reader::selection::FindSelection.boxed_clone(),
            crate::pages::reader::selection::ShareSelection.boxed_clone(),
        ] {
            focus.dispatch_action(&*action, window, cx);
        }
    })
    .unwrap();
    settle(&started, cx);
    assert_eq!(clipboard(cx).as_deref(), Some("before"));
    assert!(!started.page.read_with(cx, |page, _| page.search.open));
    assert_eq!(SHARED.with(|shared| shared.borrow().len()), 0);
}

// The toolbar of a long press

fn long_press(started: &Started, at: Point<Pixels>, cx: &mut TestAppContext) {
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        testing::frame(cx, started.window, move |window, cx| {
            window.dispatch_event(
                PlatformInput::LongPress(LongPressEvent {
                    phase,
                    start_position: at,
                    position: at,
                }),
                cx,
            );
        });
    }
    settle(started, cx);
}

fn presented(cx: &TestAppContext) -> Vec<Request> {
    cx.read(|cx| {
        cx.try_global::<Presented>()
            .map_or_else(Vec::new, |presented| presented.0.clone())
    })
}

fn menu_of_the_kit_is_open(started: &Started, cx: &mut TestAppContext) -> bool {
    testing::frame(cx, started.window, |window, cx| {
        gpui_kit::base::TextSelection::touch_selection(window, cx)
            .is_some_and(|selection| selection.is_menu_open())
    })
}

#[gpui_kit::test]
fn a_long_press_shows_the_toolbar_in_place_of_the_menu_of_the_kit(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "named", cx);
    long_press(&started, at, cx);
    assert_eq!(selected(&started, cx).trim(), "named");
    assert!(!menu_of_the_kit_is_open(&started, cx));
    let Some(Request::Show {
        bounds,
        labels,
        text,
    }) = presented(cx).last().cloned()
    else {
        panic!("no toolbar: {:?}", presented(cx));
    };
    assert_eq!(labels, ["Copy", "Find in book", "Share…", "Select all"]);
    assert_eq!(text.trim(), "named");
    assert!(bounds.size.width > 0.0 && bounds.size.height > 0.0);
}

#[gpui_kit::test]
fn copy_in_the_toolbar_copies_and_ends_the_selection(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "named", cx);
    long_press(&started, at, cx);
    cx.update(|cx| selection_toolbar::choose(0, cx));
    settle(&started, cx);
    assert_eq!(clipboard(cx).as_deref(), Some("named"));
    assert_eq!(selected(&started, cx), "");
    assert_eq!(presented(cx).last(), Some(&Request::Hide));
}

#[gpui_kit::test]
fn select_all_in_the_toolbar_keeps_the_selection_and_moves_the_toolbar(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "named", cx);
    long_press(&started, at, cx);
    let before = presented(cx).len();
    cx.update(|cx| selection_toolbar::choose(3, cx));
    settle(&started, cx);
    assert!(selected(&started, cx).contains("A named paragraph."));
    assert!(!menu_of_the_kit_is_open(&started, cx));
    let after = presented(cx);
    assert!(after.len() > before);
    assert!(matches!(after.last(), Some(Request::Show { .. })));
}

#[gpui_kit::test]
fn a_dismissed_toolbar_ends_the_selection(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    let at = point_of(&started, "named", cx);
    long_press(&started, at, cx);
    let before = presented(cx).len();
    cx.update(|cx| selection_toolbar::choose(DISMISSED, cx));
    settle(&started, cx);
    assert_eq!(selected(&started, cx), "");
    // The activity took the toolbar away itself: it is not asked again.
    assert_eq!(presented(cx).len(), before);
}

#[gpui_kit::test]
fn an_item_the_toolbar_does_not_have_does_nothing(cx: &mut TestAppContext) {
    let started = plain(cx).unwrap();
    settle(&started, cx);
    cx.update(|cx| selection_toolbar::choose(0, cx));
    let at = point_of(&started, "named", cx);
    long_press(&started, at, cx);
    cx.update(|cx| selection_toolbar::choose(9, cx));
    cx.update(|cx| selection_toolbar::choose(-7, cx));
    settle(&started, cx);
    assert_eq!(selected(&started, cx).trim(), "named");
}
