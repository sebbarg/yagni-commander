//! Actions and the default keymap. The keymap is data, so a user config file
//! can later add or override bindings without touching the views.

use gpui_kit::component::input;
use gpui_kit::{App, KeyBinding, OperatingSystem, actions};

/// Key context of the file manager's root view; scopes the bindings below.
pub const FILE_MANAGER_CONTEXT: &str = "FileManager";
/// Key context of gpui-base's text fields.
const INPUT_CONTEXT: &str = "Input";
/// Key context of a closed [`crate::dropdown::Dropdown`], and of its open
/// list.
pub const DROPDOWN_CONTEXT: &str = "Dropdown";
pub const DROPDOWN_LIST_CONTEXT: &str = "DropdownList";
/// Key context of a dialog's [`crate::button_row::ButtonRow`].
pub const BUTTON_ROW_CONTEXT: &str = "ButtonRow";

actions!(
    yagni_commander,
    [
        SwitchPanel,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        CursorUp,
        CursorDown,
        CursorHome,
        CursorEnd,
        PageUp,
        PageDown,
        /// Shift with a cursor key: toggle the selection of each entry left.
        SelectUp,
        SelectDown,
        SelectPageUp,
        SelectPageDown,
        SelectHome,
        SelectEnd,
        Activate,
        GoUp,
        ToggleSelection,
        ToggleAndDown,
        SelectAll,
        /// Num+ / Num-: select or deselect by a mask.
        SelectGroup,
        DeselectGroup,
        /// Mark menu only; no key by default.
        DeselectAll,
        /// Num*: invert the files' selection.
        InvertSelection,
        /// Alt-Num+ / Alt-Num-: the cursor file's extension.
        SelectSameExtension,
        DeselectSameExtension,
        /// Alt-Left / Alt-Right: back and forward in the tab's history.
        Back,
        Forward,
        /// Alt-Down: the tab's folder history.
        FolderHistory,
        /// Alt-Shift-Enter: count the size of every folder in the panel.
        CountFolderSizes,
        /// Shift-F5: copy the cursor entry in its own folder.
        CopyHere,
        Rename,
        Edit,
        EditNewFile,
        /// Ctrl-C: the targets onto the clipboard, for Ctrl-V to copy (their
        /// paths as text too).
        CopyFiles,
        /// Ctrl-X: the same, for Ctrl-V to move.
        CutFiles,
        /// Ctrl-V: copy or move the clipboard's files into the active panel.
        PasteFiles,
        /// Ctrl-Shift-C: copy the name of the entry under the cursor.
        CopyName,
        /// Ctrl-Alt-C: copy the folder holding the entry under the cursor.
        CopyFolderPath,
        MakeDirectory,
        Copy,
        Move,
        Trash,
        Delete,
        Pack,
        Extract,
        /// Files menu only; no key by default.
        CompareContents,
        /// Alt-Enter: the Properties box.
        ShowProperties,
        /// Shift-Enter: pick the application for the file under the cursor.
        OpenWith,
        /// Alt-F7: the find dialog.
        FindFiles,
        /// Ctrl-Shift-T: a terminal in the active panel's folder.
        OpenTerminal,
        SyncOtherPanel,
        SwapPanels,
        NewTab,
        CloseTab,
        NextTab,
        PrevTab,
        Reload,
        ToggleHidden,
        CancelSearch,
        /// Right/Left while a quick search is open: the next or previous match.
        SearchNext,
        SearchPrev,
        View,
        Quit,
        SortByName,
        SortBySize,
        SortByModified,
        SortByOwner,
        SortByPermissions,
        About,
        CheckForUpdates,
        GoToConfig,
        GoToLog,
        ToggleMenu,
        MenuAlt,
        OpenSettings,
        /// Ctrl-K Ctrl-T, in every window: the next built-in theme, saved like
        /// Settings' Theme. In no menu; in the command palette.
        CycleTheme,
        /// Ctrl-K Ctrl-C, in every window: the system clipboard's text to the
        /// shared clipboard's host.
        PushSharedClipboard,
        /// Ctrl-K Ctrl-V: the shared clipboard's items.
        SharedClipboard,
        DirectoryHotlist,
        /// Ctrl-S: the user commands popup.
        UserCommands,
        /// Ctrl-F: the Connect dialog (hosts of `~/.ssh/config`).
        Connect,
        /// Alt-F1/Alt-F2: the mounts dropdown of the left or right panel.
        MountsLeft,
        MountsRight,
        /// Ctrl-Shift-P: every command, found by typing.
        CommandPalette,
        /// The hotlist popup's "Add current folder", for the command palette.
        AddToHotlist,
        /// The hotlist popup's "Configure...", for the command palette.
        ConfigureHotlist,
        /// The user commands popup's "Configure...", for the command palette.
        ConfigureUserCommands,
        /// The Connect dialog's "Edit ~/.ssh/config", for the command palette.
        EditSshConfig
    ]
);

