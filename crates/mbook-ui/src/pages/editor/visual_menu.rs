//! The menu a right click opens in Visual: the clipboard, bold and italic, a
//! link, and Select all.
//!
//! The commands are the actions of the block editor, named as its key map
//! names them: the editor runs them as it runs its keys, on its own
//! selection.

use std::borrow::Cow;

use gpui_kit::{App, Context, Focusable as _, MouseDownEvent, Window};
use markdown_editor::BlockKind;
use rust_i18n::t;

use super::EditorPage;
use crate::shared::ui::TextMenu;

impl EditorPage {
    /// The menu of Visual for its selection now. What would change the text
    /// is disabled when the chapter is read-only, and bold and italic in a
    /// code block.
    pub(super) fn visual_menu(&self, cx: &App) -> TextMenu {
        let editor = self.visual.input.read(cx);
        let editable = !editor.is_readonly();
        let selected = !editor.selection().is_collapsed();
        let kind = editor.block_kind_at_caret();
        let marks = editable && kind.is_some_and(|kind| kind != BlockKind::CodeBlock);
        let command = |menu: TextMenu, name: &str, label: Cow<'static, str>, enabled: bool| match cx
            .build_action(name, None)
        {
            Ok(action) => menu.command(label, action, enabled),
            Err(_) => menu,
        };
        let menu = TextMenu::new(self.visual.input.focus_handle(cx));
        let menu = command(
            menu,
            "block_editor::Cut",
            t!("menu.cut"),
            editable && selected,
        );
        let menu = command(menu, "block_editor::Copy", t!("menu.copy"), selected);
        let menu = command(menu, "block_editor::Paste", t!("menu.paste"), editable);
        let menu = command(
            menu.separator(),
            "block_editor::ToggleBold",
            t!("visual.bold"),
            marks,
        );
        let menu = command(
            menu,
            "block_editor::ToggleItalic",
            t!("visual.italic"),
            marks,
        );
        let menu = command(menu, "block_editor::EditLink", t!("visual.link"), editable);
        command(
            menu.separator(),
            "block_editor::SelectAll",
            t!("menu.select_all"),
            true,
        )
    }

    /// Opens the menu of Visual where the right button was pressed. The
    /// page, which takes the focus on any press, is kept from taking it from
    /// the editor, which the commands go to.
    pub(super) fn open_visual_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.visual_menu(cx).show(event.position, window, cx);
        window.prevent_default();
    }
}
