//! The output settings for adding a picture to a book.

use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, ParentElement as _, SharedString,
    Styled as _, Window, div,
};
use rust_i18n::t;

use super::EditorPage;
use super::session::clean_path;
use crate::entities::picture::EncodeOptions;
use crate::shared::ui::status_line;

/// The label of the field that describes a picture for those who cannot see
/// it, wherever a picture is put into a chapter.
pub(super) fn description_label() -> Cow<'static, str> {
    t!("prompt.picture.description_label")
}

/// What the empty description field shows.
pub(super) fn description_hint() -> Cow<'static, str> {
    t!("prompt.picture.description_hint")
}

/// The label of the field that names the picture inside the book.
pub(super) fn name_label() -> Cow<'static, str> {
    t!("prompt.picture.name_label")
}

pub(super) struct PictureSettings {
    pub(super) path: String,
    pub(super) options: EncodeOptions,
    /// What the description field held; empty when it was not asked for.
    pub(super) description: String,
}

/// What the dialog asks besides the name of the picture in the book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Questions {
    /// The description, because the picture goes into a chapter.
    pub(super) describe: bool,
    /// The quality and the largest size of the AVIF file. A drawing that is
    /// kept as a vector picture has neither.
    pub(super) encoding: bool,
}

/// Asks how a chosen file joins the book.
#[expect(
    clippy::too_many_arguments,
    reason = "the dialog takes its words and both of its outcomes"
)]
pub(super) fn ask_picture(
    title: impl Into<SharedString>,
    name: String,
    proposal: String,
    questions: Questions,
    window: &mut Window,
    cx: &mut Context<'_, EditorPage>,
    accept: impl Fn(&mut EditorPage, PictureSettings, &mut Window, &mut Context<'_, EditorPage>)
    + 'static,
    cancel: impl Fn(&mut EditorPage, &mut Window, &mut Context<'_, EditorPage>) + 'static,
) {
    let title = title.into();
    let page = cx.weak_entity();
    let path = cx.new(|cx| InputState::new(window, cx));
    path.update(cx, |field, cx| field.set_value(proposal, window, cx));
    let quality = cx.new(|cx| InputState::new(window, cx));
    quality.update(cx, |field, cx| {
        field.set_value(EncodeOptions::default().quality.to_string(), window, cx);
    });
    let description = cx.new(|cx| InputState::new(window, cx).placeholder(description_hint()));
    let width =
        cx.new(|cx| InputState::new(window, cx).placeholder(t!("prompt.picture.original_size")));
    let height =
        cx.new(|cx| InputState::new(window, cx).placeholder(t!("prompt.picture.original_size")));
    let error = cx.new(|_| None::<SharedString>);
    let (accept, cancel) = (Rc::new(accept), Rc::new(cancel));
    let first = Cell::new(true);
    let Questions { describe, encoding } = questions;
    window.open_alert_dialog(cx, move |alert, window, cx| {
        if first.replace(false) {
            let field = if describe { &description } else { &path };
            field.focus_handle(cx).focus(window, cx);
        }
        let danger = cx.theme().danger;
        let muted = cx.theme().muted_foreground;
        let form = v_flex()
            .gap_2()
            .child(div().child(name.clone()))
            .children(describe.then(|| labeled(description_label(), &description)))
            .child(labeled(name_label(), &path))
            .children(encoding.then(|| labeled(t!("prompt.picture.quality"), &quality)))
            .children(encoding.then(|| {
                h_flex()
                    .gap_2()
                    .child(labeled(t!("prompt.picture.max_width"), &width).flex_1())
                    .child(labeled(t!("prompt.picture.max_height"), &height).flex_1())
            }))
            .children(encoding.then(|| {
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(SharedString::from(t!("prompt.picture.size_hint")))
            }))
            .children(
                error
                    .read(cx)
                    .clone()
                    .map(|text| status_line("picture-settings-error", text).text_color(danger)),
            );
        let description = description.clone();
        let (path, quality, width, height, error) = (
            path.clone(),
            quality.clone(),
            width.clone(),
            height.clone(),
            error.clone(),
        );
        let (page_ok, page_cancel) = (page.clone(), page.clone());
        let (accept, cancel) = (accept.clone(), cancel.clone());
        alert
            .title(title.clone())
            .description(form)
            .confirm()
            .ok_text(t!("prompt.add"))
            .cancel_text(t!("prompt.cancel"))
            .on_ok(move |_, window, cx| {
                let answers = if encoding {
                    settings(
                        &path.read(cx).value(),
                        &quality.read(cx).value(),
                        &width.read(cx).value(),
                        &height.read(cx).value(),
                    )
                } else {
                    drawing_settings(&path.read(cx).value())
                };
                match answers {
                    Ok(mut settings) => {
                        settings.description = description.read(cx).value().to_string();
                        page_ok
                            .update(cx, |this, cx| accept(this, settings, window, cx))
                            .ok();
                        true
                    }
                    Err(message) => {
                        error.update(cx, |value, cx| {
                            *value = Some(message.into());
                            cx.notify();
                        });
                        window.refresh();
                        false
                    }
                }
            })
            .on_cancel(move |_, window, cx| {
                page_cancel
                    .update(cx, |this, cx| cancel(this, window, cx))
                    .ok();
                true
            })
    });
}

fn labeled(label: impl Into<SharedString>, input: &Entity<InputState>) -> gpui_kit::Div {
    let label = label.into();
    v_flex()
        .min_w_0()
        .gap_1()
        .child(div().child(label.clone()))
        .child(Input::new(input).aria_label(label))
}

fn settings(
    path: &str,
    quality: &str,
    width: &str,
    height: &str,
) -> Result<PictureSettings, Cow<'static, str>> {
    let path = clean_path(path)?;
    let quality = quality
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|value| (1..=100).contains(value))
        .ok_or_else(|| t!("prompt.picture.no_quality"))?;
    let resolution = (dimension(width)?, dimension(height)?);
    Ok(PictureSettings {
        path,
        options: EncodeOptions {
            quality,
            resolution,
            recompress_avif: true,
            ..EncodeOptions::default()
        },
        description: String::new(),
    })
}

