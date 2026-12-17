//! Ctrl-Shift-P: the command palette ([`Palette`]) and what its pick does.

use std::rc::Rc;

use gpui_kit::component::WindowExt;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::{
    Action, App, AppContext, Context, FocusHandle, Focusable, Keystroke, ParentElement, WeakEntity,
    Window,
};

use super::FileManager;
use super::commands::{focus_when_open, themed_dialog};
use crate::command_palette::{Command, Palette};
use crate::menus::{self, MenuEntry, MenuState};

impl FileManager {
    /// Ctrl-Shift-P: every command, found by typing.
    pub(crate) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_search(cx);
        let state = MenuState::of(self.commander.read(cx));
        let commands = menus::palette(state)
            .into_iter()
            .filter_map(|(title, entry)| match entry {
                MenuEntry::Item {
                    label,
                    action,
                    keys,
                    ..
                } => Some(Command {
                    text: format!("{title}: {label}"),
                    keys: keys
                        .map(Into::into)
                        .or_else(|| key_text(action.as_ref(), &self.focus, window).map(Into::into)),
                    action,
                }),
                MenuEntry::Separator => None,
            })
            .collect();
        let view = cx.new(|cx| Palette::new(commands, window, cx));
        self.palette = Some(view.clone());
        let me: WeakEntity<FileManager> = cx.entity().downgrade();
        let focus = self.focus.clone();

        // Back to the panels, then the pick, as its key would run it there.
        let close = {
            let (me, focus) = (me.clone(), focus.clone());
            Rc::new(
                move |action: Option<Box<dyn Action>>, window: &mut Window, cx: &mut App| {
                    let _ = me.update(cx, |fm, _| fm.palette = None);
                    let focus = focus.clone();
                    window.defer(cx, move |window, cx| {
                        focus.focus(window, cx);
                        if let Some(action) = action {
                            window.dispatch_action(action, cx);
                        }
                    });
                },
            )
        };
        focus_when_open(view.read(cx).field.focus_handle(cx), window, cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let (view, run, cancel) = (view.clone(), close.clone(), close.clone());
            themed_dialog(dialog, cx)
                .title("Command palette")
                .w(crate::zoom::dialog_width(560.0, cx))
                .close_button(false)
                .child(view.clone())
                // Enter anywhere in the dialog, a double click on a row.
                .on_ok(move |_, window, cx| {
                    let Some(action) = view.read(cx).chosen() else {
                        return false;
                    };
                    run(Some(action), window, cx);
                    true
                })
                .on_cancel(move |_, window, cx| {
                    cancel(None, window, cx);
                    true
                })
        });
    }
}

/// The key that runs `action` from the panels, as the menus show it: on
/// Linux the last binding (gpui-component's menus), on macOS the first (the
/// native menu: the Cmd twin, Finder's keys). Every keystroke of a chord.
fn key_text(action: &dyn Action, focus: &FocusHandle, window: &Window) -> Option<String> {
    let bindings = window.bindings_for_action_in(action, focus);
    let binding = if cfg!(target_os = "macos") {
        bindings.first()
    } else {
        bindings.last()
    }?;
    let keys: Vec<String> = binding
        .keystrokes()
        .iter()
        .map(|k| {
            Kbd::format(&Keystroke {
                modifiers: *k.modifiers(),
                key: k.key().into(),
                key_char: None,
            })
        })
        .collect();
    Some(keys.join(" "))
}