/// Alt-letter: opens the menu bar's menu at this index (Linux), also from
/// another open menu. The letter is the title's first ([`crate::menus::letter`]).
#[derive(gpui_kit::Action, Clone, PartialEq)]
#[action(namespace = yagni_commander, no_json)]
pub struct OpenMenu(pub usize);

/// Alt and a letter in a dialog: the control or button whose label has that
/// letter underlined ([`crate::button_row::dialog_keys`]).
#[derive(gpui_kit::Action, Clone, PartialEq)]
#[action(namespace = yagni_commander, no_json)]
pub struct DialogAlt(pub char);

/// Key context of a viewer window.
pub const VIEWER_CONTEXT: &str = "Viewer";

/// Viewer actions; a module of their own because some names repeat the file
/// manager's.
pub mod viewer {
    gpui_kit::actions!(
        viewer,
        [
            Close,
            LineUp,
            LineDown,
            PageUp,
            PageDown,
            Start,
            End,
            ToggleWrap,
            ToggleAscii,
            ScrollLeft,
            ScrollRight,
            Find,
            FindNext,
            FindPrevious,
            ShowText,
            ShowSource,
            ShowHex,
            ShowMarkdown,
            ShowImage,
            SelectAll,
            Copy,
            ZoomIn,
            ZoomOut,
            ZoomReset,
            Edit,
            Help,
            Reload,
            PickLanguage
        ]
    );
}

/// Key context of the viewer's language popup (`L`).
pub const LANGUAGE_CONTEXT: &str = "Language";

/// Language popup actions.
pub mod language {
    gpui_kit::actions!(language, [Up, Down, Pick, Close]);
}

/// Key context of the shared clipboard dialog's list (Ctrl-K Ctrl-V).
pub const SHARED_CLIP_CONTEXT: &str = "SharedClip";

/// Shared clipboard list actions.
pub mod shared_clip {
    gpui_kit::actions!(
        shared_clip,
        [Up, Down, First, Last, PageUp, PageDown, Remove, View]
    );
}

/// Key context of the Open with popup (Shift-Enter).
pub const OPEN_WITH_CONTEXT: &str = "OpenWith";

/// Open with popup actions.
pub mod open_with {
    gpui_kit::actions!(open_with, [Up, Down, Pick, Close]);
}

/// Key context of the directory hotlist popup (Ctrl-D).
pub const HOTLIST_CONTEXT: &str = "Hotlist";

/// Our dropdown in dialogs ([`crate::dropdown::Dropdown`]).
pub mod dropdown {
    gpui_kit::actions!(dropdown, [Open, Up, Down, First, Last, Pick, Close]);
}

/// Hotlist popup actions; a module of their own because the names repeat.
pub mod hotlist {
    gpui_kit::actions!(hotlist, [Up, Down, Pick, Close]);
}

/// Key context of the mounts dropdown (Alt-F1/Alt-F2).
pub const MOUNTS_CONTEXT: &str = "Mounts";

/// Mounts dropdown actions.
pub mod mounts {
    gpui_kit::actions!(mounts, [Up, Down, Pick, Close]);
}

/// Key context of the hotlist Configure dialog's list.
pub const HOTLIST_LIST_CONTEXT: &str = "HotlistList";

pub mod hotlist_list {
    gpui_kit::actions!(hotlist_list, [Up, Down, Remove, MoveUp, MoveDown]);
}