/// The settings of a drawing, which only has a name: a drawing that has to
/// be drawn as AVIF after all takes the default quality at its own size.
fn drawing_settings(path: &str) -> Result<PictureSettings, Cow<'static, str>> {
    Ok(PictureSettings {
        path: clean_path(path)?,
        options: EncodeOptions::default(),
        description: String::new(),
    })
}

fn dimension(value: &str) -> Result<Option<u32>, Cow<'static, str>> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    value
        .parse::<std::num::NonZeroU32>()
        .map(|value| Some(value.get()))
        .map_err(|_| t!("prompt.picture.no_size"))
}

#[cfg(test)]
mod tests {
    use super::{drawing_settings, settings};
    use crate::entities::picture::EncodeOptions;

    #[test]
    fn empty_dimensions_keep_the_original_size() {
        let settings = settings("img/pond.avif", "80", "", " ").unwrap();
        assert_eq!(settings.options.resolution, (None, None));
        assert_eq!(settings.options.quality, 80);
    }

    #[test]
    fn a_drawing_takes_only_its_name_and_the_default_encoding() {
        let settings = drawing_settings(" img/map.svg ").unwrap();
        assert_eq!(settings.path, "img/map.svg");
        assert_eq!(settings.options, EncodeOptions::default());
        assert!(drawing_settings(" ").is_err());
    }

    #[test]
    fn invalid_picture_settings_are_refused() {
        assert!(settings("img/pond.avif", "101", "", "").is_err());
        assert!(settings("img/pond.avif", "80", "0", "").is_err());
    }
}
