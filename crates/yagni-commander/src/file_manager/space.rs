//! The footers' free space when the window gets focus: something outside the
//! app may have filled or freed the disk without touching the panels'
//! folders. Otherwise the number comes with each directory read (core
//! `Listing::free_space`). One plain thread per folder, like `loads.rs`: the call
//! may never return on a dead network mount.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use gpui_kit::Context;
use yagni_commander_core::{Side, free_space};

use super::FileManager;
use super::commands::OPENER_POLL;

/// The lookups in progress, by folder.
#[derive(Default)]
pub(crate) struct SpaceLookups {
    running: Vec<(PathBuf, Receiver<Option<u64>>)>,
    polling: bool,
}

#[cfg(test)]
impl SpaceLookups {
    pub(crate) fn is_polling(&self) -> bool {
        self.polling
    }

    /// A lookup of `dir` that hangs until the sender answers.
    pub(crate) fn hold(&mut self, dir: PathBuf) -> std::sync::mpsc::Sender<Option<u64>> {
        let (send, result) = std::sync::mpsc::channel();
        self.running.push((dir, result));
        send
    }
}

impl FileManager {
    /// Asks again for the space of the folders both sides show.
    pub(super) fn refresh_space(&mut self, cx: &mut Context<Self>) {
        let commander = self.commander.read(cx);
        let mut dirs: Vec<PathBuf> = [Side::Left, Side::Right]
            .into_iter()
            .filter_map(|side| commander.panel(side).space_dir())
            .map(PathBuf::from)
            .collect();
        dirs.dedup();
        // Tests read inline (see `start_loads`).
        if self.load.is_none() {
            for dir in dirs {
                let free = free_space(&dir);
                self.found_space(&dir, free, cx);
            }
            return;
        }
        for dir in dirs {
            // Still hanging from an earlier focus: no second thread.
            if self.space.running.iter().any(|(d, _)| *d == dir) {
                continue;
            }
            let (send, result) = std::sync::mpsc::channel();
            let thread = std::thread::Builder::new().name("disk-space".into());
            let started = thread.spawn({
                let dir = dir.clone();
                move || {
                    let _ = send.send(free_space(&dir));
                }
            });
            if started.is_ok() {
                self.space.running.push((dir, result));
            }
        }
        if self.space.polling || self.space.running.is_empty() {
            return;
        }
        self.space.polling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(OPENER_POLL).await;
                if !matches!(this.update(cx, |this, cx| this.poll_space(cx)), Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Takes the finished lookups. Returns whether any still runs.
    fn poll_space(&mut self, cx: &mut Context<Self>) -> bool {
        let mut found = Vec::new();
        self.space
            .running
            .retain(|(dir, result)| match result.try_recv() {
                Ok(free) => {
                    found.push((dir.clone(), free));
                    false
                }
                Err(TryRecvError::Disconnected) => false,
                Err(TryRecvError::Empty) => true,
            });
        for (dir, free) in found {
            self.found_space(&dir, free, cx);
        }
        self.space.polling = !self.space.running.is_empty();
        self.space.polling
    }

    fn found_space(&mut self, dir: &std::path::Path, free: Option<u64>, cx: &mut Context<Self>) {
        self.commander.update(cx, |c, cx| {
            if c.set_free_space(dir, free) {
                cx.notify();
            }
        });
    }
}
