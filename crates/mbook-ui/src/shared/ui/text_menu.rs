//! The menu of a text: what a right click on it offers, as a menu of the
//! platform, and what the floating toolbar of a long-press selection offers
//! on Android (`selection_toolbar`).
//!
//! A command names an action, which goes to the view that built the menu, as
//! a key or the menu bar would send it.

use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::{Action, App, FocusHandle, Pixels, Point, SharedString, Window};

/// One command of a [`TextMenu`].
pub(crate) struct Command {
    pub(crate) label: SharedString,
    pub(crate) action: Box<dyn Action>,
    pub(crate) enabled: bool,
    /// Whether the selection stays once the command has run on Android,
    /// where a toolbar command otherwise ends it, as Android's own text does.
    pub(crate) keeps_selection: bool,
}

enum Entry {
    Command(Command),
    Separator,
}

/// The commands a right click or a long press on a text offers, in order,
/// with separators between their groups.
pub(crate) struct TextMenu {
    /// The view whose actions the commands are: it receives them.
    focus: FocusHandle,
    entries: Vec<Entry>,
}

impl TextMenu {
    /// An empty menu whose commands go to the view of `focus`.
    pub(crate) fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            entries: Vec::new(),
        }
    }

    /// Adds a command that can be chosen when `enabled`, labelled `label`.
    pub(crate) fn command(
        mut self,
        label: impl Into<SharedString>,
        action: Box<dyn Action>,
        enabled: bool,
    ) -> Self {
        self.entries.push(Entry::Command(Command {
            label: label.into(),
            action,
            enabled,
            keeps_selection: false,
        }));
        self
    }

    /// Marks the command added last as one after which the selection stays,
    /// such as one that changes the selection.
    pub(crate) fn keeping_selection(mut self) -> Self {
        if let Some(Entry::Command(command)) = self.entries.last_mut() {
            command.keeps_selection = true;
        }
        self
    }

    /// Starts a new group. A menu never begins with a separator or has two
    /// together.
    pub(crate) fn separator(mut self) -> Self {
        if matches!(self.entries.last(), Some(Entry::Command(_))) {
            self.entries.push(Entry::Separator);
        }
        self
    }

    /// The commands that can be chosen now, in order.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn enabled(&self) -> impl Iterator<Item = &Command> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Command(command) if command.enabled => Some(command),
            _ => None,
        })
    }

    /// The view the commands go to.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// Opens the menu at `position`, in window pixels, as the context menu of
    /// the platform: `NSMenu` on macOS, a popup menu on Windows, and one GPUI
    /// Kit draws elsewhere. The focus moves into the view first unless it is
    /// there, since the menu sends the chosen action to the focus.
    pub(crate) fn show(self, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
        if !self.focus.contains_focused(window, cx) {
            self.focus.focus(window, cx);
        }
        #[cfg(test)]
        {
            let _ = position;
            cx.set_global(Shown(Some(self)));
        }
        #[cfg(not(test))]
        self.native().show(position, window, cx);
    }

    /// The menu as the platform draws it: the separators between commands,
    /// none at the end.
    fn native(self) -> NativeMenu {
        // A trailing separator would be drawn at the end.
        let last = self
            .entries
            .iter()
            .rposition(|entry| matches!(entry, Entry::Command(_)))
            .map_or(0, |at| at + 1);
        self.entries
            .into_iter()
            .take(last)
            .fold(NativeMenu::new(), |menu, entry| match entry {
                Entry::Command(command) => {
                    menu.menu_with_disabled(command.label, !command.enabled, command.action)
                }
                Entry::Separator => menu.separator(),
            })
    }
}

/// The menu a test opened last, in place of the menu of the platform.
#[cfg(test)]
struct Shown(Option<TextMenu>);

#[cfg(test)]
impl gpui_kit::Global for Shown {}

#[cfg(test)]
impl TextMenu {
    /// The labels of the menu opened last, a disabled one in brackets and a
    /// separator as `-`; `None` when no menu was opened.
    pub(crate) fn shown_labels(cx: &App) -> Option<Vec<String>> {
        let menu = cx.try_global::<Shown>()?.0.as_ref()?;
        Some(menu.labels())
    }

    /// Chooses the command labelled `label` of the menu opened last, as the
    /// menu of the platform does: by dispatching its action to the focus.
    /// Returns whether there was such a command that could be chosen.
    pub(crate) fn choose_shown(label: &str, window: &mut Window, cx: &mut App) -> bool {
        let action = cx
            .try_global::<Shown>()
            .and_then(|shown| shown.0.as_ref())
            .and_then(|menu| menu.enabled().find(|command| command.label == label))
            .map(|command| command.action.boxed_clone());
        let Some(action) = action else {
            return false;
        };
        window.dispatch_action(action, cx);
        true
    }

    /// The labels of the menu, as [`Self::shown_labels`] writes them.
    pub(crate) fn labels(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| match entry {
                Entry::Command(command) if command.enabled => command.label.to_string(),
                Entry::Command(command) => format!("[{}]", command.label),
                Entry::Separator => "-".to_owned(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, actions};

    use super::*;

    actions!(text_menu_tests, [One, Two]);

    fn menu(cx: &mut TestAppContext) -> TextMenu {
        TextMenu::new(cx.update(|cx| cx.focus_handle()))
    }

    #[gpui_kit::test]
    fn a_separator_never_starts_a_menu_or_doubles(cx: &mut TestAppContext) {
        let menu = menu(cx)
            .separator()
            .command("One", Box::new(One), true)
            .separator()
            .separator()
            .command("Two", Box::new(Two), false);
        assert_eq!(menu.labels(), ["One", "-", "[Two]"]);
    }

    #[gpui_kit::test]
    fn only_enabled_commands_can_be_chosen(cx: &mut TestAppContext) {
        let menu =
            menu(cx)
                .command("One", Box::new(One), false)
                .command("Two", Box::new(Two), true);
        let labels: Vec<&str> = menu
            .enabled()
            .map(|command| command.label.as_ref())
            .collect();
        assert_eq!(labels, ["Two"]);
    }

    #[gpui_kit::test]
    fn keeping_the_selection_marks_the_last_command(cx: &mut TestAppContext) {
        let menu = menu(cx)
            .command("One", Box::new(One), true)
            .command("Two", Box::new(Two), true)
            .keeping_selection();
        let kept: Vec<bool> = menu
            .enabled()
            .map(|command| command.keeps_selection)
            .collect();
        assert_eq!(kept, [false, true]);
    }

    #[gpui_kit::test]
    fn the_native_menu_has_the_commands(cx: &mut TestAppContext) {
        assert!(menu(cx).native().is_empty());
        assert!(menu(cx).separator().native().is_empty());
        let native = menu(cx)
            .command("One", Box::new(One), false)
            .separator()
            .command("Two", Box::new(Two), true)
            .separator()
            .native();
        assert!(!native.is_empty());
    }

    #[gpui_kit::test]
    fn keeping_the_selection_after_a_separator_marks_nothing(cx: &mut TestAppContext) {
        let menu = menu(cx)
            .command("One", Box::new(One), true)
            .separator()
            .keeping_selection();
        assert!(menu.enabled().all(|command| !command.keeps_selection));
    }
}
