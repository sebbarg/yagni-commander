//! File manager commands that need more than a core `Command`: dialogs (F2,
//! F7, Shift-F4), launching the editor (F4) and quick search.

use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use gpui_kit::component::WindowExt;
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    App, AppContext, ClipboardItem, Context, FocusHandle, Focusable, KeyDownEvent, ParentElement,
    SharedString, Styled, Window,
};
use yagni_commander_core::file_ops::Operation;
use yagni_commander_core::{Command, Commander, EntryKind, Outcome, launch, remote, update};

use super::file_ops::Kind;

use super::FileManager;
use crate::button_row::{ButtonRow, OnPress};
use crate::config_state::CurrentConfig;

/// How often a started opener (Enter on a file) is checked for failure.
pub(crate) const OPENER_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Handles the name typed into a prompt. An error keeps the dialog open.
type Submit =
    dyn Fn(&mut FileManager, &str, &mut Window, &mut Context<FileManager>) -> std::io::Result<()>;

/// Shows the first failure a launch thread sends, in an error box. Polled:
/// a wake-up from another thread panics gpui's test scheduler.
pub(super) fn report_failure(
    failure: std::sync::mpsc::Receiver<String>,
    title: &'static str,
    refocus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut Context<FileManager>,
) {
    cx.spawn_in(window, async move |_, cx| {
        loop {
            cx.background_executor().timer(OPENER_POLL).await;
            match failure.try_recv() {
                Ok(message) => {
                    let _ = cx.update(|window, cx| show_error(title, message, refocus, window, cx));
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    })
    .detach();
}

/// Text of a name prompt.
pub(super) struct Prompt<'a> {
    pub title: &'a str,
    /// Title of the error box shown when submitting fails.
    pub error_title: &'static str,
    pub initial: &'a str,
    /// Byte range of `initial` to preselect.
    pub selection: Range<usize>,
    /// Dialog width in px at the 16 px base (it scales with the UI level).
    pub width: f32,
}

/// Width of a prompt for a name.
pub(super) const PROMPT_WIDTH: f32 = 420.0;

/// Submits the prompt; returns whether the dialog should close.
type Confirm = dyn Fn(&mut Window, &mut App) -> bool;

impl FileManager {
    /// Inside an archive or on a remote folder, a writing command shows
    /// why it can't run. Returns true when refused.
    pub(super) fn refuse_read_only(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let panel = self.active_panel(cx);
        let (title, text) = if panel.in_archive() {
            (
                "Inside an archive",
                yagni_commander_core::archive::IN_ARCHIVE,
            )
        } else if panel.is_remote() {
            (
                "On a remote folder",
                yagni_commander_core::remote::ON_REMOTE,
            )
        } else {
            return false;
        };
        show_error(title, text, Some(self.focus.clone()), window, cx);
        true
    }

    /// Inside an archive, a writing command that also works on a remote
    /// folder shows why it can't run. Returns true when refused.
    pub(super) fn refuse_in_archive(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.active_panel(cx).in_archive() && self.refuse_read_only(window, cx)
    }

    /// In search results, a command that makes a name shows why it can't
    /// run (a name there is a relative path). Returns true when refused.
    pub(super) fn refuse_in_results(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.active_panel(cx).in_results() {
            return false;
        }
        show_error(
            "In search results",
            yagni_commander_core::find::IN_RESULTS,
            Some(self.focus.clone()),
            window,
            cx,
        );
        true
    }

    /// F2: rename the entry under the cursor.
    pub(super) fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) {
            return;
        }
        if self.refuse_in_archive(window, cx) {
            return;
        }
        if self.refuse_in_results(window, cx) {
            return;
        }
        self.end_search(cx);
        let panel = self.active_panel(cx);
        let Some(entry) = panel.cursor_entry().filter(|e| e.kind != EntryKind::Parent) else {
            return;
        };
        let from = entry.name.clone();
        let label = entry.label.clone();
        let dir = panel.path().to_path_buf();
        let stem = stem_range(&label, entry.kind == EntryKind::Dir);
        self.prompt_name(
            Prompt {
                title: "Rename",
                error_title: "Rename failed",
                initial: &label,
                selection: stem,
                width: PROMPT_WIDTH,
            },
            Rc::new(move |this, to, window, cx| {
                if remote::is_remote(&dir) {
                    remote::check_name(to)?;
                    if from == std::ffi::OsStr::new(to) {
                        return Ok(());
                    }
                    let operation = Operation::Rename {
                        from: dir.join(&from),
                        to: dir.join(to),
                    };
                    return this.start_remote_job(Kind::Rename, operation, to.into(), window, cx);
                }
                this.commander.update(cx, |commander, cx| {
                    let result = commander
                        .check_dir(&dir)
                        .and_then(|()| commander.rename(&from, to));
                    cx.notify();
                    result
                })
            }),
            window,
            cx,
        );
    }

    /// F7: create a directory (nested paths like `a/b` allowed).
    pub(super) fn make_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) {
            return;
        }
        if self.refuse_in_archive(window, cx) {
            return;
        }
        if self.refuse_in_results(window, cx) {
            return;
        }
        self.end_search(cx);
        let dir = self.active_panel(cx).path().to_path_buf();
        self.prompt_name(
            Prompt {
                title: "New directory",
                error_title: "Cannot create directory",
                initial: "",
                selection: 0..0,
                width: PROMPT_WIDTH,
            },
            Rc::new(move |this, name, window, cx| {
                if remote::is_remote(&dir) {
                    remote::check_relative(name)?;
                    let operation = Operation::Make {
                        path: dir.join(name),
                        folder: true,
                    };
                    let first = name.split('/').next().unwrap_or(name);
                    return this.start_remote_job(Kind::Make, operation, first.into(), window, cx);
                }
                this.commander.update(cx, |commander, cx| {
                    let result = commander
                        .check_dir(&dir)
                        .and_then(|()| commander.make_directory(name));
                    cx.notify();
                    result
                })
            }),
            window,
            cx,
        );
    }

    /// The hotlist's "Add current folder": asks for a name (the folder's
    /// name, preselected) and appends the entry.
    pub(super) fn add_current_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A remote folder can be added; a folder inside an archive can't.
        if self.active_panel(cx).in_archive() && self.refuse_read_only(window, cx) {
            return;
        }
        if self.config_refused("Hotlist not saved", window, cx) {
            return;
        }
        let path = self.current_folder_entry_path(cx);
        let name = yagni_commander_core::hotlist::default_name(&path);
        self.prompt_name(
            Prompt {
                title: "Add to hotlist",
                error_title: "Cannot add folder",
                initial: &name,
                selection: 0..name.len(),
                width: PROMPT_WIDTH,
            },
            Rc::new(move |this, name, window, cx| {
                let mut list = cx.global::<CurrentConfig>().config.hotlist.clone();
                list.push(yagni_commander_core::config::HotlistEntry {
                    name: name.to_owned(),
                    path: path.clone(),
                });
                this.save_hotlist(list, window, cx);
                Ok(())
            }),
            window,
            cx,
        );
    }

    /// F4: open the entry under the cursor (or the directory, on "..") in
    /// the configured editor.
    pub(super) fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) {
            return;
        }
        if self.refuse_in_archive(window, cx) {
            return;
        }
        self.end_search(cx);
        let panel = self.active_panel(cx);
        if panel.is_remote() {
            // Only a plain file: a folder would be copied whole, and a
            // symlink's copy would point the editor at a local file.
            let plain = panel
                .cursor_entry()
                .is_some_and(|e| e.kind == EntryKind::File && !e.is_symlink);
            if !plain {
                show_error(
                    "Cannot edit file",
                    "Only plain files can be edited on a remote folder.",
                    Some(self.focus.clone()),
                    window,
                    cx,
                );
                return;
            }
            let path = panel.cursor_path();
            self.edit_remote(path, window, cx);
            return;
        }
        let Some(editor) = configured_editor(None, window, cx) else {
            return;
        };
        let path = self.active_panel(cx).cursor_path();
        if let Err(e) = launch::open_in_editor(&editor, &path) {
            show_error("Cannot open editor", e.to_string(), None, window, cx);
        }
    }

    /// Ctrl-Shift-C (also Cmd-Shift-C on macOS): copy only the name of the
    /// entry under the cursor (the panel's folder name, on "..").
    pub(super) fn copy_name(&mut self, cx: &mut Context<Self>) {
        self.copy_part(cx, |path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        });
    }

    /// Ctrl-Alt-C (also Cmd-Alt-C on macOS): copy the folder holding the
    /// entry under the cursor. ".." is listed in the panel's folder, so on
    /// ".." that folder itself (its `cursor_path`), not its parent.
    pub(super) fn copy_folder_path(&mut self, cx: &mut Context<Self>) {
        let on_parent_row = self
            .active_panel(cx)
            .cursor_entry()
            .is_some_and(|entry| entry.kind == EntryKind::Parent);
        self.copy_part(cx, move |path| {
            let dir = if on_parent_row {
                Some(path)
            } else {
                path.parent()
            };
            dir.map(|dir| dir.display().to_string())
        });
    }

    /// Copies `part` of the cursor path, if it has one (`/` has no name and
    /// no parent, though only an empty root listing leaves the cursor there).
    fn copy_part(&mut self, cx: &mut Context<Self>, part: impl FnOnce(&Path) -> Option<String>) {
        if self.active_loading(cx) {
            return;
        }
        self.end_search(cx);
        if let Some(text) = part(&self.active_panel(cx).cursor_path()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            // The clipboard holds other text now.
            self.check_clipboard(cx);
        }
    }

    /// Enter (or a double-click): enters a folder, runs a program, or hands
    /// any other file to the system's opener, which picks the application.
    /// A file on a remote folder gets a box saying why neither works.
    pub(super) fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        let outcome = self.commander.update(cx, |commander, cx| {
            let outcome = commander.execute(Command::Activate);
            cx.notify();
            outcome
        });
        match outcome {
            Outcome::OpenFile(path) => self.open_file(&path, window, cx),
            Outcome::ArchiveFile => self.copy_out_of_archive(true, window, cx),
            Outcome::RemoteFile => show_error(
                "On a remote folder",
                yagni_commander_core::remote::OPEN_ON_REMOTE,
                Some(self.focus.clone()),
                window,
                cx,
            ),
            Outcome::Done => {}
        }
    }

    /// A file for the system's opener only, never run (a copy taken out of
    /// an archive).
    pub(super) fn open_with_opener(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let refocus = Some(self.focus.clone());
        let (failed, failure) = std::sync::mpsc::channel::<String>();
        let (path, opener) = (path.to_path_buf(), self.opener.clone());
        std::thread::spawn(move || {
            let report = failed.clone();
            let started = launch::open_with(&opener, &path, move |message| {
                let _ = report.send(message);
            });
            if let Err(e) = started {
                let _ = failed.send(e.to_string());
            }
        });
        report_failure(failure, "Cannot open file", refocus, window, cx);
    }

    /// A program (see `launch::is_program`) runs in its folder; anything
    /// else goes to the opener. Decided on a thread of its own, since
    /// reading the file's first bytes can hang on a dead mount. Errors come
    /// back through a channel polled like file operations: a wake-up from
    /// another thread would bypass gpui's executor.
    fn open_file(&mut self, path: &std::path::Path, window: &mut Window, cx: &mut Context<Self>) {
        let refocus = Some(self.focus.clone());
        let (failed, failure) = std::sync::mpsc::channel::<String>();
        let (path, opener) = (path.to_path_buf(), self.opener.clone());
        std::thread::spawn(move || {
            let started = if launch::is_program(&path) {
                let dir = path.parent().unwrap_or(&path);
                launch::run_program(&path, dir)
            } else {
                let failed = failed.clone();
                launch::open_with(&opener, &path, move |message| {
                    let _ = failed.send(message);
                })
            };
            if let Err(e) = started {
                let _ = failed.send(e.to_string());
            }
        });
        report_failure(failure, "Cannot open file", refocus, window, cx);
    }

    /// Ctrl-Shift-T: a terminal in the active panel's real folder (an
    /// archive's folder inside one). On a host, a box offers the ssh command
    /// for the folder, to paste into a terminal started in home: telling a
    /// terminal to run a command takes each emulator's own syntax.
    pub(super) fn open_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) {
            return;
        }
        self.end_search(cx);
        if self.active_panel(cx).is_remote() {
            self.offer_ssh_command(window, cx);
            return;
        }
        let dir = self.active_panel(cx).real_dir().to_path_buf();
        self.start_terminal(dir, window, cx);
    }

    /// The box for Ctrl-Shift-T on a host: Copy only, Copy and start
    /// terminal (the default), Cancel.
    fn offer_ssh_command(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        let Some(command) = remote::shell_command(self.active_panel(cx).path()) else {
            let text = "The folder's name is not valid UTF-8, so it can't go into a command.";
            show_error("Cannot open a terminal", text, Some(focus), window, cx);
            return;
        };
        let copy_and_close = {
            let (command, focus) = (command.clone(), focus.clone());
            move |window: &mut Window, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(command.clone()));
                window.close_dialog(cx);
                focus.focus(window, cx);
            }
        };
        let copy_only: OnPress = Rc::new(copy_and_close.clone());
        let this = cx.entity().downgrade();
        let copy_and_start: OnPress = Rc::new(move |window, cx| {
            copy_and_close(window, cx);
            let home = yagni_commander_core::storage::home_dir();
            let _ = this.update(cx, |fm, cx| fm.start_terminal(home, window, cx));
        });
        let cancel: OnPress = Rc::new({
            let focus = focus.clone();
            move |window, cx| {
                window.close_dialog(cx);
                focus.focus(window, cx);
            }
        });
        let buttons = ButtonRow::build(
            [
                ("Copy &only", copy_only),
                ("Copy and start terminal", copy_and_start),
                ("Cancel", cancel),
            ],
            1,
            cx,
        );
        focus_when_open(buttons.focus_handle(cx), window, cx);
        let command = SharedString::from(command);
        use gpui_kit::InteractiveElement;
        window.open_dialog(cx, move |dialog, _, cx| {
            let focus = focus.clone();
            themed_dialog(dialog, cx)
                .title("Open terminal here")
                .w(crate::zoom::dialog_width(520.0, cx))
                .close_button(false)
                .child(
                    gpui_kit::div()
                        .debug_selector(|| "ssh-command".into())
                        .flex()
                        .flex_col()
                        .gap(crate::zoom::rems_from_px(8.0))
                        .child("Copy the ssh command for this folder to the clipboard, and start a new terminal to paste it into?")
                        .child(
                            gpui_kit::div()
                                .font_family(crate::fonts::MONO_FAMILY)
                                .child(command.clone()),
                        ),
                )
                .footer(buttons.clone())
                .on_cancel(move |_, window, cx| {
                    let focus = focus.clone();
                    window.defer(cx, move |window, cx| focus.focus(window, cx));
                    true
                })
        });
    }

    /// Starts the terminal in `dir` (the `terminal` setting, else the
    /// default one), on a thread: finding the terminal stats files, which
    /// could hang on a dead mount.
    fn start_terminal(&self, dir: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let configured = cx.global::<CurrentConfig>().config.terminal.clone();
        let command = configured.or_else(|| self.terminal.clone());
        let (failed, failure) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            if let Err(e) = yagni_commander_core::terminal::open_terminal(command.as_deref(), &dir)
            {
                let _ = failed.send(e.to_string());
            }
        });
        let refocus = Some(self.focus.clone());
        report_failure(failure, "Cannot open a terminal", refocus, window, cx);
    }

    /// Shift-F4: create a file (or pick an existing one) and open it in the
    /// editor. Asks for the name only if an editor is configured.
    pub(super) fn edit_new_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) {
            return;
        }
        if self.refuse_in_archive(window, cx) {
            return;
        }
        if self.refuse_in_results(window, cx) {
            return;
        }
        self.end_search(cx);
        let Some(editor) = configured_editor(None, window, cx) else {
            return;
        };
        let dir = self.active_panel(cx).path().to_path_buf();
        self.prompt_name(
            Prompt {
                title: "Edit new file",
                error_title: "Cannot edit file",
                initial: "",
                selection: 0..0,
                width: PROMPT_WIDTH,
            },
            Rc::new(move |this, name, window, cx| {
                if remote::is_remote(&dir) {
                    remote::check_relative(name)?;
                    let path = dir.join(name);
                    let operation = Operation::Make {
                        path: path.clone(),
                        folder: false,
                    };
                    let first = name.split('/').next().unwrap_or(name);
                    this.start_remote_job(Kind::Make, operation, first.into(), window, cx)?;
                    if let Some(running) = &mut this.job {
                        running.then_edit = Some(path);
                    }
                    return Ok(());
                }
                let path = this.commander.update(cx, |commander, cx| {
                    let result = commander
                        .check_dir(&dir)
                        .and_then(|()| commander.create_file(name));
                    cx.notify();
                    result
                })?;
                launch::open_in_editor(&editor, &path)
            }),
            window,
            cx,
        );
    }

    /// F3 (or Enter, `open`) on a file inside an archive: a private copy for
    /// the viewer or the system's opener. Only files: a symlink entry is
    /// refused.
    fn copy_out_of_archive(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (title, refusal) = if open {
            (
                "Cannot open file",
                "Only files can be opened inside an archive.",
            )
        } else {
            (
                "Cannot view file",
                "Only files can be viewed inside an archive.",
            )
        };
        let refused = self
            .active_panel(cx)
            .cursor_entry()
            .is_some_and(|e| e.is_symlink);
        let result = if refused {
            Err(std::io::Error::other(refusal))
        } else {
            self.view_in_archive(open, window, cx)
        };
        if let Err(e) = result {
            show_error(title, e.to_string(), Some(self.focus.clone()), window, cx);
        }
    }

    /// F3: view the file under the cursor in a new window. Directories and
    /// ".." do nothing; files that can't be viewed (FIFOs, devices,
    /// unreadable files) show an error.
    pub(super) fn view_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) {
            return;
        }
        self.end_search(cx);
        let panel = self.active_panel(cx);
        if panel
            .cursor_entry()
            .is_none_or(|e| e.kind != EntryKind::File)
        {
            return;
        }
        if panel.in_archive() {
            self.copy_out_of_archive(false, window, cx);
            return;
        }
        if panel.is_remote() {
            let refused = panel.cursor_entry().is_some_and(|e| e.is_symlink);
            let result = if refused {
                Err(std::io::Error::other(
                    "Symlinks can't be viewed on a remote folder yet.",
                ))
            } else {
                self.view_remote(window, cx)
            };
            if let Err(e) = result {
                show_error(
                    "Cannot view file",
                    e.to_string(),
                    Some(self.focus.clone()),
                    window,
                    cx,
                );
            }
            return;
        }
        let path = panel.cursor_path();
        // A results panel's text search: the viewer opens at its match.
        let text = panel.results().and_then(|r| r.text.clone());
        let album = panel.album();
        let main = window.window_bounds();
        if let Err(e) = crate::viewer_view::open(path.clone(), &path, main, None, text, album, cx) {
            show_error(
                "Cannot view file",
                e.to_string(),
                Some(self.focus.clone()),
                window,
                cx,
            );
        }
    }

    /// Printable characters typed without modifiers start or extend a quick
    /// search: the cursor jumps to the first name starting with the typed
    /// text, shown in a box in the panel footer. Unmatched keys are ignored.
    pub(super) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
            return;
        }
        let mut chars = keystroke.key_char.as_deref().unwrap_or_default().chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return;
        };
        if !Commander::search_accepts(ch) {
            return;
        }
        self.notice = None;
        self.commander.update(cx, |commander, cx| {
            if commander.search_type(ch) {
                cx.notify();
            }
        });
        cx.stop_propagation();
    }

    /// A dialog with a text field. Enter or OK submits; Escape or Cancel
    /// closes. Focus returns to the panels when the dialog closes. Enter needs
    /// no handling here: the dialog maps it to OK.
    pub(super) fn prompt_name(
        &mut self,
        prompt: Prompt,
        submit: Rc<Submit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input =
            cx.new(|cx| InputState::new(window, cx).default_value(prompt.initial.to_owned()));
        input.update(cx, |state, cx| {
            state.set_selected_range(prompt.selection, cx)
        });

        let this = cx.entity().downgrade();
        let error_title = prompt.error_title;
        let confirm: Rc<Confirm> = Rc::new({
            let input = input.clone();
            move |window, cx| {
                let name = input.read(cx).value().to_string();
                let result = this
                    .update(cx, |this, cx| submit(this, &name, window, cx))
                    .unwrap_or(Ok(()));
                match result {
                    Ok(()) => true,
                    Err(e) => {
                        let field = input.read(cx).focus_handle(cx);
                        show_error(error_title, e.to_string(), Some(field), window, cx);
                        false
                    }
                }
            }
        });

        // Opening the dialog moves focus to it, so focus the field afterwards.
        window.defer(cx, {
            let input = input.clone();
            move |window, cx| input.update(cx, |state, cx| state.focus(window, cx))
        });

        let focus = self.focus.clone();
        let ok: OnPress = Rc::new({
            let (confirm, focus) = (confirm.clone(), focus.clone());
            move |window, cx| {
                if confirm(window, cx) {
                    window.close_dialog(cx);
                    focus.focus(window, cx);
                }
            }
        });
        let cancel: OnPress = Rc::new({
            let focus = focus.clone();
            move |window, cx| {
                window.close_dialog(cx);
                focus.focus(window, cx);
            }
        });
        let buttons = ButtonRow::build([("Cancel", cancel), ("OK", ok)], 1, cx);

        let title = SharedString::from(prompt.title.to_owned());
        let width = prompt.width;
        window.open_dialog(cx, move |dialog, _, cx| {
            let confirm = confirm.clone();
            let focus_ok = focus.clone();
            let focus_cancel = focus.clone();
            themed_dialog(dialog, cx)
                .title(title.clone())
                .w(crate::zoom::dialog_width(width, cx))
                // Like every other dialog: Escape and Cancel close it, and
                // the button would be a tab stop.
                .close_button(false)
                .child(dialog_field(&input))
                .footer(buttons.clone())
                // Enter in the text field.
                .on_ok(move |_, window, cx| {
                    let done = confirm(window, cx);
                    if done {
                        focus_ok.focus(window, cx);
                    }
                    done
                })
                .on_cancel(move |_, window, cx| {
                    focus_cancel.focus(window, cx);
                    true
                })
        });
    }
}

