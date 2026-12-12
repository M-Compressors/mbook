//! The view of a chapter, in headless windows.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, ClickEvent, Context, Entity, IntoElement, Render, Role,
    TestAppContext, Window,
};

use super::*;
use crate::entities::figure::{FigureKind, FigureSource, ImageReference};
use crate::features::appearance::Appearance;
use crate::testing::{self, Fixture};

/// A window whose content is a view, with something drawn over the top of
/// it when `covered`, as a notification is.
struct Host {
    view: Entity<ChapterView>,
    covered: bool,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _};
        gpui_kit::div()
            .relative()
            .size_full()
            .child(self.view.clone())
            .when(self.covered, |host| {
                host.child(
                    gpui_kit::div()
                        .id("cover")
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(gpui_kit::px(120.0))
                        .occlude()
                        .test_support(),
                )
            })
    }
}

struct Started {
    _fixture: Fixture,
    window: AnyWindowHandle,
    host: Entity<Host>,
    view: Entity<ChapterView>,
}

/// A chapter of a heading and `paragraphs` paragraphs.
fn chapter(paragraphs: usize) -> String {
    let mut text = String::from("# Heading\n\n");
    for n in 1..=paragraphs {
        writeln!(text, "Paragraph {n} says something that takes room.\n").unwrap();
    }
    text
}

fn offset_of(text: &str, needle: &str) -> u32 {
    u32::try_from(text.find(needle).unwrap()).unwrap()
}

fn start(cx: &mut TestAppContext, width: f32, height: f32) -> Started {
    start_with(cx, width, height, ChapterView::new)
}

/// A window with a view that shows its text a page at a time.
fn start_paged(cx: &mut TestAppContext, width: f32, height: f32) -> Started {
    start_with(cx, width, height, ChapterView::paged)
}

fn start_with(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    build: fn(&mut Window, &mut Context<'_, ChapterView>) -> ChapterView,
) -> Started {
    let fixture = Fixture::new();
    cx.update(gpui_kit::init);
    fixture.install(cx);
    cx.update(|cx| {
        let appearance = cx.new(Appearance::new);
        Appearance::install(appearance, cx);
    });
    cx.run_until_parked();
    let (window, host) = testing::open(cx, width, height, |window, cx| Host {
        view: cx.new(|cx| build(window, cx)),
        covered: false,
    });
    let view = host.read_with(cx, |host, _| host.view.clone());
    Started {
        _fixture: fixture,
        window,
        host,
        view,
    }
}

/// Draws a few frames, letting the background and the next frame run.
fn settle(started: &Started, cx: &mut TestAppContext) {
    for _ in 0..6 {
        cx.run_until_parked();
        testing::frame(cx, started.window, |_, _| ());
    }
}

fn top(started: &Started, cx: &mut TestAppContext) -> u32 {
    started.view.read_with(cx, ChapterView::top_offset)
}

#[gpui_kit::test]
fn the_text_of_a_chapter_is_shown_at_each_width(cx: &mut TestAppContext) {
    for width in [320.0, 360.0, 390.0, 430.0, 768.0, 1280.0, 1920.0] {
        let started = start(cx, width, 600.0);
        started
            .view
            .update(cx, |view, cx| view.set_text(&chapter(3), cx));
        settle(&started, cx);
        let shown = started.view.read_with(cx, ChapterView::shown_text);
        assert!(shown.contains("Paragraph 2"), "{width}: {shown:?}");
    }
}

#[gpui_kit::test]
fn the_text_is_one_article_named_by_its_label(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_label("Chapter One", cx);
        view.set_text(&chapter(2), cx);
    });
    settle(&started, cx);
    testing::frame(cx, started.window, |window, _| {
        let article = window.find("chapter-text");
        assert_eq!(article.role(), Some(Role::Article));
        assert_eq!(article.label(), Some("Chapter One"));
    });
}

#[gpui_kit::test]
fn the_text_does_not_take_more_than_the_column(cx: &mut TestAppContext) {
    let started = start(cx, 1280.0, 600.0);
    started
        .view
        .update(cx, |view, cx| view.set_text(&chapter(2), cx));
    settle(&started, cx);
    testing::frame(cx, started.window, |window, _| {
        let width = window.find("chapter-text").bounds().size.width;
        assert!(width >= gpui_kit::px(1200.0), "{width:?}");
    });
}

#[gpui_kit::test]
fn the_requested_offset_within_a_block_is_restored(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(60);
    let blocks = blocks::block_offsets(&text);
    let target = offset_of(&text, "Paragraph 30 says");
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks, cx);
        view.reveal(target + 5, cx);
    });
    settle(&started, cx);
    assert_eq!(top(&started, cx), target + 5);
}

/// A chapter of 60 paragraphs with a footnote referenced in the first and
/// defined after the fifth.
fn noted_chapter() -> String {
    let mut text = chapter(60);
    text = text.replacen(
        "Paragraph 1 says something",
        "Paragraph 1[^n] says something",
        1,
    );
    let after_fifth = text.find("Paragraph 6 says").unwrap();
    text.insert_str(after_fifth, "[^n]: The note.\n\n");
    text
}

#[gpui_kit::test]
fn a_place_after_a_footnote_definition_is_restored_exactly(cx: &mut TestAppContext) {
    for given in [true, false] {
        let started = start(cx, 800.0, 400.0);
        let text = noted_chapter();
        let target = offset_of(&text, "Paragraph 30 says");
        started.view.update(cx, |view, cx| {
            if given {
                view.set_chapter(&text, blocks::block_offsets(&text), cx);
            } else {
                view.set_text(&text, cx);
            }
            view.reveal(target + 5, cx);
        });
        settle(&started, cx);
        assert_eq!(top(&started, cx), target + 5, "given blocks: {given}");
    }
}

#[gpui_kit::test]
fn a_scrolling_text_with_footnotes_ends_with_their_list(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = noted_chapter();
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
    });
    settle(&started, cx);
    let shown = started.view.read_with(cx, ChapterView::shown_text);
    let note = shown.find("The note.").unwrap();
    assert!(note > shown.find("Paragraph 60 says").unwrap(), "{shown:?}");
    // The room after the text would come before the list: there is none.
    assert!(!shown.contains('\u{2060}'));
}

#[gpui_kit::test]
fn the_place_asked_for_is_the_place_until_the_text_is_laid_out(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(60);
    started.view.update(cx, |view, cx| {
        view.set_text(&text, cx);
        view.reveal(1234, cx);
    });
    assert_eq!(top(&started, cx), 1234);
}

#[gpui_kit::test]
fn a_text_without_given_blocks_finds_them_on_the_background(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(60);
    let target = offset_of(&text, "Paragraph 40 says");
    started.view.update(cx, |view, cx| {
        view.set_text(&text, cx);
        view.reveal(target, cx);
    });
    settle(&started, cx);
    assert_eq!(top(&started, cx), target);
}

#[gpui_kit::test]
fn a_screen_forward_moves_the_text_and_a_screen_back_returns(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(60);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
    });
    settle(&started, cx);
    assert!(started.view.read_with(cx, ChapterView::at_start));

    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    settle(&started, cx);
    let moved = top(&started, cx);
    assert!(moved > 0, "{moved}");
    assert!(!started.view.read_with(cx, ChapterView::at_start));

    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Back, cx));
    settle(&started, cx);
    assert_eq!(top(&started, cx), 0);
}

#[gpui_kit::test]
fn a_screen_is_a_little_less_than_the_window(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(60);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
    });
    settle(&started, cx);
    let before = top(&started, cx);
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    settle(&started, cx);
    // About 15 lines of a window of 400 pixels at 29 pixels a line: the top
    // block has moved, but not past the whole chapter.
    let after = top(&started, cx);
    assert!(after > before && after < offset_of(&text, "Paragraph 30 says"));
}

#[gpui_kit::test]
fn the_end_of_a_chapter_is_the_end(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(30);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
    });
    settle(&started, cx);
    assert!(!started.view.read_with(cx, ChapterView::at_end));
    started.view.update(cx, ChapterView::reveal_end);
    settle(&started, cx);
    assert!(started.view.read_with(cx, ChapterView::at_end));
}

#[gpui_kit::test]
fn a_chapter_that_fits_the_window_is_at_its_start_and_its_end(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started
        .view
        .update(cx, |view, cx| view.set_text("Short.\n", cx));
    settle(&started, cx);
    assert!(started.view.read_with(cx, ChapterView::at_start));
    assert!(started.view.read_with(cx, ChapterView::at_end));
}

