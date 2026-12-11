//! The menu a right click opens in Visual.

use gpui_kit::{MouseButton, TestAppContext};

use super::*;
use crate::shared::ui::TextMenu;

fn visual(cx: &mut TestAppContext, text: &str) -> Setup {
    let setup = start_with(cx, 1280.0, &[("ch01.md", text)]);
    cx.run_until_parked();
    click(&setup, "mode-visual", cx);
    setup
}

fn right_click(setup: &Setup, cx: &mut TestAppContext) {
    frame(setup, cx, |window, cx| {
        let at = window.find("visual-viewport").bounds().center();
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    });
    cx.run_until_parked();
}

fn shown(cx: &TestAppContext) -> Vec<String> {
    cx.read(TextMenu::shown_labels).unwrap_or_default()
}

fn choose_shown(setup: &Setup, label: &str, cx: &mut TestAppContext) {
    let wanted = label.to_owned();
    let chosen = frame(setup, cx, move |window, cx| {
        TextMenu::choose_shown(&wanted, window, cx)
    });
    assert!(chosen, "no command {label} in {:?}", shown(cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_right_click_in_visual_offers_what_the_caret_allows(cx: &mut TestAppContext) {
    let setup = visual(cx, "A **word**.");
    right_click(&setup, cx);
    assert_eq!(
        shown(cx),
        [
            "[Cut]",
            "[Copy]",
            "Paste",
            "-",
            "Bold",
            "Italic",
            "Link",
            "-",
            "Select all"
        ]
    );
}

#[gpui_kit::test]
fn the_menu_of_visual_copies_and_cuts_the_selection(cx: &mut TestAppContext) {
    let setup = visual(cx, "A **word**.");
    focus_editor(&setup, cx);
    select_visual(&setup, "A word.", 2..6, cx);
    right_click(&setup, cx);
    assert_eq!(shown(cx)[..2], ["Cut", "Copy"]);
    choose_shown(&setup, "Copy", cx);
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "**word**"
    );
    right_click(&setup, cx);
    choose_shown(&setup, "Cut", cx);
    assert_eq!(editor_text(&setup, cx), "A .");
}

#[gpui_kit::test]
fn bold_in_the_menu_of_visual_marks_the_selection(cx: &mut TestAppContext) {
    let setup = visual(cx, "A word.");
    focus_editor(&setup, cx);
    select_visual(&setup, "A word.", 2..6, cx);
    right_click(&setup, cx);
    choose_shown(&setup, "Bold", cx);
    assert_eq!(editor_text(&setup, cx), "A **word**.");
}

#[gpui_kit::test]
fn select_all_in_the_menu_of_visual_selects_the_chapter(cx: &mut TestAppContext) {
    let setup = visual(cx, "First line.\n\nSecond line.");
    right_click(&setup, cx);
    choose_shown(&setup, "Select all", cx);
    right_click(&setup, cx);
    assert_eq!(shown(cx)[..2], ["Cut", "Copy"]);
}

#[gpui_kit::test]
fn a_read_only_chapter_offers_only_copy_and_select_all(cx: &mut TestAppContext) {
    let setup = visual(cx, "A word.");
    act(&setup, cx, |page, _, cx| {
        page.visual
            .input
            .update(cx, |input, cx| input.set_readonly(true, cx));
    });
    right_click(&setup, cx);
    assert_eq!(
        shown(cx),
        [
            "[Cut]",
            "[Copy]",
            "[Paste]",
            "-",
            "[Bold]",
            "[Italic]",
            "[Link]",
            "-",
            "Select all"
        ]
    );
}