/// The `editor` setting, or an error box saying it is missing (focus goes to
/// `refocus` when it closes).
pub(crate) fn configured_editor(
    refocus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> Option<String> {
    let editor = cx.global::<CurrentConfig>().config.editor.clone();
    if editor.is_none() {
        show_error(
            "Cannot open editor",
            "No editor configured: set `editor` in config.toml.",
            refocus,
            window,
            cx,
        );
    }
    editor
}

/// A prompt that comes up by itself (an ssh question, a remote file
/// changed, a failed upload) while the user works in another window: ask
/// the window system to bring this one forward. Wayland compositors decide;
/// Hyprland marks the window urgent unless `misc:focus_on_activate` is on,
/// KDE flashes its taskbar entry.
pub(crate) fn ask_for_attention(window: &Window) {
    if !window.is_window_active() {
        window.activate_window();
    }
}

/// Every dialog's builder starts here: gpui-component's `Dialog` paints its
/// own background and then applies ours, so this one wins (`dialog_bg`).
pub(crate) fn themed_dialog(dialog: Dialog, cx: &App) -> Dialog {
    // No slide-in or fade (owner, 2026-10-29): a dialog opens and closes in
    // one frame. Other animations keep running.
    dialog
        .entrance(gpui_kit::component::dialog::DialogEntrance::None)
        .bg(crate::theme::Theme::get(cx).colors.dialog_bg)
}

/// The About box's band: a short accent bar sliding back and forth under
/// the text, so a glance shows animations run while dialogs don't.
fn about_sweep(cx: &App) -> gpui_kit::AnyElement {
    use gpui_kit::{
        Animation, AnimationExt, InteractiveElement, IntoElement, ParentElement, Styled, bounce,
        ease_in_out, relative,
    };
    const BAR: f32 = 0.25;
    let accent = crate::theme::Theme::get(cx).colors.accent;
    gpui_kit::div()
        .relative()
        .w_full()
        .h(crate::zoom::rems_from_px(3.0))
        .mt(crate::zoom::rems_from_px(8.0))
        .overflow_hidden()
        .child(
            gpui_kit::div()
                .debug_selector(|| "about-sweep".into())
                .absolute()
                .top_0()
                .h_full()
                .w(relative(BAR))
                .rounded_full()
                .bg(accent)
                .with_animation(
                    "about-sweep",
                    Animation::new(std::time::Duration::from_secs(3))
                        .repeat()
                        .with_easing(bounce(ease_in_out)),
                    move |bar, delta| bar.left(relative((1.0 - BAR) * delta)),
                ),
        )
        .into_any_element()
}

/// A centered, modal error box that stays until dismissed (button, Enter or
/// Escape). Focus goes to `refocus` afterwards, e.g. back into a prompt's
/// text field so the user can correct the input.
pub(crate) fn show_error(
    title: &'static str,
    message: impl Into<SharedString>,
    refocus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    show_message(title, message, "Dismiss", refocus, window, cx);
}

/// A centered, modal message box with one `button`, like [`show_error`].
pub(crate) fn show_message(
    title: &'static str,
    message: impl Into<SharedString>,
    button: &'static str,
    refocus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    let message = message.into();
    // Ctrl-C copies the title and the text, e.g. for a bug report.
    let copied = format!("{title}\n{message}");
    show_message_box(title, message, copied, 420.0, button, refocus, window, cx);
}

/// A [`show_message`] box `width` px wide whose Ctrl-C copies `copied`,
/// which may say more than the box shows.
#[allow(clippy::too_many_arguments)]
pub(super) fn show_message_box(
    title: &'static str,
    message: SharedString,
    copied: String,
    width: f32,
    button: &'static str,
    refocus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    let body = move |_: &mut App| gpui_kit::IntoElement::into_any_element(message.clone());
    show_box(title, body, copied, width, button, refocus, window, cx);
}

/// A [`show_message_box`] whose body `body` builds, for more than text.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_box(
    title: &'static str,
    body: impl Fn(&mut App) -> gpui_kit::AnyElement + 'static,
    copied: String,
    width: f32,
    button: &'static str,
    refocus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    show_box_with(
        title, body, copied, width, None, button, refocus, window, cx,
    );
}