#[gpui_kit::test]
fn a_text_that_is_waiting_for_its_place_is_not_at_its_end(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    started.view.update(cx, |view, cx| {
        view.set_text("Short.\n", cx);
        view.reveal(0, cx);
    });
    assert!(!started.view.read_with(cx, ChapterView::at_end));
}

#[gpui_kit::test]
fn a_new_text_starts_at_the_top(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(60);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
        view.reveal(offset_of(&text, "Paragraph 30 says"), cx);
    });
    settle(&started, cx);
    let other = chapter(50);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&other, blocks::block_offsets(&other), cx);
        view.reveal_start(cx);
    });
    settle(&started, cx);
    assert_eq!(top(&started, cx), 0);
}

#[gpui_kit::test]
fn the_list_has_one_item_for_each_block_the_book_found(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text =
        "# T\n\nOne.\n\n- a\n- b\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n```\ncode\n```\n\n> quote\n";
    let blocks = blocks::block_offsets(text);
    started
        .view
        .update(cx, |view, cx| view.set_chapter(text, blocks.clone(), cx));
    settle(&started, cx);
    let items = started.view.read_with(cx, ChapterView::item_count);
    assert_eq!(items, blocks.len(), "the Kit and mbook agree on the blocks");
}

fn picture_resolver(
    state: impl Fn() -> Option<PictureState> + Send + Sync + 'static,
) -> PictureResolver {
    Arc::new(move |_, _, _, _, _| state())
}

const WITH_PICTURE: &str = "Before.\n\n![A grey cat](cat.avif)\n\nAfter.\n";

#[gpui_kit::test]
fn a_picture_that_is_not_ready_holds_its_place_at_its_size(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((1600, 800)))),
            cx,
        );
        view.set_text(WITH_PICTURE, cx);
    });
    settle(&started, cx);
    let sizes = started
        .view
        .read_with(cx, |view, _| view.placeholder_sizes());
    // The window width minus its two 32-pixel margins, with the picture at half that height.
    assert_eq!(sizes, vec![(720, 360)]);
}

#[gpui_kit::test]
fn a_square_picture_taller_than_the_page_stays_on_one_page(cx: &mut TestAppContext) {
    let started = start_paged(cx, 1000.0, 400.0);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((1024, 1024)))),
            cx,
        );
        view.set_text(WITH_PICTURE, cx);
    });
    settle(&started, cx);
    started.view.read_with(cx, |view, _| {
        let paging = view.paging.as_ref().unwrap();
        assert!(paging.heights[1] <= 400.0, "{:?}", paging.heights);
        assert!(paging.pages.iter().all(|page| page.offset == 0.0));
    });
}

#[gpui_kit::test]
fn a_picture_on_the_last_page_stays_inside_the_visible_page(cx: &mut TestAppContext) {
    let started = start_paged(cx, 1000.0, 400.0);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((1024, 1024)))),
            cx,
        );
        view.set_text("Before.\n\nMore.\n\n![A grey cat](cat.avif)\n", cx);
    });
    settle(&started, cx);
    started.view.update(cx, ChapterView::reveal_end);
    settle(&started, cx);
    started.view.read_with(cx, |view, cx| {
        let paging = view.paging.as_ref().unwrap();
        let page = paging.pages[paging.page];
        assert_eq!(page.item, 2, "{:?}", paging.pages);
        let list = view.state.read(cx).list_state();
        let picture = list.bounds_for_item(2).unwrap();
        let origin = list.viewport_bounds().top();
        assert!(
            picture.bottom() <= origin + px(page.extent),
            "{picture:?}, {page:?}"
        );
    });
}

#[gpui_kit::test]
fn adjacent_full_page_pictures_are_shown_on_separate_pages(cx: &mut TestAppContext) {
    let started = start_paged(cx, 1000.0, 400.0);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((1024, 1024)))),
            cx,
        );
        view.set_text(
            "# Chapter\n\nBefore the pictures.\n\n![First](first.avif)\n\n![Second](second.avif)\n",
            cx,
        );
    });
    settle(&started, cx);
    for picture in [2, 3] {
        started
            .view
            .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
        settle(&started, cx);
        started.view.read_with(cx, |view, cx| {
            let list = view.state.read(cx).list_state();
            assert_eq!(
                list.logical_scroll_top(),
                ListOffset {
                    item_ix: picture,
                    offset_in_item: px(0.0)
                },
            );
            let image_block = list.bounds_for_item(picture).unwrap();
            assert!(image_block.bottom() <= list.viewport_bounds().bottom());
        });
    }
}

#[gpui_kit::test]
fn a_ready_picture_is_drawn_without_a_placeholder(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    let image = crate::entities::picture::Bitmap::from_rgba(4, 2, vec![255; 32])
        .unwrap()
        .into_render_image();
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(move || Some(PictureState::Ready(Arc::clone(&image)))),
            cx,
        );
        view.set_text(WITH_PICTURE, cx);
    });
    settle(&started, cx);
    assert_eq!(
        started
            .view
            .read_with(cx, |view, _| view.placeholder_sizes()),
        Vec::new()
    );
}

#[gpui_kit::test]
fn a_picture_that_cannot_be_shown_is_replaced_by_its_alternative_text(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_pictures(picture_resolver(|| Some(PictureState::Failed)), cx);
        view.set_text(WITH_PICTURE, cx);
    });
    settle(&started, cx);
    let shown = started.view.read_with(cx, ChapterView::shown_text);
    assert!(shown.contains("A grey cat"), "{shown:?}");
    assert!(shown.contains("Before.") && shown.contains("After."));
}

#[gpui_kit::test]
fn a_picture_that_failed_keeps_the_place_of_the_reader(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let mut text = String::from("![A grey cat](cat.avif)\n\n");
    text.push_str(&chapter(60));
    let target = offset_of(&text, "Paragraph 30 says");
    started.view.update(cx, |view, cx| {
        view.set_pictures(picture_resolver(|| Some(PictureState::Failed)), cx);
        view.set_text(&text, cx);
        view.reveal(target, cx);
    });
    settle(&started, cx);
    assert_eq!(top(&started, cx), target);
}

#[gpui_kit::test]
fn a_picture_the_owner_does_not_know_is_not_fetched(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_pictures(picture_resolver(|| None), cx);
        view.set_text("![remote](https://example.org/x.png)\n", cx);
    });
    settle(&started, cx);
    assert_eq!(
        started
            .view
            .read_with(cx, |view, _| view.placeholder_sizes()),
        Vec::new()
    );
}

#[gpui_kit::test]
fn a_change_of_the_appearance_restyles_the_text_at_once(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let text = chapter(60);
    let target = offset_of(&text, "Paragraph 30 says");
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
        view.reveal(target, cx);
    });
    settle(&started, cx);
    cx.update(|cx| {
        Appearance::global(cx).update(cx, |appearance, cx| {
            appearance.update(|settings| settings.text_size = 28.0, cx);
        });
    });
    settle(&started, cx);
    // The reader is still at the block it was at.
    assert_eq!(top(&started, cx), target);
}

#[test]
fn a_main_click_a_key_and_a_tap_follow_a_link_and_a_long_press_does_not() {
    use gpui_kit::{KeyboardClickEvent, TouchClickEvent};
    assert!(followed(&ClickEvent::Keyboard(
        KeyboardClickEvent::default()
    )));
    let touch = |long_press| {
        ClickEvent::Touch(TouchClickEvent {
            position: gpui_kit::Point::default(),
            tap_count: 1,
            long_press,
        })
    };
    assert!(followed(&touch(false)));
    assert!(!followed(&touch(true)));
}

/// A chapter of a heading and `paragraphs` paragraphs of several lines each.
fn long_chapter(paragraphs: usize) -> String {
    let mut text = String::from("# Heading\n\n");
    for n in 1..=paragraphs {
        write!(text, "Paragraph {n} begins.").unwrap();
        for _ in 0..12 {
            text.push_str(" It goes on with words enough to fill a line of the column and more.");
        }
        text.push_str("\n\n");
    }
    text
}

fn page_number(started: &Started, cx: &mut TestAppContext) -> (usize, usize) {
    started
        .view
        .read_with(cx, |view, _| view.page_number())
        .unwrap()
}

/// Shows `text` a page at a time in a window of 800 by 400 pixels.
fn paged_with(cx: &mut TestAppContext, text: &str) -> Started {
    let started = start_paged(cx, 800.0, 400.0);
    started.view.update(cx, |view, cx| {
        view.set_chapter(text, blocks::block_offsets(text), cx);
    });
    settle(&started, cx);
    started
}

