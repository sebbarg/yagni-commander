//! The root view: two panels side by side with a draggable divider, a status
//! line, and the keyboard actions that drive the shared [`Commander`].

use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, Modifiers, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, SharedString, Subscription, Window, anchored, deferred, div,
    prelude::*, px, relative,
};
use std::path::PathBuf;
use std::sync::Arc;

use yagni_commander_core::{
    Command, Commander, Config, Setting, Side, SortKey, Step, config, oplog,
};

mod askpass;
mod clipboard;
pub(crate) mod commands;
mod connect;
mod drag_drop;
mod file_ops;
mod find;
mod git;
mod history;
mod loads;
mod open_with;
mod palette;
mod properties;
pub(crate) mod remote_edit;
mod select;
pub(crate) mod self_update;
mod shared_clip;
mod sizes;
mod space;
mod watch;

use crate::actions::{
    About, Activate, AddToHotlist, Back, CancelSearch, CheckForUpdates, CloseTab, CommandPalette,
    CompareContents, ConfigureHotlist, ConfigureUserCommands, Connect, Copy, CopyFiles,
    CopyFolderPath, CopyHere, CopyName, CountFolderSizes, CursorDown, CursorEnd, CursorHome,
    CursorUp, CutFiles, CycleTheme, Delete, DeselectAll, DeselectGroup, DeselectSameExtension,
    DirectoryHotlist, Edit, EditNewFile, EditSshConfig, Extract, FILE_MANAGER_CONTEXT, FindFiles,
    FolderHistory, Forward, GoToConfig, GoToLog, GoUp, InvertSelection, MakeDirectory, MenuAlt,
    MountsLeft, MountsRight, Move, NewTab, NextTab, OpenMenu, OpenSettings, OpenTerminal, OpenWith,
    Pack, PageDown, PageUp, PasteFiles, PrevTab, PushSharedClipboard, Reload, Rename, SearchNext,
    SearchPrev, SelectAll, SelectDown, SelectEnd, SelectGroup, SelectHome, SelectPageDown,
    SelectPageUp, SelectSameExtension, SelectUp, SharedClipboard, ShowProperties, SortByModified,
    SortByName, SortByOwner, SortByPermissions, SortBySize, SwapPanels, SwitchPanel,
    SyncOtherPanel, ToggleAndDown, ToggleHidden, ToggleMenu, ToggleSelection, Trash, UserCommands,
    View, ZoomIn, ZoomOut, ZoomReset,
};
use crate::app_state::AppState;
use crate::config_state::CurrentConfig;
use crate::hotlist_popup::{self, HotlistEvent, HotlistPopup};
use crate::menu_bar::{self, MenuBar};
use crate::menus::{self, MenuState};
use crate::mounts_popup::{MountsEvent, MountsPopup};
use crate::panel_view::{ABOVE_TABS, PanelEvent, PanelView};
use crate::theme::Theme;
use crate::zoom::{Zoom, rems_from_px, scaled};

/// The hotlist and mounts popups' distance from the panel's left and from the bottom of
/// its path header. One value, so the gap looks the same on both sides.
const POPUP_INSET: f32 = 9.0;

const PADDING: f32 = 6.0;
const DIVIDER_WIDTH: f32 = 6.0;
const STATUS_HEIGHT: f32 = 30.0;
/// An Alt press this soon after the window became active is the tail of a
/// window switch, never a lone Alt for the menu.
const ALT_AFTER_ACTIVATION: std::time::Duration = std::time::Duration::from_millis(200);
/// Rows to page by before the list has been laid out.
const FALLBACK_PAGE_ROWS: usize = 20;

/// Runs a command against the commander and notifies its observers.
pub fn execute(commander: &Entity<Commander>, command: Command, cx: &mut App) {
    commander.update(cx, |commander, cx| {
        // Enter on a file does nothing yet, so the outcome is ignored.
        let _ = commander.execute(command);
        cx.notify();
    });
}

/// The active panel's path, then the app name.
fn window_title(commander: &Commander) -> String {
    let path = commander.panel(commander.active()).path();
    format!("{} - yagni-commander", path.display())
}

/// The status line's key hint: the quick search's keys while its box is open.
fn hint_text(searching: bool) -> &'static str {
    if searching {
        "←→ previous/next match · Enter open · Escape close"
    } else {
        "Tab switch · ↑↓ move · Enter open · Backspace up"
    }
}

/// The open mounts dropdown and the side it belongs to.
pub(crate) struct OpenMounts {
    pub side: Side,
    pub popup: Entity<MountsPopup>,
    _subscriptions: Vec<Subscription>,
}

/// The open hotlist or user commands popup and the side it belongs to.
pub(crate) struct OpenHotlist {
    /// The user commands (Ctrl-S), whose "paths" are commands.
    pub commands: bool,
    pub side: Side,
    pub popup: Entity<HotlistPopup>,
    _subscriptions: Vec<Subscription>,
}

