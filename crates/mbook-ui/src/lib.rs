//! The mbook application: a library of books, a reader and an editor.
//!
//! The design is described in the `docs/src/mbook-ui` folder of the
//! repository. This library holds every model and view and names no platform;
//! a shell, such as the binary of this package, supplies the platform and the
//! directories and calls [`run`].
//!
//! The modules are the layers of Feature-Sliced Design. A layer uses only the
//! layers below it: `app`, `pages`, `widgets`, `features`, `entities`,
//! `shared`.

// The strings of the interface, from `locales/*.yml`; English is the
// fallback of every key (mbook-ui docs, "Languages").
rust_i18n::i18n!("locales", fallback = "en");

mod app;
mod entities;
mod error;
mod features;
mod pages;
mod shared;
#[cfg(test)]
mod testing;
#[cfg(feature = "visual")]
pub mod visual;
mod widgets;

pub use app::run;
pub use error::{Error, Result};
pub use shared::roots::Roots;

/// Runs the item chosen in the floating toolbar of a selection of a text,
/// counted from 0 in the order the toolbar shows them, or ends the selection
/// when `item` is -1, which the activity reports when the toolbar went away
/// without a choice (mbook-ui docs, "Android").
///
/// The shell of Android calls it from the thread of the activity: the item
/// is handed to the thread of the interface, which runs it. An item that
/// comes before [`run`] has started the interface is dropped.
#[cfg(target_os = "android")]
pub fn choose_toolbar_item(item: i32) {
    shared::ui::selection_toolbar::send(item);
}