#[gpui_kit::test]
fn a_paragraph_is_as_high_as_its_lines_and_the_reading_gap(cx: &mut TestAppContext) {
    // What the pages are divided by: a line of 20 pixels at 1.6 is 32 pixels
    // high, and a paragraph that another follows has 0.7 em under it.
    let started = paged_with(cx, "One line.\n\nAnother.\n");
    let heights = started
        .view
        .read_with(cx, |view, _| view.paging.as_ref().unwrap().heights.clone());
    assert_eq!(heights, vec![32.0 + 14.0, 32.0]);
}

#[gpui_kit::test]
fn a_long_chapter_is_divided_into_pages(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    let (page, count) = page_number(&started, cx);
    assert_eq!(page, 1);
    assert!(count > 3, "{count}");
    assert!(started.view.read_with(cx, ChapterView::at_start));
    assert!(!started.view.read_with(cx, ChapterView::at_end));
}

#[gpui_kit::test]
fn a_page_ends_between_two_lines_of_a_paragraph(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    started.view.read_with(cx, |view, _| {
        let paging = view.paging.as_ref().unwrap();
        let divided: Vec<_> = paging
            .pages
            .iter()
            .filter(|page| page.offset > 0.0)
            .collect();
        assert!(!divided.is_empty(), "no paragraph runs over a page");
        for page in &paging.pages {
            assert!(page.extent <= 400.0, "{page:?}");
        }
        for page in divided {
            let lines = page.offset / 32.0;
            assert!((lines - lines.round()).abs() < 0.01, "{page:?}");
        }
    });
}

#[gpui_kit::test]
fn the_list_of_the_kit_starts_where_the_page_starts(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    settle(&started, cx);
    let (page, top) = started.view.read_with(cx, |view, cx| {
        let paging = view.paging.as_ref().unwrap();
        (
            paging.pages[paging.page],
            view.state.read(cx).list_state().logical_scroll_top(),
        )
    });
    assert_eq!(top.item_ix, page.item);
    assert!((top.offset_in_item.as_f32() - page.offset).abs() < 0.01);
}

#[gpui_kit::test]
fn a_page_is_turned_forward_and_back(cx: &mut TestAppContext) {
    let text = long_chapter(12);
    let started = paged_with(cx, &text);
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    settle(&started, cx);
    assert_eq!(page_number(&started, cx).0, 2);
    let second = top(&started, cx);
    assert!(second > 0);
    assert!(!started.view.read_with(cx, ChapterView::at_start));

    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Back, cx));
    settle(&started, cx);
    assert_eq!(page_number(&started, cx).0, 1);
    assert_eq!(top(&started, cx), 0);
}

#[gpui_kit::test]
fn the_first_page_has_none_before_it_and_the_last_none_after_it(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Back, cx));
    assert_eq!(page_number(&started, cx).0, 1);

    started.view.update(cx, ChapterView::reveal_end);
    settle(&started, cx);
    let (page, count) = page_number(&started, cx);
    assert_eq!(page, count);
    assert!(started.view.read_with(cx, ChapterView::at_end));
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    assert_eq!(page_number(&started, cx).0, count);
}

#[gpui_kit::test]
fn a_place_is_shown_on_its_page_and_kept_as_the_first_line_of_it(cx: &mut TestAppContext) {
    let text = long_chapter(12);
    let started = paged_with(cx, &text);
    for page in 1..=page_number(&started, cx).1 {
        assert_eq!(page_number(&started, cx).0, page);
        // The place that is kept leads back to the page it was kept on.
        let kept = top(&started, cx);
        started.view.update(cx, |view, cx| view.reveal(kept, cx));
        settle(&started, cx);
        assert_eq!(page_number(&started, cx).0, page, "the place {kept}");
        started
            .view
            .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
        settle(&started, cx);
    }
}

#[gpui_kit::test]
fn a_block_is_shown_on_the_page_that_holds_it(cx: &mut TestAppContext) {
    let text = long_chapter(12);
    let started = paged_with(cx, &text);
    let target = offset_of(&text, "Paragraph 9 begins");
    started.view.update(cx, |view, cx| view.reveal(target, cx));
    settle(&started, cx);
    let (page, count) = page_number(&started, cx);
    assert!(page > 1 && page <= count, "{page} of {count}");
    let place = top(&started, cx);
    assert!(place <= target, "{place} is after {target}");
}

#[gpui_kit::test]
fn a_paged_text_is_not_shown_before_it_has_its_pages(cx: &mut TestAppContext) {
    let started = start_paged(cx, 800.0, 400.0);
    started
        .view
        .update(cx, |view, cx| view.set_text(&long_chapter(12), cx));
    assert_eq!(
        started.view.read_with(cx, |view, _| view.page_number()),
        None
    );
    assert!(!started.view.read_with(cx, ChapterView::at_end));
    settle(&started, cx);
    assert_eq!(page_number(&started, cx).0, 1);
}

#[gpui_kit::test]
fn a_short_paged_text_is_one_page(cx: &mut TestAppContext) {
    let started = paged_with(cx, "Short.\n");
    assert_eq!(page_number(&started, cx), (1, 1));
    assert!(started.view.read_with(cx, ChapterView::at_start));
    assert!(started.view.read_with(cx, ChapterView::at_end));
}

#[gpui_kit::test]
fn an_empty_paged_text_is_one_page(cx: &mut TestAppContext) {
    let started = paged_with(cx, "");
    assert_eq!(page_number(&started, cx), (1, 1));
}

#[gpui_kit::test]
fn a_scrolled_text_has_no_pages(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    started
        .view
        .update(cx, |view, cx| view.set_text(&chapter(60), cx));
    settle(&started, cx);
    assert_eq!(
        started.view.read_with(cx, |view, _| view.page_number()),
        None
    );
}

#[gpui_kit::test]
fn a_larger_text_makes_more_pages_and_keeps_the_place(cx: &mut TestAppContext) {
    let text = long_chapter(12);
    let started = paged_with(cx, &text);
    let target = offset_of(&text, "Paragraph 7 begins");
    started.view.update(cx, |view, cx| view.reveal(target, cx));
    settle(&started, cx);
    let (_, before) = page_number(&started, cx);
    cx.update(|cx| {
        Appearance::global(cx).update(cx, |appearance, cx| {
            appearance.update(|settings| settings.text_size = 28.0, cx);
        });
    });
    settle(&started, cx);
    let (_, after) = page_number(&started, cx);
    assert!(after > before, "{after} pages after {before}");
    // The page still shows the paragraph it showed.
    let place = top(&started, cx);
    let next = offset_of(&text, "Paragraph 8 begins");
    assert!(place <= target && target < next, "{place}");
    assert!(place >= offset_of(&text, "Paragraph 6 begins"), "{place}");
}

#[gpui_kit::test]
fn a_shorter_window_recalculates_pages_around_the_reading_place(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(40));
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    settle(&started, cx);
    let before = top(&started, cx);
    let (_, total) = page_number(&started, cx);
    cx.simulate_window_resize(
        started.window,
        gpui_kit::size(gpui_kit::px(800.0), gpui_kit::px(300.0)),
    );
    settle(&started, cx);
    assert!(page_number(&started, cx).1 > total);
    assert!(top(&started, cx) <= before);
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    assert!(top(&started, cx) > before);
}

#[gpui_kit::test]
fn a_new_paged_text_starts_at_its_first_page(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    started.view.update(cx, ChapterView::reveal_end);
    settle(&started, cx);
    let other = long_chapter(8);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&other, blocks::block_offsets(&other), cx);
    });
    settle(&started, cx);
    assert_eq!(page_number(&started, cx).0, 1);
    assert_eq!(top(&started, cx), 0);
}

/// What the view emitted, collected.
fn events(started: &Started, cx: &mut TestAppContext) -> Arc<Mutex<Vec<ChapterViewEvent>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    cx.update(|cx| {
        cx.subscribe(&started.view, move |_, event, _| {
            sink.lock().unwrap().push(*event);
        })
        .detach();
    });
    seen
}

fn turns(events: &Arc<Mutex<Vec<ChapterViewEvent>>>) -> Vec<Direction> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            ChapterViewEvent::Turn(direction) => Some(*direction),
            ChapterViewEvent::Moved => None,
        })
        .collect()
}

