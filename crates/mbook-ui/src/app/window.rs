//! The window of the application.

use gpui_kit::component::TitleBar;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Entity, Result, Task, TitlebarOptions,
    WindowBounds, WindowOptions, point, px, size,
};

use super::shell::Shell;
use crate::shared::roots::Roots;

/// The name of the window.
const TITLE: &str = "mbook";
/// The size of a new window, in pixels.
const DEFAULT_SIZE: (f32, f32) = (1180.0, 780.0);
/// Where the buttons of the window stand on macOS, so that they are in the
/// middle of the bar of a page (`shared::ui::BAR_HEIGHT`).
const WINDOW_BUTTONS: (f32, f32) = (16.0, 17.0);
/// The smallest size, in pixels. A window this narrow takes the compact layout,
/// so that the layout of a phone can be reached on a desktop.
const MIN_SIZE: (f32, f32) = (360.0, 480.0);

/// Opens the window, which starts opening the library kept in `roots`.
///
/// The kit must be initialised first. The window opens on a later turn of the
/// loop: the task ends when it is open, and dropping the task first cancels
/// it.
///
/// # Errors
///
/// The task fails when the platform cannot make a window.
pub(super) fn open(roots: Roots, cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<Shell>)>> {
    let bounds = Bounds::centered(None, size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
        // The bar of each page is the title bar of the Kit: the system draws
        // none of its own, and the bar moves the window.
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            traffic_light_position: Some(point(px(WINDOW_BUTTONS.0), px(WINDOW_BUTTONS.1))),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    };
    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| Shell::new(roots, window, cx))
    })
}