pub struct FileManager {
    commander: Entity<Commander>,
    left: Entity<PanelView>,
    right: Entity<PanelView>,
    pub(crate) focus: FocusHandle,
    /// Left panel's share of the width, changed by dragging the divider.
    split_ratio: f32,
    dragging_split: bool,
    /// One-off message (e.g. a config problem) shown in the status line until
    /// the next command.
    notice: Option<SharedString>,
    /// The copy, move or trash operation in progress.
    job: Option<file_ops::RunningJob>,
    /// The files Ctrl-C or Ctrl-X took, for Ctrl-V.
    clipboard: Option<clipboard::FileClipboard>,
    /// Id of the last Ctrl-C or Ctrl-X.
    next_clipboard: u64,
    /// What F8 uses. Tests replace it so they never touch the real trash.
    trash: yagni_commander_core::file_ops::TrashFn,
    /// The terminal Ctrl-Shift-T starts without a `terminal` setting;
    /// `None` finds the default one. Tests replace it so they never start
    /// a real terminal.
    pub(crate) terminal: Option<String>,
    /// The program Enter on a file runs with its path (xdg-open, open).
    /// Tests replace it so they never start a real application.
    pub(crate) opener: String,
    /// Where Help > Check for updates asks for the latest release. Tests
    /// point it at a local server, never at GitHub.
    pub(crate) update_url: String,
    /// A check for updates is running: another press waits for it.
    checking_updates: bool,
    /// The running check's number: a cancelled one's answer is dropped.
    update_check: usize,
    /// The startup check's state and the update itself (`self_update.rs`).
    pub(crate) updates: self_update::Updates,
    /// Runs directory reads; `None` reads them inline (tests).
    load: Option<loads::LoadFn>,
    /// Directory reads in progress.
    loads: Vec<loads::RunningLoad>,
    /// Whether the timer that collects their results is running.
    polling_loads: bool,
    /// How long the last quiet re-read of each folder took, and when it
    /// ended (see `loads::rest`).
    quiet_reads: std::collections::HashMap<PathBuf, (std::time::Instant, std::time::Duration)>,
    /// Watches each panel's folder (left, right); `None` in tests, which
    /// report changes through `changes` by hand.
    watchers: Option<[yagni_commander_core::watch::PanelWatcher; 2]>,
    /// The folder each watcher was last pointed at. Watchers aren't tied
    /// to a side: their reports name the folder.
    watched: [Option<PathBuf>; 2],
    /// The Git branch in the path headers.
    git: git::Heads,
    /// Free space being asked for after the window got focus.
    space: space::SpaceLookups,
    /// Where the watchers report changes; tests report through it by hand.
    #[cfg(test)]
    changes: futures::channel::mpsc::UnboundedSender<yagni_commander_core::watch::Report>,
    /// Watches the config file's folder, for changes made by another
    /// instance or an editor; `None` in tests, which call
    /// `config_changed`.
    config_watcher: Option<yagni_commander_core::watch::PanelWatcher>,
    /// The open settings dialog's view.
    pub(crate) settings: Option<Entity<crate::settings_dialog::SettingsView>>,
    /// The keys the open settings dialog changed, for its Cancel.
    pub(crate) settings_keys: Vec<&'static str>,
    /// Where the operation log goes. Tests replace it.
    pub(crate) log_dir: Option<PathBuf>,
    /// The state file, for Help > Go to operation log without a log file.
    /// Tests replace it.
    pub(crate) state_file: Option<PathBuf>,
    /// Where F3 and F4 put their private copies (archive entries, remote
    /// files): this run's folder in the system's temp folder, set by `main`.
    /// Tests replace it.
    pub(crate) temp_dir: Option<PathBuf>,
    /// The open Properties box.
    pub(crate) info: Option<properties::RunningInfo>,
    /// Id of the last Properties box opened.
    next_info: u64,
    /// The in-window menu bar; `None` on macOS, which has the native one.
    menu_bar: Option<Entity<MenuBar>>,
    /// Whether files drag and drop (`drag_drop::SUPPORTED`); else a drop
    /// says it doesn't.
    drag_and_drop: bool,
    /// The find dialog's view, kept after it closes (Alt-F7 reopens it
    /// with the last search).
    pub(crate) find: Option<Entity<crate::find_dialog::FindDialog>>,
    /// The open Ctrl-D popup.
    pub(crate) hotlist: Option<OpenHotlist>,
    /// The open mounts dropdown (Alt-F1/Alt-F2).
    pub(crate) mounts: Option<OpenMounts>,
    /// The open folder history (Alt-Down), the mounts popup over the
    /// tab's places.
    pub(crate) history: Option<OpenMounts>,
    /// The last mask Num+ or Num- used, for the next prompt.
    pub(crate) last_mask: String,
    /// The folder sizes being counted (Alt-Shift-Enter).
    pub(crate) sizes: Option<sizes::RunningSizes>,
    /// Id of the last count started; an older one's results are dropped.
    next_sizes: u64,
    /// The mounts dropdown's entries in place of the system's (app tests).
    pub(crate) places: Option<Vec<yagni_commander_core::mounts::Place>>,
    /// The open Open with popup (Shift-Enter).
    pub(crate) open_with: Option<open_with::OpenApps>,
    /// The shared clipboard: its open list, its last word for the status
    /// line, and what app tests replace.
    pub(crate) shared: shared_clip::SharedClip,
    /// Finds the applications in place of the system's lookup (app tests).
    pub(crate) apps_lookup: Option<open_with::Lookup>,
    /// Id of the last Open with lookup; an older one's result is dropped.
    next_lookup: u64,
    /// The open hotlist Configure dialog's view.
    pub(crate) hotlist_dialog: Option<Entity<crate::hotlist_dialog::HotlistDialog>>,
    pub(crate) connect_dialog: Option<Entity<crate::connect_dialog::ConnectDialog>>,
    /// The open command palette's view.
    pub(crate) palette: Option<Entity<crate::command_palette::Palette>>,
    /// Remote files open in the editor, uploaded on each save.
    pub(crate) edited: Vec<remote_edit::Edited>,
    /// The watch over `edited` is running.
    edit_watch: bool,
    /// ssh questions open. Their dialogs are on top: a job's own dialogs
    /// (progress, conflicts, its end) wait, since dialogs close from the top.
    pub(crate) asking: std::rc::Rc<std::cell::Cell<usize>>,
    /// The home folder whose `.ssh/config` the Connect dialog reads; `None`
    /// is the commander's home. App tests point it at a temporary folder.
    pub(crate) ssh_home: Option<PathBuf>,
    /// What the menus' check marks show; `None` before the first update.
    menu_state: Option<MenuState>,
    /// Alt went down alone and no mouse click or window switch followed (see
    /// [`Self::menu_alt`]).
    alt_armed: bool,
    /// When the window last became active or inactive (`None` before that).
    activated_at: Option<std::time::Instant>,
    _subscriptions: Vec<Subscription>,
}

