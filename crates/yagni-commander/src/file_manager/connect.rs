//! Ctrl-F: the Connect dialog ([`ConnectDialog`]) and what its choice does.

use std::rc::Rc;

use gpui_kit::component::WindowExt;
use gpui_kit::{App, AppContext, Context, Focusable, ParentElement, WeakEntity, Window, div};
use yagni_commander_core::{launch, remote, ssh_config};

use super::FileManager;
use super::commands::{configured_editor, focus_when_open, show_error, themed_dialog};
use crate::button_row::{ButtonRow, OnPress, dialog_keys};
use crate::connect_dialog::ConnectDialog;

impl FileManager {
    /// Ctrl-F: the Connect dialog over the hosts of `~/.ssh/config`.
    pub(crate) fn open_connect_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) {
            return;
        }
        self.end_search(cx);
        let hosts = yagni_commander_core::ssh_config::hosts(&self.ssh_home(cx));
        let view = cx.new(|cx| ConnectDialog::new(hosts, window, cx));
        self.connect_dialog = Some(view.clone());
        let me: WeakEntity<FileManager> = cx.entity().downgrade();
        let focus = self.focus.clone();

        // Connect: go to the host's login folder. Returns whether it closed.
        let connect = {
            let (view, me, focus) = (view.clone(), me.clone(), focus.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let Some(host) = view.read(cx).target() else {
                    return false;
                };
                if !remote::valid_host(&host) {
                    let field = view.read(cx).field.focus_handle(cx);
                    show_error(
                        "Cannot connect",
                        format!("“{host}” is not a host name."),
                        Some(field),
                        window,
                        cx,
                    );
                    return false;
                }
                let _ = me.update(cx, |fm, cx| {
                    fm.connect_dialog = None;
                    fm.commander.update(cx, |c, cx| {
                        c.connect(remote::path_of(&host, b""));
                        cx.notify();
                    });
                });
                let focus = focus.clone();
                window.defer(cx, move |window, cx| focus.focus(window, cx));
                true
            })
        };
        let cancel = {
            let (me, focus) = (me.clone(), focus.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |fm, _| fm.connect_dialog = None);
                let focus = focus.clone();
                window.defer(cx, move |window, cx| focus.focus(window, cx));
            })
        };
        let connect_button: OnPress = Rc::new({
            let connect = connect.clone();
            move |window, cx| {
                if connect(window, cx) {
                    window.close_dialog(cx);
                }
            }
        });
        let cancel_button: OnPress = Rc::new({
            let cancel = cancel.clone();
            move |window, cx| {
                cancel(window, cx);
                window.close_dialog(cx);
            }
        });
        // Edit: the config in the editor (made if missing). The dialog
        // closes; Ctrl-F again reads the edited file.
        let edit_button: OnPress = Rc::new({
            let (cancel, me) = (cancel.clone(), me.clone());
            move |window, cx| {
                cancel(window, cx);
                window.close_dialog(cx);
                let me = me.clone();
                window.defer(cx, move |window, cx| {
                    let _ = me.update(cx, |fm, cx| fm.edit_ssh_config(window, cx));
                });
            }
        });
        let buttons = ButtonRow::build(
            [
                ("&Edit ~/.ssh/config", edit_button),
                ("Cancel", cancel_button),
                ("Connect", connect_button),
            ],
            2,
            cx,
        );
        buttons.update(cx, |row, _| row.set_apart(1));
        focus_when_open(view.read(cx).field.focus_handle(cx), window, cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let (connect, cancel) = (connect.clone(), cancel.clone());
            themed_dialog(dialog, cx)
                .title("SFTP connect")
                .w(crate::zoom::dialog_width(560.0, cx))
                .close_button(false)
                // Alt-E from the field and the list too.
                .child(dialog_keys(div().child(view.clone()), &buttons, None))
                .footer(buttons.clone())
                // Enter anywhere in the dialog, a double click on a row.
                .on_ok(move |_, window, cx| connect(window, cx))
                .on_cancel(move |_, window, cx| {
                    cancel(window, cx);
                    true
                })
        });
    }

    /// The home folder whose `.ssh/config` the Connect dialog reads.
    fn ssh_home(&self, cx: &App) -> std::path::PathBuf {
        self.ssh_home
            .clone()
            .unwrap_or_else(|| self.commander.read(cx).home().to_path_buf())
    }

    /// The Connect dialog's Edit button, and the command palette's SFTP:
    /// Edit ~/.ssh/config: the config in the editor, made (0600) if missing.
    pub(crate) fn edit_ssh_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        let Some(editor) = configured_editor(Some(focus.clone()), window, cx) else {
            return;
        };
        let opened = ssh_config::ensure_config(&self.ssh_home(cx))
            .and_then(|path| launch::open_in_editor(&editor, &path));
        if let Err(e) = opened {
            show_error("Cannot open editor", e.to_string(), Some(focus), window, cx);
        }
    }
}