/// A [`show_box`] with another button, `extra`, at the left of `button`.
/// `button` closes the box and stays the default.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_box_with(
    title: &'static str,
    body: impl Fn(&mut App) -> gpui_kit::AnyElement + 'static,
    copied: String,
    width: f32,
    extra: Option<(&'static str, OnPress)>,
    button: &'static str,
    refocus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    // After the dialog stack has finished restoring focus.
    let restore = move |refocus: &Option<FocusHandle>, window: &mut Window, cx: &mut App| {
        if let Some(focus) = refocus.clone() {
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
    };
    let dismiss: OnPress = Rc::new({
        let refocus = refocus.clone();
        move |window, cx| {
            window.close_dialog(cx);
            restore(&refocus, window, cx);
        }
    });
    let buttons = match extra {
        Some(extra) => {
            let row = ButtonRow::build([extra, (button, dismiss)], 1, cx);
            row.update(cx, |row, _| row.set_apart(1));
            row
        }
        None => ButtonRow::build([(button, dismiss)], 0, cx),
    };
    buttons.update(cx, |row, _| row.set_copy_text(copied));
    focus_when_open(buttons.focus_handle(cx), window, cx);
    window.open_dialog(cx, move |dialog, _, cx| {
        let refocus = refocus.clone();
        themed_dialog(dialog, cx)
            .title(title)
            .w(crate::zoom::dialog_width(width, cx))
            .close_button(false)
            .child(body(cx))
            .footer(buttons.clone())
            .on_cancel(move |_, window, cx| {
                restore(&refocus, window, cx);
                true
            })
    });
}

/// Focuses a text field with its text selected (Alt and its label's letter).
pub(crate) fn select_field(
    input: &gpui_kit::Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |state, cx| {
        let len = state.value().len();
        state.set_selected_range(0..len, cx);
        state.focus(window, cx);
    });
}

