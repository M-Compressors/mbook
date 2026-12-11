//! The floating toolbar of Android over a long-press selection of a text.
//!
//! GPUI Kit draws an edit menu of its own over the selection a long press
//! makes in a text view: Copy and Select All. On Android the toolbar of the
//! system takes its place, with the commands of a [`TextMenu`] and, after
//! them, the actions other apps offer for text (`PROCESS_TEXT`: a translator,
//! a dictionary). [`follow`] watches the selection through the public API of
//! the Kit: when the Kit opens its menu, the menu is closed at once, before
//! it is drawn, and the activity is asked to show the toolbar over the same
//! place. The handles of the selection stay the Kit's.
//!
//! What the person chooses comes back from the thread of the activity
//! through [`send`], and runs on the main thread in [`choose`]. In tests the
//! toolbar is a record of what it was asked to show.

use std::rc::Rc;

use gpui_kit::base::TextSelection;
use gpui_kit::{AnyWindowHandle, App, Bounds, Global, Pixels, Point, Subscription, Window};

use super::text_menu::TextMenu;

/// The item the activity reports when the toolbar went away without a
/// choice: the person tapped beside it or went back.
pub(crate) const DISMISSED: i32 = -1;

/// What the toolbar shows now.
#[derive(Default)]
struct Toolbar {
    window: Option<AnyWindowHandle>,
    /// The menu whose enabled commands are its items, in order.
    menu: Option<TextMenu>,
}

impl Global for Toolbar {}

/// What the toolbar is asked to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Request {
    /// Show these items over `bounds`, in physical pixels of the window,
    /// with the selected `text` for the actions of other apps.
    Show {
        bounds: Bounds<f32>,
        labels: Vec<String>,
        text: String,
    },
    /// Take the toolbar away.
    Hide,
}

/// What a change of the selection asks of the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The Kit opened its menu: show the toolbar in its place.
    Show,
    /// The selection is gone or one of its ends is being dragged.
    Hide,
    /// Nothing that concerns the toolbar changed.
    Keep,
}

/// The step for a touch selection with its menu open or not and an end
/// dragged or not; `None` without one.
fn step(selection: Option<(bool, bool)>) -> Step {
    match selection {
        None | Some((_, true)) => Step::Hide,
        Some((true, false)) => Step::Show,
        Some((false, false)) => Step::Keep,
    }
}

/// Builds the menu for the selection whose start is drawn at the point
/// given, or `None` when the selection is not the builder's.
type Builder = dyn Fn(Point<Pixels>, &mut Window, &mut App) -> Option<TextMenu>;

/// Shows the toolbar of the system in place of the edit menu of the Kit
/// whenever `menu` gives one for the touch selection of `window`, until the
/// subscription is dropped. Where `menu` gives none, the Kit's menu stays.
pub(crate) fn follow(
    window: &Window,
    cx: &mut App,
    menu: impl Fn(Point<Pixels>, &mut Window, &mut App) -> Option<TextMenu> + 'static,
) -> Subscription {
    let handle = window.window_handle();
    let menu: Rc<Builder> = Rc::new(menu);
    TextSelection::observe_touch_selection(window, cx, move |cx| {
        let menu = Rc::clone(&menu);
        handle
            .update(cx, move |_, window, cx| changed(handle, &*menu, window, cx))
            .ok();
    })
}

/// Follows a change of the touch selection of `window`.
fn changed(handle: AnyWindowHandle, menu: &Builder, window: &mut Window, cx: &mut App) {
    let snapshot = TextSelection::touch_selection(window, cx);
    let selection =
        snapshot.map(|snapshot| (snapshot.is_menu_open(), snapshot.dragging().is_some()));
    match (step(selection), snapshot) {
        (Step::Show, Some(snapshot)) => {
            let (start, end) = (snapshot.start(), snapshot.end());
            let built =
                menu(start.center(), window, cx).filter(|menu| menu.enabled().next().is_some());
            let Some(built) = built else {
                hide(cx);
                return;
            };
            TextSelection::close_edit_menu(window, cx);
            let scale = window.scale_factor();
            let bounds = Bounds::from_corners(
                gpui_kit::point(
                    start.left().min(end.left()).as_f32() * scale,
                    start.top().as_f32() * scale,
                ),
                gpui_kit::point(
                    start.right().max(end.right()).as_f32() * scale,
                    end.bottom().as_f32() * scale,
                ),
            );
            let labels = built
                .enabled()
                .map(|command| command.label.to_string())
                .collect();
            let text = TextSelection::selected_text(window, cx);
            cx.set_global(Toolbar {
                window: Some(handle),
                menu: Some(built),
            });
            present(
                &Request::Show {
                    bounds,
                    labels,
                    text,
                },
                cx,
            );
        }
        (Step::Hide, _) => hide(cx),
        _ => {}
    }
}

/// Takes the toolbar away, if it is shown.
fn hide(cx: &mut App) {
    let shown = cx
        .try_global::<Toolbar>()
        .is_some_and(|toolbar| toolbar.menu.is_some());
    if shown {
        cx.set_global(Toolbar::default());
        present(&Request::Hide, cx);
    }
}