#[gpui_kit::test]
fn the_wheel_scrolls_the_preview_without_turning_a_page(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    started.view.update(cx, |view, cx| {
        view.set_text(&long_chapter(12), cx);
    });
    settle(&started, cx);
    let seen = events(&started, cx);
    cx.update_window(started.window, |_, window, cx| {
        window.scroll(
            "chapter-text",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-120.0))),
            cx,
        );
    })
    .unwrap();
    settle(&started, cx);
    assert!(top(&started, cx) > 0);
    assert_eq!(turns(&seen), Vec::<Direction>::new());
}

/// Scrolls the text by `x` and `y` pixels in one event.
fn swipe(started: &Started, x: f32, y: f32, cx: &mut TestAppContext) {
    cx.update_window(started.window, |_, window, cx| {
        window.scroll(
            "chapter-text",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(x), gpui_kit::px(y))),
            cx,
        );
    })
    .unwrap();
    settle(started, cx);
}

#[gpui_kit::test]
fn a_swipe_over_what_covers_the_text_turns_no_page(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    started.host.update(cx, |host, cx| {
        host.covered = true;
        cx.notify();
    });
    settle(&started, cx);
    let seen = events(&started, cx);

    cx.update_window(started.window, |_, window, cx| {
        window.scroll(
            "cover",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(-120.0), gpui_kit::px(0.0))),
            cx,
        );
    })
    .unwrap();
    settle(&started, cx);

    assert_eq!(turns(&seen), Vec::<Direction>::new());
}

#[gpui_kit::test]
fn a_sideways_swipe_turns_a_page(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    let seen = events(&started, cx);

    swipe(&started, 120.0, 0.0, cx);

    assert_eq!(turns(&seen), vec![Direction::Back]);
}

#[gpui_kit::test]
fn the_wheel_over_a_paged_text_asks_for_a_page_and_scrolls_nothing(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    let seen = events(&started, cx);
    cx.update_window(started.window, |_, window, cx| {
        window.scroll(
            "chapter-text",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-120.0))),
            cx,
        );
    })
    .unwrap();
    settle(&started, cx);
    assert_eq!(turns(&seen), vec![Direction::Forward]);
    // The owner turns the page; the list of the Kit has not moved.
    assert_eq!(page_number(&started, cx).0, 1);
    let at = started.view.read_with(cx, |view, cx| {
        view.state.read(cx).list_state().logical_scroll_top()
    });
    assert_eq!(at.item_ix, 0);
    assert!(at.offset_in_item.as_f32().abs() < 0.01);
}

#[gpui_kit::test]
fn a_click_beside_a_paged_text_asks_for_a_page(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    let seen = events(&started, cx);
    cx.update_window(started.window, |_, window, cx| {
        // The column has margins of 32 pixels.
        for x in [780.0, 20.0] {
            let at = gpui_kit::point(gpui_kit::px(x), gpui_kit::px(200.0));
            window.pointer_down(at, gpui_kit::MouseButton::Left, cx);
            window.pointer_up(at, gpui_kit::MouseButton::Left, cx);
        }
    })
    .unwrap();
    assert_eq!(turns(&seen), vec![Direction::Forward, Direction::Back]);
}

/// Allows motion and turns pages with it.
fn with_page_motion(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_reduce_motion(false);
        Appearance::global(cx).update(cx, |appearance, cx| {
            appearance.update(
                |settings| settings.reading.page_turn = crate::entities::catalogue::PageTurn::Slide,
                cx,
            );
        });
    });
}

/// Where the list of a view of a text starts.
fn list_top(state: &Entity<TextViewState>, cx: &mut TestAppContext) -> (usize, f32) {
    state.read_with(cx, |state, _| {
        let top = state.list_state().logical_scroll_top();
        (top.item_ix, top.offset_in_item.as_f32())
    })
}

/// The ghost of a paged view.
fn ghost_of(started: &Started, cx: &mut TestAppContext) -> Entity<TextViewState> {
    started.view.read_with(cx, |view, _| {
        view.ghost
            .as_ref()
            .map(|ghost| ghost.state.clone())
            .unwrap()
    })
}

/// Draws frames until the ghost has laid its text out.
fn warm_ghost(started: &Started, cx: &mut TestAppContext) {
    for _ in 0..WARM_FRAMES {
        cx.run_until_parked();
        testing::frame(cx, started.window, |_, _| ());
    }
    assert!(
        started
            .view
            .read_with(cx, |view, _| view.ghost.as_ref().unwrap().ready)
    );
}

fn turn_of(started: &Started, cx: &mut TestAppContext) -> Option<Way> {
    started.view.read_with(cx, |view, _| {
        view.paging.as_ref().unwrap().turn.map(|turn| turn.way)
    })
}

#[gpui_kit::test]
fn a_turned_page_is_drawn_by_the_ghost_while_it_leaves(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    with_page_motion(cx);
    warm_ghost(&started, cx);
    let first = list_top(
        &started.view.read_with(cx, |view, _| view.state.clone()),
        cx,
    );
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    testing::frame(cx, started.window, |_, _| ());
    // The view shows the next page at once; the ghost, the page it left.
    assert_eq!(page_number(&started, cx).0, 2);
    assert_eq!(turn_of(&started, cx), Some(Way::Turn(Direction::Forward)));
    assert_eq!(list_top(&ghost_of(&started, cx), cx), first);
    assert_ne!(
        list_top(
            &started.view.read_with(cx, |view, _| view.state.clone()),
            cx
        ),
        first
    );
    // Part way, the ghost is still drawn, lifted and casting its shadow.
    cx.executor().advance_clock(turn::TURN / 3);
    testing::frame(cx, started.window, |_, _| ());
    assert_eq!(turn_of(&started, cx), Some(Way::Turn(Direction::Forward)));
    cx.executor().advance_clock(turn::TURN * 2);
    testing::frame(cx, started.window, |_, _| ());
    testing::frame(cx, started.window, |_, _| ());
    assert_eq!(turn_of(&started, cx), None);
}

#[gpui_kit::test]
fn a_page_turned_back_leaves_the_page_it_was_turned_from(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    with_page_motion(cx);
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    // Before the ghost is ready, the page is turned at once.
    assert_eq!(turn_of(&started, cx), None);
    warm_ghost(&started, cx);
    let second = list_top(
        &started.view.read_with(cx, |view, _| view.state.clone()),
        cx,
    );
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Back, cx));
    testing::frame(cx, started.window, |_, _| ());
    assert_eq!(page_number(&started, cx).0, 1);
    assert_eq!(turn_of(&started, cx), Some(Way::Turn(Direction::Back)));
    assert_eq!(list_top(&ghost_of(&started, cx), cx), second);
}

#[gpui_kit::test]
fn the_page_of_the_chapter_before_leaves_when_the_next_one_is_shown(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    with_page_motion(cx);
    warm_ghost(&started, cx);
    let fed = started.view.read_with(cx, |view, _| view.fed);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&long_chapter(6), Vec::new(), cx);
    });
    settle(&started, cx);
    let turn = turn_of(&started, cx);
    // The ghost keeps the text before, until the new one is shown.
    let (held, now) = started
        .view
        .read_with(cx, |view, _| (view.ghost.as_ref().unwrap().fed, view.fed));
    assert_ne!(now, fed);
    assert_eq!(turn, Some(Way::Turn(Direction::Forward)));
    assert_eq!(held, Some(fed));
}