/// A one-line text field. gpui-component's default input is 32 px tall
/// with 8 px vertical padding and a 1 px border, which leaves 14 px for a
/// 20 px text line and cuts off descenders (g, j, p, q, y). 5 px padding
/// leaves exactly one line.
pub(crate) fn text_field(state: &gpui_kit::Entity<InputState>) -> Input {
    use gpui_kit::Styled;
    Input::new(state).py(crate::zoom::rems_from_px(5.0))
}

/// A [`text_field`] at the top or bottom of a dialog body. The body clips
/// its children and has no vertical padding, and gpui-component draws the
/// focus ring 3 px outside the field, so the field needs room above and
/// below or the ring is cut off.
pub(crate) fn dialog_field(state: &gpui_kit::Entity<InputState>) -> gpui_kit::Div {
    dialog_input(text_field(state))
}

/// [`dialog_field`] around a field already built, for one with options.
pub(crate) fn dialog_input(field: Input) -> gpui_kit::Div {
    use gpui_kit::{InteractiveElement, ParentElement, Styled};
    gpui_kit::div()
        .debug_selector(|| "prompt-field".into())
        .py(crate::zoom::rems_from_px(4.0))
        .child(field)
}

/// A [`dialog_field`] for a password: the text is masked (set
/// `InputState::masked(true)` on the state) and a button shows or hides it.
pub(crate) fn dialog_password_field(state: &gpui_kit::Entity<InputState>) -> gpui_kit::Div {
    use gpui_kit::{ParentElement, Styled};
    gpui_kit::div()
        .py(crate::zoom::rems_from_px(4.0))
        .child(text_field(state).mask_toggle())
}

