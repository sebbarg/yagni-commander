//! Files dropped on a panel from another app (`crate::drag_drop`): copied
//! into the folder, as Ctrl-V copies files another app put on the
//! clipboard. Dragging rows out needs nothing here: gpui hands the files
//! to macOS.

use std::ffi::OsString;
use std::path::PathBuf;

use gpui_kit::{Context, Window};
use yagni_commander_core::{Command, Side};

use super::FileManager;
use super::commands::show_error;
use super::file_ops::Kind;
use crate::drag_drop::NOT_SUPPORTED;

impl FileManager {
    /// Turns drag and drop on or off in both panels (on only on macOS;
    /// app tests turn it on).
    #[cfg(test)]
    pub(crate) fn set_drag_and_drop(&mut self, on: bool, cx: &mut Context<Self>) {
        self.drag_and_drop = on;
        for panel in [&self.left, &self.right] {
            panel.update(cx, |panel, cx| {
                panel.drag_and_drop = on;
                cx.notify();
            });
        }
    }

    /// Files dropped on `side`: copied into its folder `into` (a row's
    /// name), else into the panel's own. The panel becomes the active one,
    /// and its selection stays.
    pub(super) fn drop_files(
        &mut self,
        side: Side,
        into: Option<OsString>,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.drag_and_drop {
            show_error(
                "Drag and drop",
                NOT_SUPPORTED,
                Some(self.focus.clone()),
                window,
                cx,
            );
            return;
        }
        if paths.is_empty() {
            return;
        }
        self.execute(Command::Focus(side), cx);
        if self.active_loading(cx) || self.refuse_read_only_target(window, cx) {
            return;
        }
        let folder = self.active_panel(cx).path().to_path_buf();
        let dir = match into {
            Some(name) => folder.join(name),
            None => folder,
        };
        if self.copy_into(Kind::Copy, paths, None, dir, "Cannot copy", window, cx)
            && let Some(running) = &mut self.job
        {
            running.keeps_selection = true;
        }
    }
}