impl FileManager {
    pub fn new(
        commander: Entity<Commander>,
        notice: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::columns::measure(window, cx);
        let focus = cx.focus_handle();
        let left = cx.new(|cx| PanelView::new(commander.clone(), Side::Left, focus.clone(), cx));
        let right = cx.new(|cx| PanelView::new(commander.clone(), Side::Right, focus.clone(), cx));
        window.focus(&focus, cx);
        let menu_bar = cfg!(not(target_os = "macos"))
            .then(|| cx.new(|_| MenuBar::new(Vec::new(), focus.clone())));

        let this = cx.weak_entity();
        // App-wide, so the keys work in viewer windows and over dialogs too,
        // where no FileManager handler is on the dispatch path.
        let main = window.window_handle();
        App::on_action(cx, {
            let this = this.clone();
            move |_: &CycleTheme, cx: &mut App| {
                let Some(view) = this.upgrade() else { return };
                if let Err((title, message)) = view.update(cx, |this, cx| this.cycle_theme(cx)) {
                    // Deferred: the window is still dispatching the keys, so
                    // it can't be updated from here.
                    let target = cx.active_window().unwrap_or(main);
                    cx.defer(move |cx| {
                        let _ = target.update(cx, |_, window, cx| {
                            commands::show_error(title, message, None, window, cx)
                        });
                    });
                }
            }
        });
        // Ctrl-K Ctrl-C, from any window: errors show where it was pressed.
        App::on_action(cx, {
            let this = this.clone();
            move |_: &PushSharedClipboard, cx: &mut App| {
                let Some(view) = this.upgrade() else { return };
                let target = cx.active_window();
                // Deferred: the window is still dispatching the keys.
                cx.defer(move |cx| {
                    let _ = main.update(cx, |_, window, cx| {
                        view.update(cx, |this, cx| this.push_shared(target, window, cx))
                    });
                });
            }
        });
        let mut subscriptions = vec![
            cx.observe_in(&commander, window, |this, commander, window, cx| {
                this.start_loads(window, cx);
                this.watch_panels(cx);
                this.sync_git(cx);
                AppState::remember_panels(&commander, cx);
                this.update_title(window, cx);
                this.update_menus(cx);
                cx.notify();
            }),
            cx.observe_window_bounds(window, |_, window, cx| {
                AppState::remember_window(window.window_bounds(), cx);
            }),
            // A window switch (Alt-Tab) between Alt's press and release must
            // not open the menu; an open menu closes.
            cx.observe_window_activation(window, |this, window, cx| {
                this.activated_at = Some(cx.background_executor().now());
                // A commit in a terminal changes no file the watcher sees.
                if window.is_window_active() {
                    this.refresh_git(None, cx);
                    this.refresh_space(cx);
                    // Something copied in another app forgets our files.
                    this.check_clipboard(cx);
                } else {
                    this.alt_armed = false;
                    // Like the menu, the hotlist popup closes.
                    this.close_hotlist(window, cx);
                    this.close_mounts(window, cx);
                    this.close_history(window, cx);
                    this.close_open_with(window, cx);
                    if let Some(bar) = this.menu_bar.clone() {
                        bar.update(cx, |bar, cx| bar.close(window, cx));
                    }
                }
            }),
            // While a menu or the hotlist popup is open, keys other than its
            // own (and Quit) are ignored. This runs before key bindings, which matters:
            // the open popup has focus, but the file manager's bindings (F5,
            // ...) are on the same dispatch path.
            cx.intercept_keystrokes({
                let bar = menu_bar.as_ref().map(Entity::downgrade);
                let this = this.clone();
                let handle = window.window_handle();
                move |event, window, cx| {
                    if crate::actions::quits(&event.keystroke) {
                        return;
                    }
                    if window.window_handle() == handle
                        && let Some(this) = this.upgrade()
                        && this.read(cx).popup_open()
                        && !hotlist_popup::passes(&event.keystroke)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    let Some(bar) = bar.as_ref().and_then(|bar| bar.upgrade()) else {
                        return;
                    };
                    if window.window_handle() == handle
                        && bar.read(cx).is_open()
                        && !menu_bar::passes(&event.keystroke)
                    {
                        cx.stop_propagation();
                    }
                }
            }),
        ];
        if let Some(bar) = &menu_bar {
            // Opening a menu with the mouse ends the quick search too.
            subscriptions
                .push(cx.subscribe(bar, |this, _, _: &menu_bar::Opened, cx| this.end_search(cx)));
        }
        for (panel, side) in [(&left, Side::Left), (&right, Side::Right)] {
            subscriptions.push(cx.subscribe_in(
                panel,
                window,
                move |this, _, event: &PanelEvent, window, cx| match event {
                    PanelEvent::Dropped { into, paths } => {
                        this.drop_files(side, into.clone(), paths.clone(), window, cx)
                    }
                },
            ));
        }
        AppState::remember_window(window.window_bounds(), cx);
        AppState::remember_panels(&commander, cx);

        let (changes, received) = futures::channel::mpsc::unbounded();
        let mut this = Self {
            commander,
            left,
            right,
            focus,
            split_ratio: START_SPLIT,
            dragging_split: false,
            notice: notice.map(Into::into),
            job: None,
            clipboard: None,
            next_clipboard: 0,
            trash: yagni_commander_core::file_ops::system_trash,
            opener: yagni_commander_core::launch::SYSTEM_OPENER.to_owned(),
            update_url: yagni_commander_core::update::LATEST_URL.to_owned(),
            checking_updates: false,
            update_check: 0,
            updates: self_update::Updates::new(),
            terminal: None,
            load: Some(loads::spawn_load),
            loads: Vec::new(),
            polling_loads: false,
            quiet_reads: Default::default(),
            // Tests report changes by hand: a real watcher reporting from
            // its own thread would upset gpui's test scheduler.
            watchers: (!cfg!(test)).then(|| watch::spawn_watchers(&changes)),
            watched: [None, None],
            git: git::Heads::new(!cfg!(test)),
            space: Default::default(),
            #[cfg(test)]
            changes,
            config_watcher: None,
            settings: None,
            settings_keys: Vec::new(),
            log_dir: yagni_commander_core::storage::log_dir(),
            state_file: yagni_commander_core::storage::state_file(),
            temp_dir: None,
            info: None,
            next_info: 0,
            menu_bar,
            drag_and_drop: crate::drag_drop::SUPPORTED,
            find: None,
            hotlist: None,
            mounts: None,
            history: None,
            last_mask: yagni_commander_core::select::DEFAULT_MASK.to_owned(),
            sizes: None,
            next_sizes: 0,
            places: None,
            open_with: None,
            shared: Default::default(),
            apps_lookup: None,
            next_lookup: 0,
            hotlist_dialog: None,
            connect_dialog: None,
            palette: None,
            edited: Vec::new(),
            edit_watch: false,
            asking: Default::default(),
            ssh_home: None,
            menu_state: None,
            alt_armed: false,
            activated_at: None,
            _subscriptions: subscriptions,
        };
        this.update_title(window, cx);
        Self::receive_changes(received, window, cx);
        if !cfg!(test) {
            this.watch_config(window, cx);
        }
        // Startup's reads: the observer above starts them.
        this.commander.update(cx, |_, cx| cx.notify());
        this
    }

    fn update_title(&self, window: &mut Window, cx: &App) {
        window.set_window_title(&window_title(self.commander.read(cx)));
    }

    /// Rebuilds the menus when their check marks change.
    fn update_menus(&mut self, cx: &mut Context<Self>) {
        let state = MenuState::of(self.commander.read(cx));
        if self.menu_state == Some(state) {
            return;
        }
        self.menu_state = Some(state);
        let mac = cfg!(target_os = "macos");
        cx.set_menus(menus::to_gpui(&menus::menus(state, mac)));
        if let Some(bar) = &self.menu_bar {
            bar.update(cx, |bar, cx| bar.set_menus(menus::menus(state, false), cx));
        }
    }