/// Runs the item `item` of the toolbar, counted from 0 in the order it was
/// shown, or ends the selection on [`DISMISSED`]. A command ends the
/// selection after it has run unless it keeps it; the toolbar then goes
/// away with the selection.
pub(crate) fn choose(item: i32, cx: &mut App) {
    let Some(toolbar) = cx.try_global::<Toolbar>() else {
        return;
    };
    let Some(handle) = toolbar.window else {
        return;
    };
    if item == DISMISSED {
        // The activity took the toolbar away itself.
        cx.set_global(Toolbar::default());
        handle
            .update(cx, |_, window, cx| TextSelection::clear(window, cx))
            .ok();
        return;
    }
    let Ok(index) = usize::try_from(item) else {
        return;
    };
    handle
        .update(cx, |_, window, cx| {
            let Some(menu) = cx
                .try_global::<Toolbar>()
                .and_then(|toolbar| toolbar.menu.as_ref())
            else {
                return;
            };
            let Some(command) = menu.enabled().nth(index) else {
                return;
            };
            let (action, keeps) = (command.action.boxed_clone(), command.keeps_selection);
            let focus = menu.focus().clone();
            focus.dispatch_action(action.as_ref(), window, cx);
            if !keeps {
                TextSelection::clear(window, cx);
            }
        })
        .ok();
}

/// Asks the toolbar to do `request`.
#[cfg(test)]
fn present(request: &Request, cx: &mut App) {
    cx.default_global::<Presented>().0.push(request.clone());
}

/// Asks the activity to do `request`, on its own thread. A failed call is
/// written to logcat: the selection keeps its handles, without a menu.
#[cfg(all(target_os = "android", not(test)))]
fn present(request: &Request, _cx: &mut App) {
    if let Err(error) = android::present(request) {
        log::warn!("the toolbar of the selection could not be shown: {error}");
    }
}

/// What a test asked the toolbar to do, in order.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Presented(pub(crate) Vec<Request>);

#[cfg(test)]
impl Global for Presented {}

#[cfg(target_os = "android")]
pub(crate) use android::{listen, send};

#[cfg(target_os = "android")]
mod android {
    use std::sync::OnceLock;

    use futures::StreamExt as _;
    use futures::channel::mpsc::{UnboundedSender, unbounded};
    use gpui_kit::App;
    use gpui_mobile::android::jni::{activity, find_app_class, with_env};
    use jni::objects::{JObject, JValue};

    use super::Request;

    /// The activity of `mbook-android`, which shows the toolbar.
    const ACTIVITY: &str = "io.github.m_compressors.mbook.MbookActivity";

    /// Carries the items chosen on the thread of the activity to the main
    /// thread; set by [`listen`].
    static CHOSEN: OnceLock<UnboundedSender<i32>> = OnceLock::new();

    /// Runs on the main thread every item [`send`] receives, from now on.
    pub(crate) fn listen(cx: &mut App) {
        let (sender, mut chosen) = unbounded();
        if CHOSEN.set(sender).is_err() {
            return;
        }
        cx.spawn(async move |cx| {
            while let Some(item) = chosen.next().await {
                cx.update(|cx| super::choose(item, cx));
            }
        })
        .detach();
    }

    /// Hands the item chosen in the toolbar to the main thread. Called by
    /// the shell from the thread of the activity; an item that comes before
    /// [`listen`] is dropped.
    pub(crate) fn send(item: i32) {
        if let Some(sender) = CHOSEN.get() {
            sender.unbounded_send(item).ok();
        }
    }

    pub(super) fn present(request: &Request) -> Result<(), String> {
        with_env(|env| {
            let class = find_app_class(env, ACTIVITY)?;
            let activity = activity(env)?;
            let called = match request {
                Request::Show {
                    bounds,
                    labels,
                    text,
                } => {
                    let labels = env
                        .new_string(labels.join("\n"))
                        .map_err(|error| error.to_string())?;
                    let text = env.new_string(text).map_err(|error| error.to_string())?;
                    env.call_static_method(
                        &class,
                        jni::jni_str!("showSelectionMenu"),
                        jni::jni_sig!(
                            "(Landroid/app/Activity;FFFFLjava/lang/String;Ljava/lang/String;)V"
                        ),
                        &[
                            JValue::Object(&activity),
                            JValue::Float(bounds.left()),
                            JValue::Float(bounds.top()),
                            JValue::Float(bounds.right()),
                            JValue::Float(bounds.bottom()),
                            JValue::Object(&JObject::from(labels)),
                            JValue::Object(&JObject::from(text)),
                        ],
                    )
                }
                Request::Hide => env.call_static_method(
                    &class,
                    jni::jni_str!("hideSelectionMenu"),
                    jni::jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(&activity)],
                ),
            };
            called.map(drop).map_err(|error| {
                env.exception_clear();
                error.to_string()
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opened_menu_of_the_kit_shows_the_toolbar() {
        assert_eq!(step(Some((true, false))), Step::Show);
    }

    #[test]
    fn a_selection_that_is_gone_hides_the_toolbar() {
        assert_eq!(step(None), Step::Hide);
    }

    #[test]
    fn dragging_an_end_hides_the_toolbar() {
        assert_eq!(step(Some((false, true))), Step::Hide);
        assert_eq!(step(Some((true, true))), Step::Hide);
    }

    #[test]
    fn a_selection_whose_menu_was_closed_keeps_the_toolbar() {
        assert_eq!(step(Some((false, false))), Step::Keep);
    }
}
