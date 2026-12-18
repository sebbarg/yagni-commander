//! Drag and drop with Finder (SPEC, File list; macOS only): a row drags
//! its files out of the window as copies, and files dropped on a panel are
//! copied in (`file_manager/drag_drop.rs`). Nothing is dropped between our
//! own panels: a row's drag carries `DraggedFiles`, which no panel takes.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use gpui_kit::{
    App, Context, Entity, ExternalDragPayload, FileDragPaths, SharedString, Window, div, prelude::*,
};
use yagni_commander_core::{Commander, EntryKind, Panel, Side};

use crate::theme::{Theme, popup_frame};
use crate::zoom::rems_from_px;

/// Whether this platform drags and drops files: macOS only. gpui can't
/// drag files out under X11, and under Wayland it offers the target a move
/// and draws no drag image.
pub(crate) const SUPPORTED: bool = cfg!(target_os = "macos");

/// What a dropped file shows on a platform without drag and drop.
pub(crate) const NOT_SUPPORTED: &str = "Drag and drop works only on macOS for now.";

/// A row's drag: its entry, by name, on the front tab of `side`.
pub(crate) struct DraggedFiles {
    pub commander: Entity<Commander>,
    pub side: Side,
    pub name: OsString,
}

impl DraggedFiles {
    /// The files macOS gets once the drag leaves the window.
    pub(crate) fn payload(&self, cx: &App) -> Option<ExternalDragPayload> {
        let paths = drag_paths(self.commander.read(cx).panel(self.side), &self.name);
        (!paths.is_empty()).then(|| ExternalDragPayload::Files(FileDragPaths::new(paths)))
    }

    /// What follows the pointer inside the window.
    pub(crate) fn preview(&self, cx: &mut App) -> Entity<DragPreview> {
        let paths = drag_paths(self.commander.read(cx).panel(self.side), &self.name);
        let text = match paths.as_slice() {
            [(one, _)] => one
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            more => format!("{} entries", more.len()),
        };
        cx.new(|_| DragPreview { text: text.into() })
    }
}

/// The files a drag from the row named `name` hands over, each with
/// whether it is a folder: the selection when that row is selected, else
/// the row alone (as in Finder and TC), never "..".
pub(crate) fn drag_paths(panel: &Panel, name: &OsStr) -> Vec<(PathBuf, bool)> {
    let Some(entry) = panel.entries().iter().find(|entry| entry.name == name) else {
        return Vec::new();
    };
    let entries = if panel.is_selected(entry) {
        panel.selection().collect()
    } else {
        vec![entry]
    };
    entries
        .into_iter()
        .filter(|entry| entry.kind != EntryKind::Parent)
        .map(|entry| (panel.path().join(&entry.name), entry.kind == EntryKind::Dir))
        .collect()
}

/// The name, or the count, under the pointer while it is in the window.
pub(crate) struct DragPreview {
    text: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        popup_frame(div(), theme)
            .px(rems_from_px(8.0))
            .py(rems_from_px(2.0))
            .text_color(theme.colors.text)
            .whitespace_nowrap()
            .child(self.text.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yagni_commander_core::Command;

    /// A commander on a folder with folder `a`, files `f` and `g`.
    fn commander() -> (tempfile::TempDir, Commander) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("a")).unwrap();
        std::fs::write(tmp.path().join("f"), b"").unwrap();
        std::fs::write(tmp.path().join("g"), b"").unwrap();
        let mut commander = Commander::new(tmp.path(), tmp.path(), false).unwrap();
        commander.run_loads_now();
        (tmp, commander)
    }

    #[test]
    fn an_unselected_row_drags_alone_and_a_selected_one_the_selection() {
        let (tmp, mut c) = commander();
        let dir = tmp.path().to_path_buf();
        let paths = |c: &Commander, name: &str| drag_paths(c.panel(Side::Left), OsStr::new(name));
        assert_eq!(paths(&c, "a"), [(dir.join("a"), true)]);
        assert_eq!(paths(&c, "f"), [(dir.join("f"), false)]);
        // Select `a` and `g`.
        for command in [
            Command::CursorDown,
            Command::ToggleSelection,
            Command::CursorEnd,
            Command::ToggleSelection,
        ] {
            c.execute(command);
        }
        let both = [(dir.join("a"), true), (dir.join("g"), false)];
        assert_eq!(paths(&c, "g"), both);
        assert_eq!(paths(&c, "a"), both);
        assert_eq!(paths(&c, "f"), [(dir.join("f"), false)], "not selected");
        assert!(paths(&c, "..").is_empty());
        assert!(paths(&c, "gone").is_empty());
    }
}