#[gpui_kit::test]
fn without_motion_a_page_is_turned_at_once(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    with_page_motion(cx);
    warm_ghost(&started, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    started
        .view
        .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
    testing::frame(cx, started.window, |_, _| ());
    assert_eq!(turn_of(&started, cx), None);
    assert_eq!(page_number(&started, cx).0, 2);
}

/// The sources of a formula and of a diagram, by the destinations a text
/// shows them with.
fn figure_sources(formula: &str, diagram: &str) -> FigureSources {
    let figure = |kind, source: &str| FigureSource {
        kind,
        source: source.into(),
    };
    FigureSources {
        by_destination: HashMap::from([
            (
                "math/e.tex".to_owned(),
                figure(FigureKind::Formula, formula),
            ),
            (
                "dia/way.mmd".to_owned(),
                figure(FigureKind::Diagram, diagram),
            ),
        ]),
        by_reference: HashMap::from([(
            "way".to_owned(),
            ImageReference {
                destination: "dia/way.mmd".to_owned(),
                title: Some("The route through the station".to_owned()),
            },
        )]),
    }
}

const FLOW: &str = "flowchart TD\n  A[Start] --> B[Middle]\n  B --> C[End]";
const WITH_FIGURES: &str = "Before.\n\n![The way](dia/way.mmd)\n\nMass is ![Energy](math/e.tex) here.\n\n![The energy](math/e.tex)\n\nAfter.\n";

/// The figures that are drawn as pictures, by their names.
fn drawn_figures(started: &Started, cx: &mut TestAppContext) -> Vec<(String, f32, f32)> {
    testing::frame(cx, started.window, |window, _| {
        window
            .find_all_by_role(Role::Image)
            .iter()
            .map(|image| {
                let size = image.bounds().size;
                (
                    image.label().unwrap_or_default().to_owned(),
                    size.width.as_f32(),
                    size.height.as_f32(),
                )
            })
            .collect()
    })
}

#[gpui_kit::test]
fn a_diagram_and_a_formula_alone_in_a_paragraph_are_drawn_as_blocks(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 900.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("E = mc^2", FLOW), cx);
        view.set_text(WITH_FIGURES, cx);
    });
    settle(&started, cx);
    let drawn = drawn_figures(&started, cx);
    let names: Vec<&str> = drawn.iter().map(|figure| figure.0.as_str()).collect();
    assert_eq!(names, ["The way", "The energy"]);
    for (name, width, height) in &drawn {
        // Each takes the whole column and is as high as its drawing.
        assert!((*width - 720.0).abs() < 1.0, "{name}: {width}");
        assert!(*height > 10.0, "{name}: {height}");
    }
    assert!(
        drawn[0].2 > drawn[1].2,
        "a diagram is taller than a formula"
    );
}

#[gpui_kit::test]
fn the_text_around_a_figure_is_shown_with_its_alternative_text(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 900.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("E = mc^2", FLOW), cx);
        view.set_text(WITH_FIGURES, cx);
    });
    settle(&started, cx);
    let shown = started.view.read_with(cx, ChapterView::shown_text);
    for words in ["Before.", "Mass is", "Energy", "here.", "After."] {
        assert!(shown.contains(words), "{words}: {shown:?}");
    }
    assert!(!shown.contains("math/e.tex"), "{shown:?}");
}

#[gpui_kit::test]
fn a_figure_in_a_line_does_not_make_a_block_of_its_own(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("x", FLOW), cx);
        view.set_text("Let ![x](math/e.tex) be a number.\n", cx);
    });
    settle(&started, cx);
    assert_eq!(drawn_figures(&started, cx), Vec::new());
    assert_eq!(started.view.read_with(cx, ChapterView::item_count), 1);
}

#[gpui_kit::test]
fn a_figure_shown_through_a_definition_is_drawn(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 900.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("x", FLOW), cx);
        view.set_text(
            "![The way][way]\n\n[way]: dia/way.mmd \"The route through the station\"\n",
            cx,
        );
    });
    settle(&started, cx);
    let drawn = drawn_figures(&started, cx);
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].0, "The way");
    let shown = started.view.read_with(cx, ChapterView::shown_text);
    assert!(shown.contains("The route through the station"));
}

#[gpui_kit::test]
fn a_click_on_a_diagram_does_not_follow_a_mermaid_link(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    let followed = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&followed);
    let source = format!("{FLOW}\n  click A \"https://example.com/diagram\"");
    started.view.update(cx, |view, cx| {
        view.on_link(move |url, _, _| seen.lock().unwrap().push(url.to_owned()));
        view.set_figures(figure_sources("x", &source), cx);
        view.set_text("![The way](dia/way.mmd)\n", cx);
    });
    settle(&started, cx);
    testing::frame(cx, started.window, |window, cx| {
        let image = window.find_by_label("The way");
        assert_eq!(image.role(), Some(Role::Image));
        let at = image.bounds().center();
        window.pointer_down(at, gpui_kit::MouseButton::Left, cx);
        window.pointer_up(at, gpui_kit::MouseButton::Left, cx);
    });
    assert_eq!(*followed.lock().unwrap(), Vec::<String>::new());
}

#[gpui_kit::test]
fn a_figure_that_cannot_be_drawn_shows_its_alternative_text(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources(r"\frac{", "no diagram at all"), cx);
        view.set_text(WITH_FIGURES, cx);
    });
    settle(&started, cx);
    assert_eq!(drawn_figures(&started, cx), Vec::new());
    let shown = started.view.read_with(cx, ChapterView::shown_text);
    assert!(
        shown.contains("The way") && shown.contains("Energy"),
        "{shown:?}"
    );
}

#[gpui_kit::test]
fn a_text_waits_for_its_figures_and_a_text_without_them_does_not(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("x", FLOW), cx);
        view.set_text(WITH_FIGURES, cx);
        assert!(view.held, "the figures are not drawn yet");
    });
    settle(&started, cx);
    started.view.update(cx, |view, cx| {
        assert!(!view.held);
        // The same figures are drawn already: the next text is not kept.
        view.set_text("Only ![x](math/e.tex).\n", cx);
        assert!(!view.held);
        view.set_figures(FigureSources::default(), cx);
        view.set_text("No figures.\n", cx);
        assert!(!view.held);
    });
}

#[gpui_kit::test]
fn figures_named_after_the_text_are_drawn_into_it(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 900.0);
    started
        .view
        .update(cx, |view, cx| view.set_text(WITH_FIGURES, cx));
    settle(&started, cx);
    assert_eq!(drawn_figures(&started, cx), Vec::new());
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("E = mc^2", FLOW), cx);
    });
    settle(&started, cx);
    assert_eq!(drawn_figures(&started, cx).len(), 2);
    // Taking them away gives the pictures back to the Kit.
    started.view.update(cx, |view, cx| {
        view.set_figures(FigureSources::default(), cx);
    });
    settle(&started, cx);
    assert_eq!(drawn_figures(&started, cx), Vec::new());
}

#[gpui_kit::test]
fn figures_that_arrive_keep_the_place_of_the_reader(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 400.0);
    let mut text = String::from("![The way](dia/way.mmd)\n\n");
    text.push_str(&chapter(60));
    let target = offset_of(&text, "Paragraph 30 says");
    started.view.update(cx, |view, cx| {
        view.set_text(&text, cx);
        view.reveal(target, cx);
    });
    settle(&started, cx);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("x", FLOW), cx);
    });
    settle(&started, cx);
    assert_eq!(top(&started, cx), target);
}

#[gpui_kit::test]
fn a_page_tone_draws_the_figures_again(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 900.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("E = mc^2", FLOW), cx);
        view.set_text(WITH_FIGURES, cx);
    });
    settle(&started, cx);
    let before = started.view.read_with(cx, |view, _| view.drawn_in);
    assert!(before.is_some());
    cx.update(|cx| {
        Appearance::global(cx).update(cx, |appearance, cx| {
            appearance.update(
                |settings| {
                    settings.page_tone = Some(crate::shared::theme::PageTone::Night);
                },
                cx,
            );
        });
    });
    settle(&started, cx);
    let after = started.view.read_with(cx, |view, _| view.drawn_in);
    assert_eq!(
        after,
        Some(Palette::from(crate::shared::theme::PageTone::Night))
    );
    assert_ne!(before, after);
    assert_eq!(drawn_figures(&started, cx).len(), 2);
}

#[gpui_kit::test]
fn a_tall_diagram_stays_on_one_page(cx: &mut TestAppContext) {
    let started = start_paged(cx, 1000.0, 400.0);
    let tall =
        "flowchart TD\n  A --> B\n  B --> C\n  C --> D\n  D --> E\n  E --> F\n  F --> G\n  G --> H";
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("x", tall), cx);
        view.set_text("Before.\n\n![The way](dia/way.mmd)\n\nAfter.\n", cx);
    });
    settle(&started, cx);
    started.view.read_with(cx, |view, _| {
        let paging = view.paging.as_ref().unwrap();
        assert_eq!(paging.heights.len(), 3, "{:?}", paging.heights);
        assert!(paging.heights[1] <= 400.0, "{:?}", paging.heights);
        assert!(paging.pages.iter().all(|page| page.offset == 0.0));
    });
}

#[gpui_kit::test]
fn a_paged_text_with_figures_is_divided_into_pages(cx: &mut TestAppContext) {
    let mut text = String::from("![The way](dia/way.mmd)\n\n");
    text.push_str(&long_chapter(40));
    let started = start_paged(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("x", FLOW), cx);
        view.set_text(&text, cx);
    });
    settle(&started, cx);
    let (page, pages) = page_number(&started, cx);
    assert_eq!(page, 1);
    assert!(pages > 1, "{pages}");
}