/// Key context of the find dialog's results list.
pub const FIND_RESULTS_CONTEXT: &str = "FindResults";

/// Key context of the whole find dialog: its view and its footer.
/// Key context of a dialog's body and buttons, for its Alt letters
/// ([`crate::button_row::dialog_keys`]).
pub const DIALOG_KEYS_CONTEXT: &str = "DialogKeys";

/// Key context of the find dialog's "Skip folders" control, and of its
/// popup.
pub const FIND_SKIP_BUTTON_CONTEXT: &str = "FindSkipButton";
pub const FIND_SKIP_CONTEXT: &str = "FindSkip";

/// Key context of the find dialog's option boxes.
pub const FIND_OPTION_CONTEXT: &str = "FindOption";

pub mod find_results {
    gpui_kit::actions!(
        find_results,
        [
            Up, Down, PageUp, PageDown, Home, End, Open, View, Edit, Toggle, SkipOpen, SkipUp,
            SkipDown, SkipToggle, SkipClose
        ]
    );
}

actions!(
    button_row,
    [
        PrevButton,
        NextButton,
        TabNext,
        TabPrev,
        PressButton,
        CopyText
    ]
);

const QUIT: &str = if cfg!(target_os = "macos") {
    "cmd-q"
} else {
    "alt-f4"
};

/// Whether `keystroke` is the Quit key, which works even while a menu or
/// the hotlist popup holds every other key back.
pub fn quits(keystroke: &gpui_kit::Keystroke) -> bool {
    gpui_kit::Keystroke::parse(QUIT)
        .is_ok_and(|quit| quit.modifiers == keystroke.modifiers && quit.key == keystroke.key)
}

/// A key context no element has: bindings in it never fire.
const NATIVE_MENU_ONLY: &str = "NativeMenuOnly";

/// Whether gpui's native macOS menu can show `key` as a key equivalent: a
/// character or a key gpui_platform_macos `key_to_menu_equivalent` knows. For any other
/// AppKit takes the name's first letter, which also works as a shortcut:
/// Shift-Enter showed as Shift-E (owner, 2026-10-27).
#[cfg(test)]
pub fn native_menu_key(key: &str) -> bool {
    const NAMED: [&str; 13] = [
        "space",
        "backspace",
        "escape",
        "up",
        "down",
        "left",
        "right",
        "pageup",
        "pagedown",
        "home",
        "end",
        "delete",
        "insert",
    ];
    let function = key
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=35).contains(&n));
    key.chars().count() == 1 || NAMED.contains(&key) || function
}

/// macOS: menu actions whose primary key the native menu can't show (Enter,
/// Tab, the keypad's keys; see [`native_menu_key`]). The menu shows an action's first binding,
/// and nothing for a key sequence, so a two-key binding in a context that
/// never exists, registered before the real ones, leaves these items
/// without a key rather than with a wrong letter. Kept complete by
/// `native_menu_shows_no_wrong_keys`.
pub fn hide_native_menu_keys(cx: &mut App) {
    let never = Some(NATIVE_MENU_ONLY);
    cx.bind_keys([
        KeyBinding::new("enter enter", OpenWith, never),
        KeyBinding::new("enter enter", ShowProperties, never),
        KeyBinding::new("enter enter", CountFolderSizes, never),
        KeyBinding::new("enter enter", SelectGroup, never),
        KeyBinding::new("enter enter", DeselectGroup, never),
        KeyBinding::new("enter enter", InvertSelection, never),
        KeyBinding::new("enter enter", SelectSameExtension, never),
        KeyBinding::new("enter enter", DeselectSameExtension, never),
        KeyBinding::new("tab tab", NextTab, never),
        KeyBinding::new("tab tab", PrevTab, never),
    ]);
}

pub fn bind_default_keys(cx: &mut App) {
    bind_keys_for(cx, cfg!(target_os = "macos"));
}