/// The About box's text, which Ctrl-C copies; the box shows its last
/// line, the repository, as a link.
pub(super) fn about_text() -> String {
    format!(
        "yagni-commander {}\nA dual-pane file manager.\n{}",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY")
    )
}

impl FileManager {
    /// The menu's About item.
    /// Help > Go to config file: the active panel shows the config file's
    /// folder with the cursor on it. Also while the file is broken, since
    /// that is when it needs editing.
    pub(super) fn go_to_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = cx.global::<CurrentConfig>().path.clone();
        self.go_to_app_file(path, "No config folder found", window, cx);
    }

    /// Help > Go to operation log: the newest log file, else the state
    /// file (the log is off or has written nothing yet).
    pub(super) fn go_to_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = (self.log_dir.as_deref())
            .and_then(yagni_commander_core::oplog::newest)
            .or_else(|| self.state_file.clone());
        self.go_to_app_file(path, "No state folder found", window, cx);
    }

    fn go_to_app_file(
        &mut self,
        path: Option<std::path::PathBuf>,
        missing: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = path else {
            let refocus = Some(self.focus.clone());
            show_error("Cannot go there", missing, refocus, window, cx);
            return;
        };
        self.notice = None;
        self.commander.update(cx, |c, cx| {
            c.go_to_file(&path);
            cx.notify();
        });
    }

    pub(super) fn about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_search(cx);
        let refocus = Some(self.focus.clone());
        let title = "About yagni-commander";
        let text = about_text();
        let copied = format!("{title}\n{text}");
        let body = move |cx: &mut App| {
            use gpui_kit::component::link::Link;
            use gpui_kit::{InteractiveElement, IntoElement};
            let (lines, url) = text.rsplit_once('\n').unwrap_or((&text, ""));
            gpui_kit::div()
                .child(lines.to_owned())
                // A click opens the browser.
                .child(
                    gpui_kit::div().flex().child(
                        Link::new("about-link").href(url.to_owned()).child(
                            gpui_kit::div()
                                .debug_selector(|| "about-link".into())
                                .child(url.to_owned()),
                        ),
                    ),
                )
                .child(about_sweep(cx))
                .into_any_element()
        };
        show_box(title, body, copied, 420.0, "OK", refocus, window, cx);
    }
}