#[gpui_kit::test]
fn a_large_mixed_script_chapter_reaches_its_final_passage(cx: &mut TestAppContext) {
    let started = start(cx, 320.0, 640.0);
    let text = format!(
        "# Глава\n\n{}Последняя строка. API и ₽.\n",
        "В саду ещё темно, и Анна находит _ёжика_. За́мок на воротах закрыт.\n\n".repeat(3_050)
    );
    let blocks = blocks::block_offsets(&text);
    let final_offset = offset_of(&text, "Последняя строка.");
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks, cx);
        view.reveal(final_offset, cx);
    });
    settle(&started, cx);
    started.view.update(cx, ChapterView::reveal_end);
    settle(&started, cx);
    assert!(top(&started, cx) > final_offset - 1024);
}

// Pictures and figures that open larger

/// What the view asked to enlarge, in order.
type Asked = Arc<Mutex<Vec<Enlarged>>>;

fn ask_to_enlarge(started: &Started, cx: &mut TestAppContext) -> Asked {
    let asked = Asked::default();
    let log = Arc::clone(&asked);
    started.view.update(cx, |view, _| {
        view.on_enlarge(move |enlarged, _, _| log.lock().unwrap().push(enlarged));
    });
    asked
}

/// Clicks the element an image of the text is reported by.
fn click_image(started: &Started, label: &str, cx: &mut TestAppContext) {
    let label = label.to_owned();
    testing::frame(cx, started.window, move |window, cx| {
        let image = window.find_by_label(&label);
        let id = image.path().last().unwrap().clone();
        window.click(id, cx);
    });
    settle(started, cx);
}

#[gpui_kit::test]
fn clicking_a_picture_alone_in_a_paragraph_asks_to_enlarge_it(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    let asked = ask_to_enlarge(&started, cx);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((400, 200)))),
            cx,
        );
        view.set_text(WITH_PICTURE, cx);
    });
    settle(&started, cx);
    click_image(&started, "A grey cat", cx);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert!(matches!(
        &asked[0],
        Enlarged::Picture { destination, alt }
            if destination == "cat.avif" && alt.as_ref() == "A grey cat"
    ));
}

#[gpui_kit::test]
fn a_picture_that_opens_larger_takes_the_room_the_kit_gives_it(cx: &mut TestAppContext) {
    let heights = |enlarge: bool, cx: &mut TestAppContext| {
        let started = start_paged(cx, 800.0, 600.0);
        if enlarge {
            ask_to_enlarge(&started, cx);
        }
        started.view.update(cx, |view, cx| {
            view.set_pictures(
                picture_resolver(|| Some(PictureState::Pending((1600, 800)))),
                cx,
            );
            view.set_text(WITH_PICTURE, cx);
        });
        settle(&started, cx);
        let sizes = started
            .view
            .read_with(cx, |view, _| view.placeholder_sizes());
        let heights = started
            .view
            .read_with(cx, |view, _| view.paging.as_ref().unwrap().heights.clone());
        (sizes, heights)
    };
    let (kit_sizes, kit) = heights(false, cx);
    let (sizes, ours) = heights(true, cx);
    assert_eq!(sizes, kit_sizes);
    assert_eq!(kit.len(), ours.len());
    // The picture is not the last block, so both have the gap under it.
    assert!((kit[1] - ours[1]).abs() < 1.0, "{kit:?} {ours:?}");
}

#[gpui_kit::test]
fn a_picture_in_a_line_of_text_stays_with_the_kit(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    let asked = ask_to_enlarge(&started, cx);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((40, 20)))),
            cx,
        );
        view.set_text("A cat ![A grey cat](cat.avif) sleeps.\n", cx);
    });
    settle(&started, cx);
    let ours = testing::frame(cx, started.window, |window, _| {
        window.try_find_by_label("A grey cat").is_some()
    });
    assert!(!ours, "the picture stays in its line, with the Kit");
    assert!(asked.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn a_picture_without_a_handler_is_left_to_the_kit(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((400, 200)))),
            cx,
        );
        view.set_text(WITH_PICTURE, cx);
    });
    settle(&started, cx);
    let ours = testing::frame(cx, started.window, |window, _| {
        window.try_find_by_label("A grey cat").is_some()
    });
    assert!(!ours, "the Kit reports no picture of its own");
}

#[gpui_kit::test]
fn clicking_a_figure_alone_in_a_paragraph_asks_to_enlarge_its_drawing(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 900.0);
    let asked = ask_to_enlarge(&started, cx);
    started.view.update(cx, |view, cx| {
        view.set_figures(figure_sources("E = mc^2", FLOW), cx);
        view.set_text(WITH_FIGURES, cx);
    });
    settle(&started, cx);
    click_image(&started, "The way", cx);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert!(matches!(
        &asked[0],
        Enlarged::Figure { figure, alt } if alt.as_ref() == "The way" && figure.height > 10.0
    ));
}

#[gpui_kit::test]
fn a_picture_without_words_opens_but_is_not_announced(cx: &mut TestAppContext) {
    let started = start(cx, 800.0, 600.0);
    ask_to_enlarge(&started, cx);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((400, 200)))),
            cx,
        );
        view.set_text("Before.\n\n![](cat.avif)\n\nAfter.\n", cx);
    });
    settle(&started, cx);
    let images = testing::frame(cx, started.window, |window, _| {
        window.find_all_by_role(Role::Image).len()
    });
    assert_eq!(images, 0);
    assert_eq!(
        started
            .view
            .read_with(cx, |view, _| view.placeholder_sizes()),
        vec![(400, 200)]
    );
}

/// The rows the Kit drew that the page shown cuts through, at its top or at
/// its bottom, found by asking the hit testing of the Kit across the column.
fn rows_cut_by_the_page(started: &Started, cx: &mut TestAppContext) -> Vec<(f32, f32)> {
    started.view.read_with(cx, |view, cx| {
        let paging = view.paging.as_ref().unwrap();
        let page = paging.pages[paging.page];
        let state = view.state.read(cx);
        let bounds = state.bounds();
        let top = bounds.top().as_f32();
        let bottom = top + page.extent;
        let mut cut = Vec::new();
        for step in 0..32_u8 {
            let x = bounds.left().as_f32()
                + bounds.size.width.as_f32() * (f32::from(step) + 0.5) / 32.0;
            for y in [top + 0.5, bottom - 0.5] {
                let Some(hit) = state.source_offset_for_point(point(px(x), px(y))) else {
                    continue;
                };
                let Some(row) = state.bounds_for_source_offset(hit.offset(), hit.affinity()) else {
                    continue;
                };
                let (row_top, row_bottom) = (row.top().as_f32(), row.bottom().as_f32());
                let holds = row_top <= y && row_bottom > y;
                if holds && (row_top < top - 0.5 || row_bottom > bottom + 0.5) {
                    cut.push((row_top, row_bottom));
                }
            }
        }
        cut
    })
}

/// A chapter of a line of words, a list of `items` items and a table.
fn listed_chapter(items: usize) -> String {
    let mut text = String::from("Words before the list.\n\n");
    for n in 1..=items {
        writeln!(text, "- Item {n} of a list, long enough to be read").unwrap();
    }
    text.push_str("\n| Variety | Crates |\n|---|---|\n| Russet | 12 |\n| Cox | 9 |\n\nThe end.\n");
    text
}

/// Turns the pages of the text shown, from the first, and calls `each` on
/// every page.
fn every_page(
    started: &Started,
    cx: &mut TestAppContext,
    mut each: impl FnMut(usize, &mut TestAppContext),
) {
    started.view.update(cx, ChapterView::reveal_start);
    settle(started, cx);
    let mut seen = 0;
    loop {
        each(seen, cx);
        seen += 1;
        if started.view.read_with(cx, ChapterView::at_end) {
            break;
        }
        assert!(seen < 40, "the pages never end");
        started
            .view
            .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
        settle(started, cx);
    }
}

#[gpui_kit::test]
fn no_page_cuts_through_a_row_of_a_list(cx: &mut TestAppContext) {
    let started = paged_with(cx, &listed_chapter(40));
    every_page(&started, cx, |page, cx| {
        let settled = started.view.read_with(cx, |view, _| {
            let paging = view.paging.as_ref().unwrap();
            paging.pages[paging.page].settled
        });
        assert!(settled, "page {page}");
        assert_eq!(rows_cut_by_the_page(&started, cx), [], "page {page}");
    });
}