/// macOS (owner, 2026-11-13): Cmd does what Ctrl does. Every binding of one
/// keystroke with Ctrl gets a twin with Cmd in its place, registered just
/// before it, so the native menu (an action's first binding) shows Cmd;
/// gpui-component's (Linux, the last binding) still shows Ctrl. Not for
/// Ctrl-Tab and Ctrl-Shift-Tab: Cmd-Tab is the system's app switcher.
pub fn with_cmd_twins(
    cx: &App,
    bindings: impl IntoIterator<Item = KeyBinding>,
    mac: bool,
) -> Vec<KeyBinding> {
    let mut all = Vec::new();
    for binding in bindings {
        if mac && let Some(twin) = cmd_twin(cx, &binding) {
            all.push(twin);
        }
        all.push(binding);
    }
    all
}

fn cmd_twin(cx: &App, binding: &KeyBinding) -> Option<KeyBinding> {
    let [keystroke] = binding.keystrokes() else {
        return None;
    };
    let mut keystroke = keystroke.inner().clone();
    let modifiers = &mut keystroke.modifiers;
    if !modifiers.control || modifiers.platform || keystroke.key == "tab" {
        return None;
    }
    modifiers.control = false;
    modifiers.platform = true;
    KeyBinding::load(
        &keystroke.unparse(OperatingSystem::Mac),
        binding.action().boxed_clone(),
        binding.predicate(),
        false,
        None,
        cx,
    )
    .ok()
}

/// `alt-a` to `alt-z`: `KeyBinding::new` takes only static text.
fn alt_letter(letter: char) -> &'static str {
    const KEYS: [&str; 26] = [
        "alt-a", "alt-b", "alt-c", "alt-d", "alt-e", "alt-f", "alt-g", "alt-h", "alt-i", "alt-j",
        "alt-k", "alt-l", "alt-m", "alt-n", "alt-o", "alt-p", "alt-q", "alt-r", "alt-s", "alt-t",
        "alt-u", "alt-v", "alt-w", "alt-x", "alt-y", "alt-z",
    ];
    assert!(letter.is_ascii_lowercase(), "no Alt key for {letter:?}");
    KEYS[(letter as u8 - b'a') as usize]
}

fn bind(cx: &mut App, mac: bool, bindings: impl IntoIterator<Item = KeyBinding>) {
    let all = with_cmd_twins(cx, bindings, mac);
    cx.bind_keys(all);
}

/// macOS: Finder's keys for Move to Trash and Delete Immediately (owner,
/// 2026-12-12); Mac laptops have no Del key. Registered before F8 and
/// Shift-F8, so the native menu shows them. Shift-Cmd-Backspace stays
/// unbound: it empties the trash in Finder.
fn bind_finder_keys(cx: &mut App) {
    let context = Some(FILE_MANAGER_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-backspace", Trash, context),
        KeyBinding::new("alt-cmd-backspace", Delete, context),
    ]);
}