    /// F10: opens or closes the menu bar (Linux).
    fn toggle_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_search(cx);
        if let Some(bar) = self.menu_bar.clone() {
            bar.update(cx, |bar, cx| bar.toggle(window, cx));
        }
    }

    /// Alt-F/C/S/H: opens that menu, also from another open menu.
    fn open_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.end_search(cx);
        if let Some(bar) = self.menu_bar.clone() {
            bar.update(cx, |bar, cx| bar.open_at(index, window, cx));
        }
    }

    /// Ctrl-D: the hotlist popup over the active panel. Not while that
    /// panel is loading.
    fn directory_hotlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) || self.hotlist.is_some() {
            return;
        }
        let entries = cx.global::<CurrentConfig>().config.hotlist.clone();
        self.open_hotlist_popup(entries, false, window, cx);
    }

    /// Ctrl-S: the user commands. Refused inside an archive, where there is
    /// no file to hand a program; on a host a command that doesn't name the
    /// host is refused when it is picked.
    fn user_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_loading(cx) || self.hotlist.is_some() {
            return;
        }
        self.end_search(cx);
        if self.refuse_in_archive(window, cx) {
            return;
        }
        let entries = crate::hotlist_dialog::command_entries(cx);
        self.open_hotlist_popup(entries, true, window, cx);
    }

    fn open_hotlist_popup(
        &mut self,
        entries: Vec<yagni_commander_core::config::HotlistEntry>,
        commands: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_search(cx);
        let side = self.commander.read(cx).active();
        let title = if commands {
            "User commands"
        } else {
            "Directory hotlist"
        };
        let popup = cx.new(|cx| HotlistPopup::new(title, entries, !commands, cx));
        let picked = cx.subscribe_in(
            &popup,
            window,
            |this, _, event: &HotlistEvent, window, cx| this.on_hotlist(event, window, cx),
        );
        let focus = popup.focus_handle(cx);
        // Focus went elsewhere (e.g. a dialog opened): just drop the popup.
        // Taking focus back would strand the dialog's keys behind it.
        let blurred = cx.on_focus_out(&focus, window, |this, _, _, cx| {
            if this.hotlist.take().is_some() {
                cx.notify();
            }
        });
        focus.focus(window, cx);
        self.hotlist = Some(OpenHotlist {
            commands,
            side,
            popup,
            _subscriptions: vec![picked, blurred],
        });
        cx.notify();
    }

    /// Closes the popup; focus goes back to the panels.
    fn close_hotlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hotlist.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn on_hotlist(&mut self, event: &HotlistEvent, window: &mut Window, cx: &mut Context<Self>) {
        let commands = self.hotlist.as_ref().is_some_and(|open| open.commands);
        self.close_hotlist(window, cx);
        match event {
            HotlistEvent::Pick(command) if commands => self.run_user_command(command, window, cx),
            HotlistEvent::Configure if commands => self.open_commands_dialog(window, cx),
            HotlistEvent::Pick(entry_path) => {
                let entry_path = entry_path.clone();
                self.notice = None;
                self.commander.update(cx, |c, cx| {
                    let dir = yagni_commander_core::hotlist::expand(&entry_path, c.home());
                    c.go_to(dir);
                    cx.notify();
                });
            }
            HotlistEvent::Add => self.add_current_folder(window, cx),
            HotlistEvent::Configure => self.open_hotlist_dialog(window, cx),
            HotlistEvent::Dismiss => {}
        }
    }

    /// The popup, anchored just under `side`'s path header.
    fn hotlist_overlay(&self, side: Side) -> Option<impl IntoElement + use<>> {
        let open = self.hotlist.as_ref().filter(|open| open.side == side)?;
        Some(
            div()
                .absolute()
                .top(rems_from_px(crate::panel_view::BELOW_HEADER + POPUP_INSET))
                .left(rems_from_px(POPUP_INSET))
                .child(deferred(
                    anchored()
                        .snap_to_window_with_margin(px(8.0))
                        .child(open.popup.clone()),
                )),
        )
    }

    /// Alt-F1/Alt-F2 or the path header's button: opens `side`'s mounts
    /// dropdown, or closes it if it is open. Not while that side loads.
    pub(crate) fn toggle_mounts(
        &mut self,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was = self.mounts.as_ref().map(|open| open.side);
        self.close_mounts(window, cx);
        let commander = self.commander.read(cx);
        if was == Some(side) || commander.panel(side).loading().is_some() {
            return;
        }
        let places = self
            .places
            .clone()
            .unwrap_or_else(|| yagni_commander_core::mounts::places(commander.home()));
        let highlight =
            yagni_commander_core::mounts::containing(&places, commander.panel(side).real_dir());
        self.close_hotlist(window, cx);
        self.end_search(cx);
        let popup = cx.new(|cx| MountsPopup::new(places, highlight, cx));
        let picked = cx.subscribe_in(
            &popup,
            window,
            move |this, _, event: &MountsEvent, window, cx| this.on_mounts(side, event, window, cx),
        );
        let focus = popup.focus_handle(cx);
        // Like the hotlist popup: focus went elsewhere, just drop it.
        let blurred = cx.on_focus_out(&focus, window, |this, _, _, cx| {
            if this.mounts.take().is_some() {
                cx.notify();
            }
        });
        focus.focus(window, cx);
        self.mounts = Some(OpenMounts {
            side,
            popup,
            _subscriptions: vec![picked, blurred],
        });
        cx.notify();
    }

    /// Closes the dropdown; focus goes back to the panels.
    fn close_mounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mounts.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn on_mounts(
        &mut self,
        side: Side,
        event: &MountsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_mounts(window, cx);
        if let MountsEvent::Pick(_, dir) = event {
            let dir = dir.clone();
            self.notice = None;
            self.commander.update(cx, |c, cx| {
                c.go_to_on(side, dir);
                cx.notify();
            });
        }
    }

    /// The dropdown, in the same place as the hotlist popup.
    fn mounts_overlay(&self, side: Side) -> Option<impl IntoElement + use<>> {
        let open = self.mounts.as_ref().filter(|open| open.side == side)?;
        Some(
            div()
                .absolute()
                .top(rems_from_px(crate::panel_view::BELOW_HEADER + POPUP_INSET))
                .left(rems_from_px(POPUP_INSET))
                .child(deferred(
                    anchored()
                        .snap_to_window_with_margin(px(8.0))
                        .child(open.popup.clone()),
                )),
        )
    }

    /// A lone Alt (gpui's "alt" binding: pressed and released with no key in
    /// between). gpui doesn't count mouse clicks or window switches in
    /// between, so `alt_armed` covers those.
    fn menu_alt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.alt_armed) {
            self.toggle_menu(window, cx);
        }
    }

    /// The settings dialog changed `setting`: saves just that key, then
    /// applies the file's settings. Not while the file is broken or
    /// missing. A failed save shows an error box; the change still applies.
    pub(crate) fn change_setting(
        &mut self,
        setting: Setting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cx.global::<CurrentConfig>().problem.is_some() {
            return;
        }
        if !self.settings_keys.contains(&setting.key()) {
            self.settings_keys.push(setting.key());
        }
        if let Err(message) = self.save_setting(&setting, cx) {
            // Deferred: a save on close runs while the settings dialog
            // is being closed, which would close this error box instead.
            window.defer(cx, move |window, cx| {
                commands::show_error("Settings not saved", message, None, window, cx)
            });
        }
    }

    /// [`Self::change_setting`] without the window: the error text of a
    /// failed save, after the change was applied anyway. The caller checks
    /// `CurrentConfig::problem`.
    fn save_setting(&mut self, setting: &Setting, cx: &mut Context<Self>) -> Result<(), String> {
        let current = cx.global::<CurrentConfig>();
        let path = current.path.clone();
        let mut config = current.config.clone();
        config.set(setting);
        if config == current.config {
            return Ok(());
        }
        let mut result = Ok(());
        match path.map(|path| config::save_setting(&path, setting)) {
            Some(Ok(on_disk)) => config = on_disk,
            Some(Err(e)) => result = Err(e.to_string()),
            None => {}
        }
        self.apply_config(config, cx);
        result
    }

    /// While the config file is broken (or missing a folder), list changes
    /// are refused with the reason in an error box titled `title`.
    pub(crate) fn config_refused(
        &self,
        title: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(problem) = cx.global::<CurrentConfig>().problem.clone() else {
            return false;
        };
        commands::show_error(
            title,
            format!("{problem}. Fix the file, then press Ctrl-R."),
            Some(self.focus.clone()),
            window,
            cx,
        );
        true
    }

    /// Ctrl-K Ctrl-T, from any window: switches to the built-in theme after
    /// the current one (an unset or unknown id counts as the default, Tokyo
    /// Night) and saves it like Settings' Theme. `Err` is an error box's
    /// title and text, for the window the keys were pressed in.
    pub(crate) fn cycle_theme(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<(), (&'static str, String)> {
        let current = cx.global::<CurrentConfig>();
        if let Some(problem) = &current.problem {
            let message = format!("{problem}. Fix the file, then press Ctrl-R.");
            return Err(("Theme not changed", message));
        }
        let name = Theme::named(current.config.theme.as_deref()).0.name;
        let themes = crate::theme::ids_and_names();
        let ix = themes.iter().position(|(_, n)| *n == name).unwrap_or(0);
        let next = themes[(ix + 1) % themes.len()].0;
        self.save_setting(&Setting::Theme(next.into()), cx)
            .map_err(|message| ("Settings not saved", message))
    }

    /// Saves the whole hotlist to the config file and applies it.
    pub(crate) fn save_hotlist(
        &mut self,
        hotlist: Vec<yagni_commander_core::config::HotlistEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = hotlist.clone();
        self.save_list(
            "Hotlist not saved",
            move |config| config.hotlist = hotlist,
            move |path| config::save_hotlist(path, &saved),
            window,
            cx,
        );
    }

    /// Saves the whole list of user commands and applies it.
    pub(crate) fn save_commands(
        &mut self,
        commands: Vec<yagni_commander_core::config::UserCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = commands.clone();
        self.save_list(
            "Commands not saved",
            move |config| config.commands = commands,
            move |path| config::save_commands(path, &saved),
            window,
            cx,
        );
    }

    /// A list's change, saved by `save`. A failed save shows an error box
    /// (after any closing dialog); the list still applies for this session.
    fn save_list(
        &mut self,
        title: &'static str,
        change: impl FnOnce(&mut Config),
        save: impl FnOnce(
            &std::path::Path,
        ) -> Result<Config, yagni_commander_core::storage::StorageError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = cx.global::<CurrentConfig>();
        if current.problem.is_some() {
            return;
        }
        let mut config = current.config.clone();
        change(&mut config);
        match current.path.clone().map(|path| save(&path)) {
            Some(Ok(on_disk)) => config = on_disk,
            Some(Err(e)) => {
                let message = e.to_string();
                window.defer(cx, move |window, cx| {
                    commands::show_error(title, message, None, window, cx)
                });
            }
            None => {}
        }
        self.apply_config(config, cx);
    }

    /// The active panel's folder as "Add current folder" stores it.
    pub(crate) fn current_folder_entry_path(&self, cx: &App) -> String {
        let commander = self.commander.read(cx);
        let path = commander.panel(commander.active()).real_dir();
        yagni_commander_core::hotlist::contract(path, commander.home())
    }

    /// Makes `config` the settings in use: sort, log, and the global the
    /// views read (editor). A copy or move already running keeps the log it
    /// started with.
    pub(crate) fn apply_config(&mut self, config: Config, cx: &mut Context<Self>) {
        let old = cx.global::<CurrentConfig>().config.clone();
        if config.case_sensitive_sort != old.case_sensitive_sort {
            self.commander.update(cx, |c, cx| {
                c.set_case_sensitive_sort(config.case_sensitive_sort);
                cx.notify();
            });
        }
        if config.hidden_columns() != old.hidden_columns() {
            self.commander.update(cx, |c, cx| {
                c.hide_columns(&config.hidden_columns());
                cx.notify();
            });
        }
        if config.icons != old.icons {
            self.commander.update(cx, |c, cx| {
                c.set_icons(config.icons);
                cx.notify();
            });
        }
        // An unknown id shows its notice every time it is applied (Ctrl-R too).
        if config.theme != old.theme || config.theme.is_some() {
            let (theme, unknown) = Theme::named(config.theme.as_deref());
            if config.theme != old.theme {
                crate::theme::switch_theme(theme, cx);
            }
            if unknown {
                self.notice = Some(
                    format!(
                        "Unknown theme \"{}\", using Tokyo Night",
                        config.theme.as_deref().unwrap_or_default()
                    )
                    .into(),
                );
            }
        }
        // Also when the log is on but failed to start: Ctrl-R tries again.
        let log_missing = config.log && self.commander.read(cx).log().is_none();
        if config.log != old.log || log_missing {
            let (log, problem) = if config.log {
                oplog::start(self.log_dir.as_deref(), true, config.log_keep_days)
            } else {
                (None, None)
            };
            self.commander
                .update(cx, |c, _| c.set_log(log.map(Arc::new)));
            if let Some(problem) = problem {
                self.notice = Some(problem.into());
            }
        }
        let git_changed = config.git != old.git;
        let updates_changed = config.check_updates != old.check_updates;
        let check_updates = config.check_updates;
        cx.global_mut::<CurrentConfig>().config = config;
        if updates_changed {
            self.check_updates_changed(check_updates, cx);
        }
        if git_changed {
            self.sync_git(cx);
        }
        cx.notify();
    }

    /// Ctrl-R: re-reads the config file. If it doesn't parse, the settings
    /// stay and the status line says why.
    fn reload_config(&mut self, cx: &mut Context<Self>) {
        let Some(path) = cx.global::<CurrentConfig>().path.clone() else {
            return;
        };
        self.use_loaded(Config::load_or_create(&path), true, cx);
    }

    /// The config file changed on disk (another instance saved it, or an
    /// editor): applied like Ctrl-R, unless it holds the settings already
    /// in use, as after this instance's own saves. The operation log gets
    /// the keys that changed (never their values), or why the file is
    /// ignored. A file that is gone is
    /// left so (Ctrl-R would write the template). The unknown keys' notice
    /// shows only when they changed, since another version sharing the
    /// file keeps them there.
    pub(crate) fn config_changed(&mut self, cx: &mut Context<Self>) {
        let current = cx.global::<CurrentConfig>();
        let Some(path) = current.path.clone() else {
            return;
        };
        if !path.exists() {
            return;
        }
        let loaded = Config::load_or_create(&path);
        let line = match &loaded {
            Ok(config) if current.problem.is_none() && *config == current.config => return,
            Ok(config) => match current.config.changed_keys(config) {
                keys if !keys.is_empty() => {
                    Some(format!("config changed elsewhere: {}", keys.join(", ")))
                }
                _ if current.problem.is_some() => Some("config in use again".to_owned()),
                // Only the unknown keys changed.
                _ => None,
            },
            Err(e) => {
                let problem = format!("Config ignored: {e}");
                // Still broken in the same way: said already.
                if current.problem.as_ref() == Some(&problem) {
                    return;
                }
                Some(format!(
                    "config ignored: {}",
                    self_update::one_line(&e.to_string())
                ))
            }
        };
        let new_ignored = loaded
            .as_ref()
            .is_ok_and(|config| config.ignored != current.config.ignored);
        // The log in use before or, if it was off, after: a change that
        // turns it on or off is logged either way.
        let before = self.commander.read(cx).log().cloned();
        self.use_loaded(loaded, new_ignored, cx);
        let after = self.commander.read(cx).log().cloned();
        if let (Some(log), Some(line)) = (before.or(after), line) {
            log.write(line);
        }
    }

    /// A config just read: applied, or, if it doesn't parse, the settings
    /// stay and the status line says why.
    fn use_loaded(
        &mut self,
        loaded: Result<Config, yagni_commander_core::storage::StorageError>,
        notice_ignored: bool,
        cx: &mut Context<Self>,
    ) {
        match loaded {
            Ok(config) => {
                cx.global_mut::<CurrentConfig>().problem = None;
                // Before applying: its own notices matter more.
                if notice_ignored && let Some(ignored) = config.ignored_notice() {
                    self.notice = Some(ignored.into());
                }
                self.apply_config(config, cx);
            }
            Err(e) => {
                let problem = format!("Config ignored: {e}");
                self.notice = Some(problem.clone().into());
                cx.global_mut::<CurrentConfig>().problem = Some(problem);
            }
        }
    }

    fn active_panel<'a>(&self, cx: &'a App) -> &'a yagni_commander_core::Panel {
        let commander = self.commander.read(cx);
        commander.panel(commander.active())
    }

    fn execute(&mut self, command: Command, cx: &mut Context<Self>) {
        self.notice = None;
        self.shared.status = None;
        execute(&self.commander, command, cx);
    }

    /// Closes the quick search box. Commands that go through
    /// [`Self::execute`] end it anyway; this is for those that open a dialog.
    pub(crate) fn end_search(&mut self, cx: &mut Context<Self>) {
        self.commander.update(cx, |commander, cx| {
            if commander.search_cancel() {
                cx.notify();
            }
        });
    }

    /// Runs a quick search step (see `Commander::search_*`); if no search is
    /// open, runs `otherwise` instead.
    fn search_or(
        &mut self,
        step: fn(&mut Commander) -> bool,
        otherwise: Command,
        cx: &mut Context<Self>,
    ) {
        let searching = self.commander.update(cx, |commander, cx| {
            let searching = step(commander);
            cx.notify();
            searching
        });
        if !searching {
            self.execute(otherwise, cx);
        }
    }

    /// Right/Left: the next or previous quick search match. Nothing without
    /// an open search.
    fn search_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.commander.update(cx, |commander, cx| {
            if commander.search_step(forward) {
                cx.notify();
            }
        });
    }

    /// Escape: closes the quick search box, else stops loading the active
    /// panel (see `Commander::cancel_load`), else stops counting folder
    /// sizes, else forgets the files Ctrl-C or Ctrl-X took.
    fn escape(&mut self, cx: &mut Context<Self>) {
        let done = self.commander.update(cx, |c, cx| {
            let active = c.active();
            let done = c.search_cancel() || c.cancel_load(active);
            if done {
                cx.notify();
            }
            done
        });
        if done {
            return;
        }
        if self.sizes.is_some() {
            self.stop_sizes(cx);
        } else {
            self.forget_files(cx);
        }
    }

    /// Whether the active panel is reading a folder; its dialogs and file
    /// operations wait until it is done.
    /// One of our popups (hotlist, mounts, Open with) is open.
    fn popup_open(&self) -> bool {
        self.hotlist.is_some()
            || self.mounts.is_some()
            || self.history.is_some()
            || self.open_with.is_some()
    }

    /// The in-window menu bar has a menu open.
    fn menu_open(&self, cx: &App) -> bool {
        self.menu_bar
            .as_ref()
            .is_some_and(|bar| bar.read(cx).is_open())
    }

    fn active_loading(&self, cx: &App) -> bool {
        self.active_panel(cx).loading().is_some()
    }

    fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        self.execute(Command::ToggleHidden, cx);
        let show = self.commander.read(cx).shows_hidden();
        AppState::remember_show_hidden(show, cx);
    }

    /// Sorts the active panel by `key`; the same key again reverses.
    fn sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        let side = self.commander.read(cx).active();
        self.execute(Command::SortBy(side, key), cx);
    }

    fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        let delta = self.page_rows(down, cx);
        self.execute(Command::CursorBy(delta), cx);
    }

    /// One page of the active panel, signed: its visible rows less one.
    fn page_rows(&self, down: bool, cx: &App) -> isize {
        let panel = match self.commander.read(cx).active() {
            Side::Left => &self.left,
            Side::Right => &self.right,
        };
        let rows = panel
            .read(cx)
            .visible_rows(cx)
            .unwrap_or(FALLBACK_PAGE_ROWS);
        let delta = rows.saturating_sub(1).max(1) as isize;
        if down { delta } else { -delta }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.dragging_split {
            return;
        }
        if event.pressed_button == Some(MouseButton::Left) {
            let ui = Zoom::get(cx).ui;
            let padding = scaled(PADDING, ui);
            let width = f32::from(window.viewport_size().width) - 2.0 * padding;
            let x = f32::from(event.position.x) - padding - scaled(DIVIDER_WIDTH, ui) / 2.0;
            self.split_ratio = (x / width).clamp(0.1, 0.9);
            let split = self.split_ratio;
            for panel in [&self.left, &self.right] {
                panel.update(cx, |panel, _| panel.split = split);
            }
        } else {
            // Released outside the window.
            self.dragging_split = false;
        }
        cx.notify();
    }
}