#[gpui_kit::test]
fn a_list_after_words_fills_the_rest_of_their_page(cx: &mut TestAppContext) {
    let started = paged_with(cx, &listed_chapter(40));
    started.view.read_with(cx, |view, _| {
        let paging = view.paging.as_ref().unwrap();
        let first = paging.pages[0];
        assert!(
            first.extent > paging.heights[0] + 100.0,
            "{first:?} of {:?}",
            paging.heights
        );
    });
}

#[gpui_kit::test]
fn a_picture_among_words_is_never_divided_between_pages(cx: &mut TestAppContext) {
    let started = start_paged(cx, 800.0, 400.0);
    // One paragraph taller than a page: lines of words, the picture among
    // them, and more lines.
    let mut text = String::from("First words.\n\n");
    for n in 1..=6 {
        write!(
            text,
            "Sentence {n} of the paragraph that holds the map goes on. "
        )
        .unwrap();
    }
    text.push_str("Then ![A map](map.avif) and words after the map");
    for n in 1..=6 {
        write!(text, ", clause {n} after it").unwrap();
    }
    text.push_str(".\n\nThe end.\n");
    let picture = text.find("![A map]").unwrap();
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((600, 300)))),
            cx,
        );
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
    });
    settle(&started, cx);
    let mut shown = 0;
    every_page(&started, cx, |page, cx| {
        assert_eq!(rows_cut_by_the_page(&started, cx), [], "page {page}");
        let placed = started.view.read_with(cx, |view, cx| {
            let paging = view.paging.as_ref().unwrap();
            let extent = paging.pages[paging.page].extent;
            let state = view.state.read(cx);
            let top = state.bounds().top().as_f32();
            let image = state.bounds_for_source_offset(picture, CaretAffinity::Downstream)?;
            let (image_top, image_bottom) = (image.top().as_f32(), image.bottom().as_f32());
            let visible = image_bottom > top && image_top < top + extent;
            visible.then_some((image_top - top, image_bottom - top, extent))
        });
        if let Some((image_top, image_bottom, extent)) = placed {
            assert!(
                image_top >= -0.5 && image_bottom <= extent + 0.5,
                "page {page}: {placed:?}"
            );
            assert!(image_bottom - image_top >= 299.0, "page {page}: {placed:?}");
            shown += 1;
        }
    });
    assert_eq!(shown, 1);
}

#[gpui_kit::test]
fn a_text_whose_blocks_the_kit_counts_otherwise_is_still_divided_into_pages(
    cx: &mut TestAppContext,
) {
    // One block given for a text of many: every item counts as a paragraph.
    let text = long_chapter(12);
    let started = start_paged(cx, 800.0, 400.0);
    started
        .view
        .update(cx, |view, cx| view.set_chapter(&text, vec![0], cx));
    settle(&started, cx);
    let (page, count) = page_number(&started, cx);
    assert_eq!(page, 1);
    assert!(count > 3, "{count}");
}

#[gpui_kit::test]
fn the_end_of_the_chapter_before_is_laid_down_over_the_page_left(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    with_page_motion(cx);
    warm_ghost(&started, cx);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&long_chapter(6), Vec::new(), cx);
        view.reveal_end(cx);
    });
    settle(&started, cx);
    assert_eq!(turn_of(&started, cx), Some(Way::Turn(Direction::Back)));
}

#[gpui_kit::test]
fn a_place_in_another_chapter_fades_in_over_the_page_left(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    with_page_motion(cx);
    warm_ghost(&started, cx);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&long_chapter(6), Vec::new(), cx);
        view.reveal(400, cx);
    });
    settle(&started, cx);
    assert_eq!(turn_of(&started, cx), Some(Way::Jump));
}

#[gpui_kit::test]
fn pages_turned_with_motion_still_end_between_rows(cx: &mut TestAppContext) {
    let started = paged_with(cx, &listed_chapter(40));
    with_page_motion(cx);
    warm_ghost(&started, cx);
    every_page(&started, cx, |page, cx| {
        assert_eq!(rows_cut_by_the_page(&started, cx), [], "page {page}");
        // The ghost lays the text out again before the next turn.
        warm_ghost(&started, cx);
    });
}

#[gpui_kit::test]
fn the_ghost_lays_its_text_out_again_when_the_window_changes(cx: &mut TestAppContext) {
    let started = paged_with(cx, &long_chapter(12));
    with_page_motion(cx);
    warm_ghost(&started, cx);
    cx.simulate_window_resize(
        started.window,
        gpui_kit::size(gpui_kit::px(600.0), gpui_kit::px(400.0)),
    );
    settle(&started, cx);
    warm_ghost(&started, cx);
    let (ghost, main) = started.view.read_with(cx, |view, cx| {
        (
            measured_heights(view.ghost.as_ref().unwrap().state.read(cx).list_state()),
            view.paging.as_ref().unwrap().heights.clone(),
        )
    });
    assert_eq!(ghost, Some(main));
}

/// A chapter of `lines` paragraphs, a table of `rows` rows and a paragraph.
fn tabled_chapter(lines: usize, rows: usize) -> String {
    let mut text = String::new();
    for n in 1..=lines {
        writeln!(text, "Paragraph {n} before the table.\n").unwrap();
    }
    text.push_str("| Variety | Crates | Notes |\n|---|---|---|\n");
    for n in 1..=rows {
        writeln!(text, "| Variety {n} | {n} | Picked late in the season |").unwrap();
    }
    text.push_str("\nThe end.\n");
    text
}

/// A paragraph and a table of two columns whose right cells run over
/// several lines, as the scenes of a play are listed.
fn scenes_chapter() -> String {
    let mut text = String::from(
        "Сначала идёт пролог, потом первый акт, за ним идёт его ветка из пяти \
         сцен, затем признание, утро и концовка.\n\n| Часть | Что происходит |\n|---|---|\n",
    );
    for (part, what) in [
        (
            "Гардероб и пролог",
            "Наряд и имя. Год назад Мышиный король раскалывает Щелкунчику челюсть",
        ),
        (
            "Акт 1",
            "Долг в 42 рубля, заказ Дроссельмейера, барон в кондитерской, гадание, \
             починка часов и разговор на лестнице",
        ),
        (
            "Акт 2",
            "Бал у советника, мышиная возня под ёлкой, письмо от крёстного и первая встреча",
        ),
        (
            "Ветка",
            "Пять сцен: лавка, мост, каток, библиотека и последняя ночь перед праздником",
        ),
        (
            "Признание",
            "Короткая сцена у окна, после которой ничего уже не будет как прежде",
        ),
        ("Утро", "Снег, письмо и дорога домой"),
        ("Концовка", "Одна из трёх, по тому, что было выбрано раньше"),
    ] {
        writeln!(text, "| {part} | {what} |").unwrap();
    }
    text.push_str("\nПосле таблицы идёт обычный текст главы.\n");
    text
}

/// The page that is shown.
fn shown_page(started: &Started, cx: &mut TestAppContext) -> Page {
    started.view.read_with(cx, |view, _| {
        let paging = view.paging.as_ref().unwrap();
        paging.pages[paging.page]
    })
}

#[gpui_kit::test]
fn a_table_is_turned_through_while_the_window_changes_height(cx: &mut TestAppContext) {
    // The window of a phone, whose height changes as a page is turned: the
    // rows of the table seen so far stay, and the reader is not sent back to
    // the page they left.
    let text = scenes_chapter();
    let started = start_paged(cx, 300.0, 560.0);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
    });
    settle(&started, cx);
    let mut height = 560.0;
    let mut turned = 0;
    while !started.view.read_with(cx, ChapterView::at_end) {
        let before = page_number(&started, cx).0;
        let left = shown_page(&started, cx);
        started
            .view
            .update(cx, |view, cx| view.turn_page(Direction::Forward, cx));
        height -= 4.0;
        cx.simulate_window_resize(
            started.window,
            gpui_kit::size(gpui_kit::px(300.0), gpui_kit::px(height)),
        );
        settle(&started, cx);
        // The page turned to starts where the one left ends, and stays
        // there; at another height more pages may lie before it.
        let (page, count) = page_number(&started, cx);
        let shown = shown_page(&started, cx);
        assert!(page > before, "turned from {before} to {page} of {count}");
        assert!(
            (shown.top - (left.top + left.extent)).abs() < 1.0,
            "{left:?} then {shown:?}"
        );
        turned += 1;
        assert!(turned < 20, "the pages never end");
    }
    assert!(turned > 1, "{turned}");
}