/// The keymap; `mac` adds the Cmd twins ([`with_cmd_twins`]) and Finder's
/// delete keys, and leaves out what only the Linux menu bar needs.
pub fn bind_keys_for(cx: &mut App, mac: bool) {
    // Every keystroke, before the bindings: a button row gaining focus
    // starts on its first or last button after Tab or Shift-Tab.
    cx.intercept_keystrokes(|event, _, cx| crate::button_row::record_key(&event.keystroke, cx))
        .detach();
    if mac {
        hide_native_menu_keys(cx);
        bind_finder_keys(cx);
    }
    let context = Some(FILE_MANAGER_CONTEXT);
    // gpui-component's menus (Linux) show an action's last-registered
    // binding, the native macOS menu its first. So an action with a second
    // key has its primary key registered both before and after it.
    let quit = QUIT;
    bind(
        cx,
        mac,
        [
            KeyBinding::new(quit, Quit, None),
            KeyBinding::new("tab", SwitchPanel, context),
            KeyBinding::new("shift-tab", SwitchPanel, context),
            KeyBinding::new("up", CursorUp, context),
            KeyBinding::new("down", CursorDown, context),
            KeyBinding::new("home", CursorHome, context),
            KeyBinding::new("ctrl-home", CursorHome, context),
            KeyBinding::new("end", CursorEnd, context),
            KeyBinding::new("ctrl-end", CursorEnd, context),
            KeyBinding::new("pageup", PageUp, context),
            KeyBinding::new("pagedown", PageDown, context),
            KeyBinding::new("shift-up", SelectUp, context),
            KeyBinding::new("shift-down", SelectDown, context),
            KeyBinding::new("shift-pageup", SelectPageUp, context),
            KeyBinding::new("shift-pagedown", SelectPageDown, context),
            KeyBinding::new("shift-home", SelectHome, context),
            KeyBinding::new("shift-end", SelectEnd, context),
            KeyBinding::new("enter", Activate, context),
            KeyBinding::new("backspace", GoUp, context),
            KeyBinding::new("space", ToggleSelection, context),
            KeyBinding::new("insert", ToggleAndDown, context),
            KeyBinding::new("ctrl-a", SelectAll, context),
            // The keypad's keys, like TC.
            KeyBinding::new("add", SelectGroup, context),
            KeyBinding::new("subtract", DeselectGroup, context),
            KeyBinding::new("multiply", InvertSelection, context),
            KeyBinding::new("alt-add", SelectSameExtension, context),
            KeyBinding::new("alt-subtract", DeselectSameExtension, context),
            KeyBinding::new("alt-left", Back, context),
            KeyBinding::new("alt-right", Forward, context),
            KeyBinding::new("alt-down", FolderHistory, context),
            KeyBinding::new("alt-shift-enter", CountFolderSizes, context),
            KeyBinding::new("alt-enter", ShowProperties, context),
            KeyBinding::new("shift-enter", OpenWith, context),
            KeyBinding::new("alt-f7", FindFiles, context),
            KeyBinding::new("ctrl-shift-t", OpenTerminal, context),
            // Ctrl-= and Ctrl-- are the primary keys (shown in the menu), so each
            // is registered first and last; ctrl-add/ctrl-subtract are the keypad.
            KeyBinding::new("ctrl-=", ZoomIn, context),
            KeyBinding::new("ctrl-+", ZoomIn, context),
            KeyBinding::new("ctrl-add", ZoomIn, context),
            KeyBinding::new("ctrl-=", ZoomIn, context),
            KeyBinding::new("ctrl--", ZoomOut, context),
            KeyBinding::new("ctrl-subtract", ZoomOut, context),
            KeyBinding::new("ctrl--", ZoomOut, context),
            KeyBinding::new("ctrl-0", ZoomReset, context),
            // Only while a panel has focus: a text field's context is deeper, so
            // its own Ctrl-C/X/V and Ctrl-Ins/Shift-Ins win there. Ctrl-C and
            // Ctrl-V first and last, so both menus show them (Cmd on macOS).
            // Shift-Del stays delete permanently (TC's), so no twin for cut.
            KeyBinding::new("ctrl-c", CopyFiles, context),
            KeyBinding::new("ctrl-insert", CopyFiles, context),
            KeyBinding::new("ctrl-c", CopyFiles, context),
            KeyBinding::new("ctrl-x", CutFiles, context),
            KeyBinding::new("ctrl-v", PasteFiles, context),
            KeyBinding::new("shift-insert", PasteFiles, context),
            KeyBinding::new("ctrl-v", PasteFiles, context),
            KeyBinding::new("ctrl-shift-c", CopyName, context),
            KeyBinding::new("ctrl-alt-c", CopyFolderPath, context),
            KeyBinding::new("f2", Rename, context),
            KeyBinding::new("f3", View, context),
            KeyBinding::new("f4", Edit, context),
            KeyBinding::new("shift-f4", EditNewFile, context),
            KeyBinding::new("f5", Copy, context),
            KeyBinding::new("shift-f5", CopyHere, context),
            KeyBinding::new("f6", Move, context),
            KeyBinding::new("f7", MakeDirectory, context),
            KeyBinding::new("f8", Trash, context),
            KeyBinding::new("delete", Trash, context),
            KeyBinding::new("f8", Trash, context),
            KeyBinding::new("shift-f8", Delete, context),
            KeyBinding::new("shift-delete", Delete, context),
            KeyBinding::new("shift-f8", Delete, context),
            KeyBinding::new("alt-f5", Pack, context),
            // Alt-F9 like TC (Alt-F6 failed on Windows 95). Alt-F6 registered
            // first and last so both menus show it.
            KeyBinding::new("alt-f6", Extract, context),
            KeyBinding::new("alt-f9", Extract, context),
            KeyBinding::new("alt-f6", Extract, context),
            KeyBinding::new("alt-z", SyncOtherPanel, context),
            KeyBinding::new("ctrl-u", SwapPanels, context),
            KeyBinding::new("ctrl-t", NewTab, context),
            KeyBinding::new("ctrl-w", CloseTab, context),
            KeyBinding::new("ctrl-tab", NextTab, context),
            KeyBinding::new("ctrl-shift-tab", PrevTab, context),
            KeyBinding::new("ctrl-r", Reload, context),
            KeyBinding::new("ctrl-d", DirectoryHotlist, context),
            KeyBinding::new("ctrl-s", UserCommands, context),
            KeyBinding::new("ctrl-f", Connect, context),
            KeyBinding::new("alt-f1", MountsLeft, context),
            KeyBinding::new("alt-f2", MountsRight, context),
            KeyBinding::new("ctrl-.", ToggleHidden, context),
            KeyBinding::new("ctrl-,", OpenSettings, context),
            KeyBinding::new("ctrl-shift-p", CommandPalette, context),
            KeyBinding::new("escape", CancelSearch, context),
            KeyBinding::new("right", SearchNext, context),
            KeyBinding::new("left", SearchPrev, context),
        ],
    );
    // Everywhere: the main window, its dialogs and the viewers.
    bind(
        cx,
        mac,
        [
            KeyBinding::new("ctrl-k ctrl-t", CycleTheme, None),
            KeyBinding::new("ctrl-k ctrl-c", PushSharedClipboard, None),
        ],
    );
    bind(
        cx,
        mac,
        [KeyBinding::new(
            "ctrl-k ctrl-v",
            SharedClipboard,
            Some(FILE_MANAGER_CONTEXT),
        )],
    );
    // The in-window menu bar (Linux; macOS has the native one). "alt" alone
    // is gpui's modifier-only binding: Alt pressed and released with no
    // other key in between.
    if !mac {
        bind(
            cx,
            mac,
            [
                KeyBinding::new("f10", ToggleMenu, context),
                KeyBinding::new("alt", MenuAlt, context),
            ],
        );
        bind(
            cx,
            mac,
            crate::menus::TITLES
                .iter()
                .enumerate()
                .map(|(index, title)| {
                    KeyBinding::new(
                        alt_letter(crate::menus::letter(title)),
                        OpenMenu(index),
                        context,
                    )
                }),
        );
    }
    // Text fields: the classic clipboard keys next to gpui-base's Ctrl-C/X/V.
    // Registered after gpui-base's own, so Shift-Del cuts instead of deleting
    // a character.
    let input = Some(INPUT_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("ctrl-insert", input::Copy, input),
            KeyBinding::new("shift-delete", input::Cut, input),
            KeyBinding::new("shift-insert", input::Paste, input),
        ],
    );
    // Our dropdown. Its own contexts sit inside the dialog's, so Enter and
    // Escape reach it before the dialog's OK and Cancel.
    let closed = Some(DROPDOWN_CONTEXT);
    let list = Some(DROPDOWN_LIST_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("enter", dropdown::Open, closed),
            KeyBinding::new("space", dropdown::Open, closed),
            KeyBinding::new("alt-down", dropdown::Open, closed),
            KeyBinding::new("up", dropdown::Up, list),
            KeyBinding::new("down", dropdown::Down, list),
            KeyBinding::new("home", dropdown::First, list),
            KeyBinding::new("end", dropdown::Last, list),
            KeyBinding::new("pageup", dropdown::First, list),
            KeyBinding::new("pagedown", dropdown::Last, list),
            KeyBinding::new("enter", dropdown::Pick, list),
            KeyBinding::new("space", dropdown::Pick, list),
            KeyBinding::new("escape", dropdown::Close, list),
            KeyBinding::new("alt-up", dropdown::Close, list),
            KeyBinding::new("tab", dropdown::Close, list),
        ],
    );
    // More specific than the dialog's own Enter (always OK) and Root's Tab.
    let row = Some(BUTTON_ROW_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("left", PrevButton, row),
            KeyBinding::new("right", NextButton, row),
            KeyBinding::new("tab", TabNext, row),
            KeyBinding::new("shift-tab", TabPrev, row),
            KeyBinding::new("enter", PressButton, row),
            KeyBinding::new("space", PressButton, row),
            // A message box's text (see `ButtonRow::set_copy_text`).
            KeyBinding::new("ctrl-c", CopyText, row),
            KeyBinding::new("ctrl-insert", CopyText, row),
        ],
    );
    // More specific than the file manager's Up/Down/Enter/Escape.
    let popup = Some(HOTLIST_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("up", hotlist::Up, popup),
            KeyBinding::new("down", hotlist::Down, popup),
            KeyBinding::new("enter", hotlist::Pick, popup),
            KeyBinding::new("escape", hotlist::Close, popup),
        ],
    );
    let popup = Some(MOUNTS_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("up", mounts::Up, popup),
            KeyBinding::new("down", mounts::Down, popup),
            KeyBinding::new("enter", mounts::Pick, popup),
            KeyBinding::new("escape", mounts::Close, popup),
        ],
    );
    let popup = Some(SHARED_CLIP_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("up", shared_clip::Up, popup),
            KeyBinding::new("down", shared_clip::Down, popup),
            KeyBinding::new("home", shared_clip::First, popup),
            KeyBinding::new("end", shared_clip::Last, popup),
            KeyBinding::new("pageup", shared_clip::PageUp, popup),
            KeyBinding::new("pagedown", shared_clip::PageDown, popup),
            KeyBinding::new("delete", shared_clip::Remove, popup),
            KeyBinding::new("f3", shared_clip::View, popup),
        ],
    );
    let popup = Some(OPEN_WITH_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("up", open_with::Up, popup),
            KeyBinding::new("down", open_with::Down, popup),
            KeyBinding::new("enter", open_with::Pick, popup),
            KeyBinding::new("escape", open_with::Close, popup),
        ],
    );
    let popup = Some(LANGUAGE_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("up", language::Up, popup),
            KeyBinding::new("down", language::Down, popup),
            KeyBinding::new("enter", language::Pick, popup),
            KeyBinding::new("escape", language::Close, popup),
        ],
    );
    let list = Some(HOTLIST_LIST_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("up", hotlist_list::Up, list),
            KeyBinding::new("down", hotlist_list::Down, list),
            KeyBinding::new("delete", hotlist_list::Remove, list),
            KeyBinding::new("alt-up", hotlist_list::MoveUp, list),
            KeyBinding::new("alt-down", hotlist_list::MoveDown, list),
        ],
    );
    let results = Some(FIND_RESULTS_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("up", find_results::Up, results),
            KeyBinding::new("down", find_results::Down, results),
            KeyBinding::new("pageup", find_results::PageUp, results),
            KeyBinding::new("pagedown", find_results::PageDown, results),
            KeyBinding::new("home", find_results::Home, results),
            KeyBinding::new("end", find_results::End, results),
            KeyBinding::new("enter", find_results::Open, results),
            KeyBinding::new("f3", find_results::View, results),
            KeyBinding::new("f4", find_results::Edit, results),
            KeyBinding::new("space", find_results::Toggle, Some(FIND_OPTION_CONTEXT)),
            KeyBinding::new(
                "space",
                find_results::SkipOpen,
                Some(FIND_SKIP_BUTTON_CONTEXT),
            ),
            KeyBinding::new(
                "enter",
                find_results::SkipOpen,
                Some(FIND_SKIP_BUTTON_CONTEXT),
            ),
            KeyBinding::new("up", find_results::SkipUp, Some(FIND_SKIP_CONTEXT)),
            KeyBinding::new("down", find_results::SkipDown, Some(FIND_SKIP_CONTEXT)),
            KeyBinding::new("space", find_results::SkipToggle, Some(FIND_SKIP_CONTEXT)),
            KeyBinding::new("enter", find_results::SkipClose, Some(FIND_SKIP_CONTEXT)),
            KeyBinding::new("escape", find_results::SkipClose, Some(FIND_SKIP_CONTEXT)),
        ],
    );
    // Alt and a label's underlined letter, in every dialog (Alt-L is TC's
    // "Feed to listbox"). A letter no label marks passes on.
    // The button row takes them too: in a dialog of buttons alone the focus
    // is never anywhere else.
    for context in [DIALOG_KEYS_CONTEXT, BUTTON_ROW_CONTEXT] {
        bind(
            cx,
            mac,
            ('a'..='z').map(|letter| {
                KeyBinding::new(alt_letter(letter), DialogAlt(letter), Some(context))
            }),
        );
    }
    let ctx = Some(VIEWER_CONTEXT);
    bind(
        cx,
        mac,
        [
            KeyBinding::new("escape", viewer::Close, ctx),
            KeyBinding::new("q", viewer::Close, ctx),
            // Without a window manager (or where it doesn't take Alt-F4), close
            // only this window instead of quitting the app.
            KeyBinding::new("alt-f4", viewer::Close, ctx),
            KeyBinding::new("f4", viewer::Edit, ctx),
            KeyBinding::new("up", viewer::LineUp, ctx),
            KeyBinding::new("down", viewer::LineDown, ctx),
            KeyBinding::new("pageup", viewer::PageUp, ctx),
            KeyBinding::new("pagedown", viewer::PageDown, ctx),
            KeyBinding::new("home", viewer::Start, ctx),
            KeyBinding::new("ctrl-home", viewer::Start, ctx),
            KeyBinding::new("end", viewer::End, ctx),
            KeyBinding::new("ctrl-end", viewer::End, ctx),
            KeyBinding::new("w", viewer::ToggleWrap, ctx),
            KeyBinding::new("a", viewer::ToggleAscii, ctx),
            KeyBinding::new("t", viewer::ShowText, ctx),
            KeyBinding::new("s", viewer::ShowSource, ctx),
            KeyBinding::new("h", viewer::ShowHex, ctx),
            KeyBinding::new("m", viewer::ShowMarkdown, ctx),
            KeyBinding::new("i", viewer::ShowImage, ctx),
            KeyBinding::new("l", viewer::PickLanguage, ctx),
            KeyBinding::new("ctrl-r", viewer::Reload, ctx),
            KeyBinding::new("left", viewer::ScrollLeft, ctx),
            KeyBinding::new("right", viewer::ScrollRight, ctx),
            KeyBinding::new("ctrl-f", viewer::Find, ctx),
            KeyBinding::new("f3", viewer::FindNext, ctx),
            KeyBinding::new("enter", viewer::FindNext, ctx),
            KeyBinding::new("shift-f3", viewer::FindPrevious, ctx),
            KeyBinding::new("ctrl-a", viewer::SelectAll, ctx),
            KeyBinding::new("ctrl-c", viewer::Copy, ctx),
            KeyBinding::new("ctrl-insert", viewer::Copy, ctx),
            // The viewer's own level; primary keys first and last, as above.
            KeyBinding::new("ctrl-=", viewer::ZoomIn, ctx),
            KeyBinding::new("ctrl-+", viewer::ZoomIn, ctx),
            KeyBinding::new("ctrl-add", viewer::ZoomIn, ctx),
            KeyBinding::new("ctrl-=", viewer::ZoomIn, ctx),
            KeyBinding::new("ctrl--", viewer::ZoomOut, ctx),
            KeyBinding::new("ctrl-subtract", viewer::ZoomOut, ctx),
            KeyBinding::new("ctrl--", viewer::ZoomOut, ctx),
            KeyBinding::new("ctrl-0", viewer::ZoomReset, ctx),
            // The typed character, so it works on every layout.
            KeyBinding::new("?", viewer::Help, ctx),
        ],
    );
    // Cmd-W closes a window on macOS (Ctrl-W means nothing in the viewer).
    if mac {
        bind(cx, mac, [KeyBinding::new("cmd-w", viewer::Close, ctx)]);
    }
}