impl FileManager {
    /// Help > Check for updates and the update button's click (a newer
    /// release may be out since the button appeared): a box says
    /// "Checking for updates..." while GitHub is asked on a thread of its
    /// own, then gives way to what the check found: an offer to install a
    /// newer release, the latest version, or why it couldn't tell. Cancel
    /// (or Escape) drops the answer.
    pub(super) fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_search(cx);
        if self.checking_updates {
            return;
        }
        self.checking_updates = true;
        self.update_check += 1;
        let id = self.update_check;
        let (tx, rx) = std::sync::mpsc::channel();
        let url = self.update_url.clone();
        std::thread::spawn(move || {
            let _ = tx.send(yagni_commander_core::update::check(&url));
        });
        self.show_checking(window, cx);
        // Polled: a wake-up from another thread panics gpui's test scheduler.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(OPENER_POLL).await;
                let result = match rx.try_recv() {
                    Ok(result) => result,
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Err("The check stopped unexpectedly.".into())
                    }
                };
                let _ = this.update_in(cx, |this, window, cx| {
                    // Cancelled: the box is gone, and maybe a new check runs.
                    if this.update_check != id {
                        return;
                    }
                    this.checking_updates = false;
                    window.close_dialog(cx);
                    // After the checking box's close has run.
                    let this = cx.entity().downgrade();
                    window.defer(cx, move |window, cx| {
                        let _ = this
                            .update(cx, |this, cx| this.checked_for_updates(result, window, cx));
                    });
                });
                break;
            }
        })
        .detach();
    }

    /// The box while a check runs: its text and a Cancel button.
    fn show_checking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::InteractiveElement;
        let this = cx.entity().downgrade();
        let focus = self.focus.clone();
        // Leaves the check to finish unheard; true if it was still running.
        let stop = move |cx: &mut App| {
            this.update(cx, |this, _| {
                let running = this.checking_updates;
                this.checking_updates = false;
                this.update_check += 1;
                running
            })
            .unwrap_or(false)
        };
        let cancel: OnPress = Rc::new({
            let stop = stop.clone();
            let focus = focus.clone();
            move |window, cx| {
                if stop(cx) {
                    window.close_dialog(cx);
                    let focus = focus.clone();
                    window.defer(cx, move |window, cx| focus.focus(window, cx));
                }
            }
        });
        let buttons = ButtonRow::build([("Cancel", cancel)], 0, cx);
        focus_when_open(buttons.focus_handle(cx), window, cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let stop = stop.clone();
            let focus = focus.clone();
            themed_dialog(dialog, cx)
                .title("Check for updates")
                .w(crate::zoom::dialog_width(460.0, cx))
                .close_button(false)
                .overlay_closable(false)
                .child(
                    gpui_kit::div()
                        .debug_selector(|| "update-checking".into())
                        .child("Checking for updates..."),
                )
                .footer(buttons.clone())
                // Enter belongs to the Cancel button, never the dialog's OK.
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    stop(cx);
                    let focus = focus.clone();
                    window.defer(cx, move |window, cx| focus.focus(window, cx));
                    true
                })
        });
    }

    /// A newer release is offered like the update button's click (which
    /// shows the install link for a copy that can't replace itself), and
    /// the button shows it from now on; any other answer is shown in a box.
    fn checked_for_updates(
        &mut self,
        result: Result<update::Check, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(update::Check::Available { latest, .. }) => {
                self.updates.available = Some(latest);
                cx.notify();
                self.offer_update(window, cx);
            }
            Ok(update::Check::UpToDate(_)) => {
                self.updates.available = None;
                cx.notify();
                self.show_update_check(result, window, cx);
            }
            Err(_) => self.show_update_check(result, window, cx),
        }
    }

    pub(super) fn show_update_check(
        &mut self,
        result: Result<update::Check, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let refocus = Some(self.focus.clone());
        let title = "Check for updates";
        match result {
            Err(e) => show_error("Cannot check for updates", e, refocus, window, cx),
            Ok(update::Check::UpToDate(current)) => {
                let text = format!("yagni-commander {current} is the latest version.");
                show_message(title, text, "OK", refocus, window, cx);
            }
            Ok(update::Check::Available { latest, current }) => {
                let text = available_text(latest, current);
                let copied = format!("{title}\n{text}\n{}", update::INSTALL_URL);
                let body = move |_: &mut App| {
                    use gpui_kit::component::link::Link;
                    use gpui_kit::{InteractiveElement, IntoElement};
                    let url = update::INSTALL_URL;
                    gpui_kit::div()
                        .child(text.clone())
                        // A click opens the browser.
                        .child(
                            gpui_kit::div().flex().child(
                                Link::new("install-link").href(url).child(
                                    gpui_kit::div()
                                        .debug_selector(|| "install-link".into())
                                        .child(url),
                                ),
                            ),
                        )
                        .into_any_element()
                };
                show_box(title, body, copied, 460.0, "OK", refocus, window, cx);
            }
        }
    }
}