#[gpui_kit::test]
fn rows_seen_on_a_page_do_not_send_the_reader_to_the_page_before(cx: &mut TestAppContext) {
    // The place is the top of the table before the page above it was seen:
    // that page ends where the table starts, and the table is the next one.
    let text = tabled_chapter(4, 30);
    let table = offset_of(&text, "| Variety |");
    let started = start_paged(cx, 800.0, 400.0);
    started.view.update(cx, |view, cx| {
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
        view.reveal(table, cx);
    });
    settle(&started, cx);
    assert_eq!(page_number(&started, cx).0, 2);
    let page = shown_page(&started, cx);
    assert_eq!((page.item, page.offset), (4, 0.0), "{page:?}");
    assert!(page.settled, "{page:?}");
}

/// A chapter like the plan of a play, as a reader on a phone met it:
/// paragraphs, a table of acts whose right cells run over many lines, and
/// paragraphs again, with a picture at the top when `picture`.
fn acts_chapter(picture: bool) -> String {
    let mut text = String::new();
    if picture {
        text.push_str("![A grey cat](cat.avif)\n\n");
    }
    for n in 1..=6 {
        writeln!(
            text,
            "Абзац {n} перед таблицей рассказывает о том, что будет дальше, и \
             занимает несколько строк колонки.\n"
        )
        .unwrap();
    }
    text.push_str("| Часть | Что происходит |\n|---|---|\n");
    for n in 1..=14 {
        writeln!(
            text,
            "| Акт {n} | Игрушки оживают, мышиное войско, туфля в корону, условие \
             проклятия, дорога через ёлку, лес или река {n} |"
        )
        .unwrap();
    }
    text.push_str("\nПосле таблицы идёт обычный текст главы.\n\n");
    for n in 1..=6 {
        writeln!(
            text,
            "Абзац {n} после таблицы, тоже на несколько строк колонки.\n"
        )
        .unwrap();
    }
    text
}

/// A paged view of [`acts_chapter`] in a window of `width` by `height`.
fn acts(cx: &mut TestAppContext, (width, height): (f32, f32), picture: bool) -> Started {
    let text = acts_chapter(picture);
    let started = start_paged(cx, width, height);
    with_page_motion(cx);
    started.view.update(cx, |view, cx| {
        view.set_pictures(
            picture_resolver(|| Some(PictureState::Pending((1600, 1200)))),
            cx,
        );
        view.set_chapter(&text, blocks::block_offsets(&text), cx);
    });
    settle(&started, cx);
    started
}

/// Turns the pages of `started` towards `direction` until there are none,
/// with the window `heights[0]` and `heights[1]` high in turn, as the bars
/// of a phone change it. Each turn is checked by `joined(left, shown)`; the
/// pages that were shown, or what went wrong.
fn turn_through(
    started: &Started,
    direction: Direction,
    (width, heights): (f32, [f32; 2]),
    joined: impl Fn(Page, Page) -> bool,
    cx: &mut TestAppContext,
) -> Result<usize, String> {
    let mut trace = Vec::new();
    for turn in 0..60 {
        let done = match direction {
            Direction::Forward => started.view.read_with(cx, ChapterView::at_end),
            Direction::Back => started.view.read_with(cx, ChapterView::at_start),
        };
        if done {
            return Ok(turn);
        }
        let left = shown_page(started, cx);
        started
            .view
            .update(cx, |view, cx| view.turn_page(direction, cx));
        let height = heights[turn % 2];
        cx.simulate_window_resize(
            started.window,
            gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)),
        );
        for _ in 0..12 {
            cx.run_until_parked();
            testing::frame(cx, started.window, |_, _| ());
        }
        let shown = shown_page(started, cx);
        trace.push(format!("{height}: {left:?} then {shown:?}"));
        if !shown.settled || !joined(left, shown) {
            return Err(trace.join("\n"));
        }
    }
    Err(format!("the pages never end:\n{}", trace.join("\n")))
}

/// Whether the page after `before` is `after`: it starts where `before`
/// ends, or a little after, when the gap under the last paragraph of
/// `before` hangs over the window.
fn follows(before: Page, after: Page) -> bool {
    let end = before.top + before.extent;
    after.top >= end - 1.0 && after.top <= end + 16.0
}

#[gpui_kit::test]
fn a_turn_forward_while_the_window_changes_height_shows_what_follows(cx: &mut TestAppContext) {
    // A phone whose bars change the height of the window as a page is
    // turned: each page starts where the one left ends, through a table
    // and past a picture sized by the height of the window.
    for (size, picture) in [((300.0, 560.0), false), ((360.0, 700.0), true)] {
        let started = acts(cx, size, picture);
        let heights = [size.1 - 48.0, size.1];
        let turned = turn_through(&started, Direction::Forward, (size.0, heights), follows, cx);
        assert!(turned.as_ref().is_ok_and(|&turns| turns > 3), "{turned:?}");
        let back = turn_through(
            &started,
            Direction::Back,
            (size.0, heights),
            |left, shown| shown.top < left.top,
            cx,
        );
        assert!(back.is_ok(), "{back:?}");
    }
}

#[gpui_kit::test]
fn a_turn_back_shows_the_page_that_ends_where_the_page_shown_starts(cx: &mut TestAppContext) {
    let started = acts(cx, (390.0, 760.0), true);
    let still = (390.0, [760.0, 760.0]);
    let forward = turn_through(&started, Direction::Forward, still, follows, cx);
    let back = turn_through(
        &started,
        Direction::Back,
        still,
        |left, shown| follows(shown, left),
        cx,
    );
    assert_eq!(back, forward);
}

/// The pages of a text of two blocks, `before` and `block` high, with the
/// second page starting `offset` into the second block.
fn paging_of(before: f32, block: f32, offset: f32) -> Paging {
    let page = |item, offset: f32, top| Page {
        item,
        offset,
        top,
        extent: 100.0,
        settled: true,
    };
    Paging {
        heights: vec![before, block],
        pages: vec![page(0, 0.0, 0.0), page(1, offset, before + offset)],
        page: 1,
        ..Paging::default()
    }
}

const PIVOT: Measures = Measures {
    page: 100.0,
    line: 10.0,
    gap: 4.0,
};

fn rows_block(height: f32) -> Block {
    Block {
        height,
        kind: BlockKind::Rows,
    }
}

#[test]
fn the_page_shown_keeps_its_place_in_its_block() {
    let paging = paging_of(80.0, 400.0, 100.0);
    // A block above grew: the page keeps its place in its own block.
    let blocks = [rows_block(120.0), rows_block(400.0)];
    assert_eq!(paging.pivot(&blocks, PIVOT), Some(220.0));
}

#[test]
fn the_page_shown_keeps_its_place_in_proportion_when_its_block_changes() {
    let paging = paging_of(80.0, 400.0, 100.0);
    let blocks = [rows_block(80.0), rows_block(800.0)];
    assert_eq!(paging.pivot(&blocks, PIVOT), Some(80.0 + 200.0));
}

#[test]
fn there_is_no_page_shown_to_keep_without_pages() {
    let blocks = [rows_block(80.0), rows_block(400.0)];
    assert_eq!(Paging::default().pivot(&blocks, PIVOT), None);
    // Nor when its block is gone.
    assert_eq!(
        paging_of(80.0, 400.0, 100.0).pivot(&blocks[..1], PIVOT),
        None
    );
}

#[gpui_kit::test]
fn a_place_left_off_the_page_shown_by_a_shorter_window_moves_to_its_start(cx: &mut TestAppContext) {
    let text = long_chapter(40);
    let started = paged_with(cx, &text);
    // A place low on its page.
    let target = offset_of(&text, "Paragraph 7 begins");
    started.view.update(cx, |view, cx| view.reveal(target, cx));
    settle(&started, cx);
    let shown = shown_page(&started, cx);
    assert_eq!(top(&started, cx), target);
    cx.simulate_window_resize(
        started.window,
        gpui_kit::size(gpui_kit::px(800.0), gpui_kit::px(120.0)),
    );
    settle(&started, cx);
    // The page keeps its start, and the place kept is now that start.
    assert_eq!(shown_page(&started, cx).top, shown.top);
    let place = top(&started, cx);
    assert!(place < target, "{place} {target}");
    assert!(place >= offset_of(&text, "Paragraph 6 begins"), "{place}");
}