/// The left panel's share of the width at startup.
pub(crate) const START_SPLIT: f32 = 0.5;

/// A panel's outer width in px at UI level `ui`, laid out as `render`
/// does: the left one takes `split` of the room between the window
/// padding, the right one the rest after the divider.
pub(crate) fn panel_width(side: Side, viewport: f32, split: f32, ui: f32) -> f32 {
    let room = viewport - 2.0 * scaled(PADDING, ui);
    match side {
        Side::Left => room * split,
        Side::Right => room * (1.0 - split) - scaled(DIVIDER_WIDTH, ui),
    }
}

impl Render for FileManager {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = window_title(self.commander.read(cx));
        let title_bar = crate::title_bar::strip(title, window, cx);
        let colors = &Theme::get(cx).colors;

        let divider = div()
            .id("divider")
            .debug_selector(|| "divider".into())
            .w(rems_from_px(DIVIDER_WIDTH))
            .h_full()
            .flex_none()
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.dragging_split = true;
                    cx.notify();
                }),
            );

        let problem: Option<SharedString> = match (self.commander.read(cx).error(), &self.notice) {
            (Some(err), _) => Some(err.to_owned().into()),
            (None, notice) => notice.clone(),
        };
        let info = self
            .sizes_text()
            .map(|text| ("status-sizes", text))
            // The shared clipboard's words are newer than waiting files,
            // and gone after the next command.
            .or_else(|| {
                self.shared
                    .progress
                    .clone()
                    .or_else(|| self.shared.status.clone())
                    .map(|text| ("status-shared", text))
            })
            .or_else(|| {
                self.clipboard_status()
                    .map(|text| ("status-clipboard", text))
            });
        let status = match (problem, info) {
            (None, Some((id, text))) => div()
                .id(id)
                .debug_selector(move || id.into())
                .text_color(colors.text_secondary)
                .child(text),
            (problem, _) => match problem {
                // A click copies the message (an ssh error is worth pasting).
                Some(text) => div()
                    .id("status-error")
                    .debug_selector(|| "status-error".into())
                    .cursor_pointer()
                    .text_color(colors.error)
                    .on_click(cx.listener({
                        let text = text.clone();
                        move |_, _, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                text.to_string(),
                            ))
                        }
                    }))
                    .child(text),
                None => div()
                    .id("status-hint")
                    .debug_selector(|| "status-hint".into())
                    .text_color(colors.text_secondary)
                    .child(hint_text(self.commander.read(cx).search().is_some())),
            },
        };

        div()
            .key_context(FILE_MANAGER_CONTEXT)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &SwitchPanel, _, cx| this.execute(Command::SwitchPanel, cx)),
            )
            .on_action(cx.listener(|_, _: &ZoomIn, _, cx| crate::zoom::change_ui(1.0, cx)))
            .on_action(cx.listener(|_, _: &ZoomOut, _, cx| crate::zoom::change_ui(-1.0, cx)))
            .on_action(cx.listener(|_, _: &ZoomReset, _, cx| crate::zoom::reset_ui(cx)))
            // While a quick search is open, Backspace shortens it. Up/Down
            // end it and move from the match, like every other command.
            .on_action(cx.listener(|this, _: &CursorUp, _, cx| this.execute(Command::CursorUp, cx)))
            .on_action(
                cx.listener(|this, _: &CursorDown, _, cx| this.execute(Command::CursorDown, cx)),
            )
            .on_action(cx.listener(|this, _: &CancelSearch, _, cx| this.escape(cx)))
            .on_action(cx.listener(|this, _: &SearchNext, _, cx| this.search_step(true, cx)))
            .on_action(cx.listener(|this, _: &SearchPrev, _, cx| this.search_step(false, cx)))
            .on_action(
                cx.listener(|this, _: &CursorHome, _, cx| this.execute(Command::CursorHome, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CursorEnd, _, cx| this.execute(Command::CursorEnd, cx)),
            )
            .on_action(cx.listener(|this, _: &Activate, window, cx| this.activate(window, cx)))
            .on_action(cx.listener(|this, _: &GoUp, _, cx| {
                this.search_or(Commander::search_backspace, Command::GoUp, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSelection, _, cx| {
                this.execute(Command::ToggleSelection, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleAndDown, _, cx| {
                this.execute(Command::ToggleAndDown, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SelectAll, _, cx| this.execute(Command::SelectAll, cx)),
            )
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.page(false, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.page(true, cx)))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| {
                this.execute(Command::ToggleTo(Step::By(-1)), cx)
            }))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| {
                this.execute(Command::ToggleTo(Step::By(1)), cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageUp, _, cx| {
                let delta = this.page_rows(false, cx);
                this.execute(Command::ToggleTo(Step::By(delta)), cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageDown, _, cx| {
                let delta = this.page_rows(true, cx);
                this.execute(Command::ToggleTo(Step::By(delta)), cx)
            }))
            .on_action(cx.listener(|this, _: &SelectHome, _, cx| {
                this.execute(Command::ToggleTo(Step::Home), cx)
            }))
            .on_action(cx.listener(|this, _: &SelectEnd, _, cx| {
                this.execute(Command::ToggleTo(Step::End), cx)
            }))
            .on_action(
                cx.listener(|this, _: &SwapPanels, _, cx| this.execute(Command::SwapPanels, cx)),
            )
            .on_action(cx.listener(|this, _: &NewTab, _, cx| this.execute(Command::NewTab, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, _, cx| this.execute(Command::CloseTab, cx)))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.execute(Command::NextTab, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| this.execute(Command::PrevTab, cx)))
            .on_action(cx.listener(|this, _: &SyncOtherPanel, _, cx| {
                this.execute(Command::SyncOtherPanel, cx)
            }))
            .on_action(cx.listener(|this, _: &Reload, _, cx| {
                // Watch both folders again: a symlinked one may point
                // elsewhere now.
                this.watched = [None, None];
                this.execute(Command::Reload, cx);
                this.reload_config(cx);
                this.reload_git(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleHidden, _, cx| this.toggle_hidden(cx)))
            .on_action(
                cx.listener(|this, _: &SelectGroup, window, cx| {
                    this.select_group(true, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &DeselectGroup, window, cx| {
                this.select_group(false, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &DeselectAll, _, cx| this.execute(Command::DeselectAll, cx)),
            )
            .on_action(cx.listener(|this, _: &InvertSelection, _, cx| {
                this.execute(Command::InvertSelection, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectSameExtension, _, cx| {
                this.execute(Command::SelectSameExtension(true), cx)
            }))
            .on_action(cx.listener(|this, _: &DeselectSameExtension, _, cx| {
                this.execute(Command::SelectSameExtension(false), cx)
            }))
            .on_action(
                cx.listener(|this, _: &Back, _, cx| this.execute(Command::HistoryStep(-1), cx)),
            )
            .on_action(
                cx.listener(|this, _: &Forward, _, cx| this.execute(Command::HistoryStep(1), cx)),
            )
            .on_action(
                cx.listener(|this, _: &FolderHistory, window, cx| this.toggle_history(window, cx)),
            )
            .on_action(cx.listener(|this, _: &CountFolderSizes, window, cx| {
                this.count_folder_sizes(window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyHere, window, cx| this.copy_here(window, cx)))
            .on_action(cx.listener(|this, _: &Rename, window, cx| this.rename(window, cx)))
            .on_action(
                cx.listener(|this, _: &MakeDirectory, window, cx| this.make_directory(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Edit, window, cx| this.edit(window, cx)))
            .on_action(
                cx.listener(|this, _: &CopyFiles, window, cx| this.take_files(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CutFiles, window, cx| this.take_files(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &PasteFiles, window, cx| this.paste_files(window, cx)))
            .on_action(cx.listener(|this, _: &CopyName, _, cx| this.copy_name(cx)))
            .on_action(cx.listener(|this, _: &CopyFolderPath, _, cx| this.copy_folder_path(cx)))
            .on_action(cx.listener(|this, _: &View, window, cx| this.view_file(window, cx)))
            .on_action(cx.listener(|this, _: &OpenWith, window, cx| this.open_with(window, cx)))
            .on_action(
                cx.listener(|this, _: &SharedClipboard, window, cx| this.open_shared(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Pack, window, cx| this.pack(window, cx)))
            .on_action(cx.listener(|this, _: &Extract, window, cx| this.extract(window, cx)))
            .on_action(
                cx.listener(|this, _: &CompareContents, window, cx| this.compare(window, cx)),
            )
            .on_action(cx.listener(|this, _: &FindFiles, window, cx| this.find_files(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenTerminal, window, cx| this.open_terminal(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowProperties, window, cx| {
                    this.show_properties(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Copy, window, cx| {
                this.copy_or_move(file_ops::Kind::Copy, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Move, window, cx| {
                this.copy_or_move(file_ops::Kind::Move, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Trash, window, cx| {
                this.trash(file_ops::Kind::Trash, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Delete, window, cx| {
                this.trash(file_ops::Kind::Delete, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &EditNewFile, window, cx| this.edit_new_file(window, cx)),
            )
            .on_action(cx.listener(|this, _: &SortByName, _, cx| this.sort_by(SortKey::Name, cx)))
            .on_action(cx.listener(|this, _: &SortBySize, _, cx| this.sort_by(SortKey::Size, cx)))
            .on_action(
                cx.listener(|this, _: &SortByModified, _, cx| this.sort_by(SortKey::Modified, cx)),
            )
            .on_action(cx.listener(|this, _: &SortByOwner, _, cx| this.sort_by(SortKey::Owner, cx)))
            .on_action(cx.listener(|this, _: &SortByPermissions, _, cx| {
                this.sort_by(SortKey::Permissions, cx)
            }))
            .on_action(cx.listener(|this, _: &About, window, cx| this.about(window, cx)))
            .on_action(cx.listener(|this, _: &CheckForUpdates, window, cx| {
                this.check_for_updates(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &GoToConfig, window, cx| this.go_to_config(window, cx)),
            )
            .on_action(cx.listener(|this, _: &GoToLog, window, cx| this.go_to_log(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleMenu, window, cx| this.toggle_menu(window, cx)))
            .on_action(cx.listener(|this, _: &MenuAlt, window, cx| this.menu_alt(window, cx)))
            .on_action(
                cx.listener(|this, _: &UserCommands, window, cx| this.user_commands(window, cx)),
            )
            .on_action(cx.listener(|this, _: &DirectoryHotlist, window, cx| {
                this.directory_hotlist(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &Connect, window, cx| this.open_connect_dialog(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CommandPalette, window, cx| this.open_palette(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &AddToHotlist, window, cx| {
                    this.add_current_folder(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ConfigureHotlist, window, cx| {
                this.open_hotlist_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ConfigureUserCommands, window, cx| {
                this.open_commands_dialog(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &EditSshConfig, window, cx| this.edit_ssh_config(window, cx)),
            )
            .on_action(cx.listener(|this, _: &MountsLeft, window, cx| {
                this.toggle_mounts(Side::Left, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MountsRight, window, cx| {
                this.toggle_mounts(Side::Right, window, cx)
            }))
            .on_action(cx.listener(|this, action: &OpenMenu, window, cx| {
                this.open_menu(action.0, window, cx)
            }))
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                // Wayland reports an Alt still held from Alt-Tab right after
                // the window gets focus; that press belongs to the switch.
                let now = cx.background_executor().now();
                let settled = this
                    .activated_at
                    .is_none_or(|at| now - at > ALT_AFTER_ACTIVATION);
                if event.modifiers == Modifiers::alt() && settled {
                    this.alt_armed = true;
                }
            }))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.alt_armed = false))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dragging_split = false;
                    cx.notify();
                }),
            )
            // The divider is never highlighted (owner, 2026-10-14): only the
            // cursor shows it, kept while a drag runs past it.
            .when(self.dragging_split, |d| d.cursor_col_resize())
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.window_bg)
            .text_color(colors.text)
            .text_size(rems_from_px(14.0))
            .children(title_bar)
            .when_some(self.menu_bar.clone(), |d, bar| d.child(bar))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    // Our title bar has the window's color, so it is the gap
                    // above the tabs: they start right at its end, or the
                    // traffic lights would sit too high in it.
                    .map(|d| {
                        if crate::title_bar::height(window, cx) == 0.0 {
                            d.pt(rems_from_px(PADDING))
                        } else {
                            d.mt(-rems_from_px(ABOVE_TABS))
                        }
                    })
                    .px(rems_from_px(PADDING))
                    .child(
                        div()
                            .relative()
                            .w(relative(self.split_ratio))
                            .flex_none()
                            .h_full()
                            .child(self.left.clone())
                            .children(self.hotlist_overlay(Side::Left))
                            .children(self.mounts_overlay(Side::Left))
                            .children(self.history_overlay(Side::Left))
                            .children(self.open_with_overlay(Side::Left, cx)),
                    )
                    .child(divider)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.right.clone())
                            .children(self.hotlist_overlay(Side::Right))
                            .children(self.mounts_overlay(Side::Right))
                            .children(self.history_overlay(Side::Right))
                            .children(self.open_with_overlay(Side::Right, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(rems_from_px(STATUS_HEIGHT))
                    .flex_none()
                    .px(rems_from_px(10.0))
                    .text_size(rems_from_px(12.0))
                    .child(status.flex_1().min_w_0().overflow_hidden())
                    .children(self.update_button(cx)),
            )
    }
}

#[cfg(test)]
pub(crate) mod tests;