/// The text of the box that says a newer version is out; the install link
/// follows it.
pub(super) fn available_text(latest: update::Version, current: update::Version) -> String {
    format!("yagni-commander {latest} is available (you have {current}). To install it:")
}

/// Opening a dialog moves focus to the dialog itself; this moves it on to
/// `handle` (typically the dialog's button row) once the dialog is open.
pub(crate) fn focus_when_open(handle: FocusHandle, window: &mut Window, cx: &mut App) {
    window.defer(cx, move |window, cx| handle.focus(window, cx));
}

/// The part of a name to preselect for renaming: everything before the last
/// extension for files (like TC), the whole name for directories and for
/// names like `.bashrc` that are all extension.
pub(super) fn stem_range(name: &str, is_dir: bool) -> Range<usize> {
    match name.rfind('.') {
        Some(dot) if !is_dir && dot > 0 => 0..dot,
        _ => 0..name.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::stem_range;

    #[test]
    fn stem_excludes_last_extension_of_files_only() {
        assert_eq!(stem_range("report.final.pdf", false), 0..12);
        assert_eq!(stem_range("Makefile", false), 0..8);
        assert_eq!(stem_range(".bashrc", false), 0..7);
        assert_eq!(stem_range("archive.d", true), 0..9);
        assert_eq!(stem_range("æble.txt", false), 0.."æble".len());
    }
}
