//! One side of the file manager: the tab header, then the tab in front:
//! path header, column headers, the entry list and a summary footer. Reads its panel from the shared [`Commander`].

use std::collections::HashMap;
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui_kit::{
    App, Context, DispatchPhase, Div, DragMoveEvent, Entity, EventEmitter, ExternalPaths,
    FocusHandle, HitboxBehavior, MouseButton, MouseDownEvent, MouseUpEvent, Rgba, ScrollStrategy,
    SharedString, Stateful, Subscription, UniformListScrollHandle, Window, canvas, div, prelude::*,
    px, relative, uniform_list,
};
use yagni_commander_core::{
    Command, Commander, Entry, EntryKind, PanelId, Side, SortKey, Summary, format_size,
};

use gpui_kit::component::{Icon, IconName};
use yagni_commander_core::{icons, label};

use crate::columns::{
    CELL_SPACING, CELL_TEXT, Column, HEADER_TEXT, Widths, text_width, visible_columns,
};
use crate::drag_drop::DraggedFiles;
use crate::file_manager::{execute, panel_width};
use crate::theme::{Colors, Theme};
use crate::zoom::{Zoom, rems_from_px, scaled};

const ROW_HEIGHT: f32 = 22.0;

/// One row's height in px at the current UI level.
pub fn row_height(cx: &App) -> f32 {
    scaled(ROW_HEIGHT, Zoom::get(cx).ui)
}

pub(crate) const HEADER_HEIGHT: f32 = 32.0;
const TAB_HEIGHT: f32 = 26.0;
/// The empty strip above the tabs, part of `TAB_HEIGHT`.
pub(crate) const ABOVE_TABS: f32 = 4.0;
/// A tab's width while they all fit; then they shrink evenly.
const TAB_WIDTH: f32 = 160.0;
const COLUMN_HEADER_HEIGHT: f32 = 26.0;
/// Distance from a panel's top to the bottom of its path header, where the
/// mounts dropdown opens.
pub(crate) const BELOW_HEADER: f32 = TAB_HEIGHT + HEADER_HEIGHT;
const FOOTER_HEIGHT: f32 = 24.0;
const FOOTER_TEXT: f32 = 12.0;
/// Space between the footer's parts.
const FOOTER_GAP: f32 = 10.0;
/// The least space between the totals and the free space, so they don't
/// read as one line.
const SPACE_GAP: f32 = 20.0;
/// The quick search box's horizontal padding.
const SEARCH_PADDING: f32 = 6.0;
/// Space between a row's edge and its first and last cell.
const ROW_PADDING: f32 = 10.0;

pub struct PanelView {
    commander: Entity<Commander>,
    side: Side,
    scroll: UniformListScrollHandle,
    /// The cursor last scrolled into view. Scrolling only follows actual
    /// cursor moves (or a tab switch), so mouse-wheel scrolling isn't undone
    /// by unrelated updates such as activity in the other panel.
    revealed: Option<Revealed>,
    /// The scroll offset in rows each tab's view had when it left a folder, so coming
    /// back (to the parent, or to the tab) shows the folder as it was. Only
    /// live tabs and folders on the way up from each tab's folder are kept.
    tops: HashMap<(PanelId, PathBuf), f32>,
    /// The UI level the scroll offset (in px) was last valid for.
    level: f32,
    /// The left panel's share of the width (`FileManager`'s divider).
    pub split: f32,
    /// `FileManager`'s focus: the cursor bar is bright only while it has
    /// focus in the active window, so an open popup or dialog, a menu, or
    /// another app in front mutes it.
    focus: FocusHandle,
    /// The Git branch shown at the right of the path header
    /// (`file_manager/git.rs`).
    git: Option<(SharedString, bool)>,
    /// Whether rows drag their files out and dropped files show where they
    /// go (`drag_drop::SUPPORTED`; app tests turn it on).
    pub drag_and_drop: bool,
    /// Files from another app over this panel: their paths...
    drop_over: Option<Vec<PathBuf>>,
    /// ...and the folder row they are over (its index and name).
    drop_row: Option<(usize, OsString)>,
    _subscriptions: Vec<Subscription>,
}

/// Files another app dropped on this panel: into the folder `into` (a
/// row's name) or else the panel's own.
pub enum PanelEvent {
    Dropped {
        into: Option<OsString>,
        paths: Vec<PathBuf>,
    },
}

impl EventEmitter<PanelEvent> for PanelView {}

struct Revealed {
    tab: usize,
    id: PanelId,
    path: PathBuf,
    cursor: usize,
    name: Option<OsString>,
}

impl PanelView {
    pub fn new(
        commander: Entity<Commander>,
        side: Side,
        focus: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe(&commander, |this, _, cx| {
            this.reveal_cursor(cx);
            cx.notify();
        });
        // The list keeps its offset in px: on a zoom, scale it so the same
        // top row stays, then bring the cursor back in view.
        let zoom = cx.observe_global::<Zoom>(|this, cx| this.rezoom(cx));
        Self {
            commander,
            side,
            scroll: UniformListScrollHandle::new(),
            revealed: None,
            tops: HashMap::new(),
            level: Zoom::get(cx).ui,
            split: crate::file_manager::START_SPLIT,
            focus,
            git: None,
            drag_and_drop: crate::drag_drop::SUPPORTED,
            drop_over: None,
            drop_row: None,
            _subscriptions: vec![subscription, zoom],
        }
    }

    /// Whether this panel's cursor bar is bright: the active panel, while
    /// the file manager has focus in the active window. gpui redraws the
    /// window on every focus and activation change.
    pub fn cursor_bright(&self, window: &Window, cx: &App) -> bool {
        self.commander.read(cx).active() == self.side
            && window.is_window_active()
            && self.focus.is_focused(window)
    }

    /// Distance from the panel's top to the bottom of the cursor row, in px
    /// at the UI level, where the Open with popup opens. From the last
    /// frame's scroll offset; the cursor doesn't move while it is open.
    pub fn below_cursor(&self, cx: &App) -> f32 {
        let level = Zoom::get(cx).ui;
        let cursor = self.commander.read(cx).panel(self.side).cursor();
        // Zero or less: how far the list is scrolled down.
        let scrolled = f32::from(self.scroll.0.borrow().base_handle.offset().y);
        let rows = (cursor + 1) as f32 * row_height(cx) + scrolled;
        // Past the body's 1 px top border.
        scaled(BELOW_HEADER + COLUMN_HEADER_HEIGHT, level) + 1.0 + rows.max(0.0)
    }

    /// Number of fully visible rows, once the list has been laid out.
    pub fn visible_rows(&self, cx: &App) -> Option<usize> {
        let height = f32::from(self.scroll.0.borrow().base_handle.bounds().size.height);
        (height > 0.0).then(|| (height / row_height(cx)) as usize)
    }

    fn rezoom(&mut self, cx: &mut Context<Self>) {
        let level = Zoom::get(cx).ui;
        if level == self.level {
            return;
        }
        {
            let handle = self.scroll.0.borrow();
            let mut offset = handle.base_handle.offset();
            offset.y *= level / self.level;
            handle.base_handle.set_offset(offset);
        }
        self.level = level;
        let cursor = self.commander.read(cx).panel(self.side).cursor();
        self.scroll.scroll_to_item(cursor, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn reveal_cursor(&mut self, cx: &mut Context<Self>) {
        let commander = self.commander.read(cx);
        let panel = commander.panel(self.side);
        let now = Revealed {
            tab: commander.tabs(self.side).index(),
            id: panel.id(),
            path: panel.path().to_path_buf(),
            cursor: panel.cursor(),
            name: panel.cursor_entry().map(|e| e.name.clone()),
        };
        if let Some(last) = &self.revealed
            && last.tab == now.tab
            && last.path == now.path
        {
            if last.cursor == now.cursor {
                return;
            }
            // The same entry, moved by a re-read (entries came or went
            // above it, maybe once a second): follow it only if it was in
            // view, so a wheel-scrolled view stays where it was put.
            if last.name == now.name && !self.in_view(last.cursor, cx) {
                self.revealed = Some(now);
                return;
            }
        }
        // Another folder or tab: remember where this one's view was, and
        // put the new one back where it was if the cursor is still in it.
        // The scroll offset is still the old folder's here. Only on arrival:
        // later cursor moves in the folder must not snap back to it.
        let last = self.revealed.take();
        let arrived = last
            .as_ref()
            .is_none_or(|last| (last.id, &last.path) != (now.id, &now.path));
        if arrived
            && let Some(last) = last
            && let Some(top) = self.top_row(cx)
        {
            self.tops.insert((last.id, last.path), top);
        }
        let commander = self.commander.read(cx);
        let tabs = commander.tabs(self.side);
        self.tops.retain(|(id, path), _| {
            tabs.iter()
                .any(|panel| panel.id() == *id && panel.path().starts_with(path))
        });
        let rows = self.visible_rows(cx).unwrap_or(0) as f32;
        let cursor = now.cursor as f32;
        let saved = if arrived {
            self.tops.remove(&(now.id, now.path.clone()))
        } else {
            None
        };
        match saved {
            // The list clamps an offset past its end on layout.
            Some(top) if top <= cursor && cursor + 1.0 <= top + rows => {
                let mut state = self.scroll.0.borrow_mut();
                state.deferred_scroll_to_item = None;
                let mut offset = state.base_handle.offset();
                offset.y = px(-top * row_height(cx));
                state.base_handle.set_offset(offset);
            }
            _ => self
                .scroll
                .scroll_to_item(now.cursor, ScrollStrategy::Nearest),
        }
        self.revealed = Some(now);
    }

    /// The scroll offset in rows (so a zoom in between doesn't matter),
    /// once the list has been laid out.
    fn top_row(&self, cx: &App) -> Option<f32> {
        self.visible_rows(cx)?;
        let offset = f32::from(self.scroll.0.borrow().base_handle.offset().y);
        Some((-offset / row_height(cx)).max(0.0))
    }

    /// Whether row `ix` is on screen (true before the list's first layout).
    fn in_view(&self, ix: usize, cx: &App) -> bool {
        let Some(rows) = self.visible_rows(cx) else {
            return true;
        };
        let offset = f32::from(self.scroll.0.borrow().base_handle.offset().y);
        let top = (-offset / row_height(cx)).floor().max(0.0) as usize;
        (top..=top + rows).contains(&ix)
    }

    /// The columns that fit this panel's width in `window`, and their
    /// widths (Owner sized to this panel's owners).
    fn columns(&self, window: &Window, cx: &App) -> (Vec<&'static Column>, Widths) {
        let ui = Zoom::get(cx).ui;
        let viewport = f32::from(window.viewport_size().width);
        // Inside the 1 px border and the row padding.
        let width =
            panel_width(self.side, viewport, self.split, ui) - 2.0 - 2.0 * scaled(ROW_PADDING, ui);
        let commander = self.commander.read(cx);
        let owners = commander.panel(self.side).owners();
        let widths = Widths::get(cx).with_owners(owners, |owner| {
            text_width(window, cx, owner, CELL_TEXT, Default::default())
        });
        (visible_columns(commander, width, ui, &widths), widths)
    }

    /// The free space at the right of the footer, if it leaves `totals` and
    /// the quick search box whole.
    fn space_part(
        &self,
        free: Option<u64>,
        totals: &str,
        search: Option<&str>,
        window: &Window,
        cx: &App,
    ) -> Option<Div> {
        let ui = Zoom::get(cx).ui;
        let width_of = |text: &str| {
            text_width(
                window,
                cx,
                text,
                scaled(FOOTER_TEXT, ui),
                Default::default(),
            )
        };
        let viewport = f32::from(window.viewport_size().width);
        // Inside the 1 px border and the footer's padding.
        let footer =
            panel_width(self.side, viewport, self.split, ui) - 2.0 - 2.0 * scaled(ROW_PADDING, ui);
        let box_width = search.map_or(0.0, |prefix| {
            // With its 1 px border and the gap after it.
            width_of(prefix) + 2.0 + scaled(2.0 * SEARCH_PADDING + FOOTER_GAP, ui)
        });
        let room = footer - box_width - width_of(totals) - scaled(SPACE_GAP, ui);
        let text = format!("{} free", format_size(free?));
        (width_of(&text) <= room).then(|| {
            div()
                .debug_selector(|| format!("space-{}", side_name(self.side)))
                .ml_auto()
                .flex_none()
                .whitespace_nowrap()
                .child(text)
        })
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let (columns, widths) = self.columns(window, cx);
        let side = self.side;
        let colors = &Theme::get(cx).colors;
        let commander = self.commander.read(cx);
        let panel = commander.panel(side);
        let bright = self.cursor_bright(window, cx);
        let icons = commander.shows_icons();
        // Only files on this machine can be handed to another app.
        let drags = self.drag_and_drop && !panel.in_archive() && !panel.is_remote();
        let drop_row = self
            .drop_row
            .as_ref()
            .filter(|_| self.drag_and_drop)
            .map(|(ix, _)| *ix);
        range
            .map(|ix| {
                let entry = &panel.entries()[ix];
                // The folder dropped files would go into: lit like the
                // bright cursor bar.
                let target = drop_row == Some(ix);
                let row = RowState {
                    cursor: if target {
                        Some(true)
                    } else {
                        (ix == panel.cursor()).then_some(bright)
                    },
                    selected: panel.is_selected(entry),
                };
                let icon = icons.then(|| icon_slot(commander.icon(side, entry), side, ix));
                let folder = entry.kind == EntryKind::Dir;
                let name = entry.name.clone();
                entry_row(entry, row, colors, &columns, &widths, icon)
                    .id(("row", ix))
                    .debug_selector(|| format!("row-{}-{ix}", side_name(side)))
                    .when(drags && entry.kind != EntryKind::Parent, |row| {
                        row.on_drag(
                            DraggedFiles {
                                commander: self.commander.clone(),
                                side,
                                name: name.clone(),
                            },
                            |drag, _, _, cx| drag.preview(cx),
                        )
                        .external_drag_payload(|drag: &DraggedFiles, _, cx| drag.payload(cx))
                    })
                    // Not `on_drop`: see `drop_catcher`.
                    .when(folder, |row| {
                        row.on_drag_move(cx.listener(
                            move |this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                                let over = event.bounds.contains(&event.event.position);
                                let here = this.drop_row.as_ref().map(|(at, _)| *at) == Some(ix);
                                if over && !here {
                                    this.drop_row = Some((ix, name.clone()));
                                    cx.notify();
                                } else if !over && here {
                                    this.drop_row = None;
                                    cx.notify();
                                }
                            },
                        ))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            execute(&this.commander, Command::CursorTo(side, ix), cx);
                            if event.click_count == 2 {
                                // Like Enter, so a file opens too.
                                window.dispatch_action(Box::new(crate::actions::Activate), cx);
                            }
                        }),
                    )
            })
            .collect()
    }

    /// One tab per panel of this side, the one in front joined to the body
    /// below it. A click brings a tab (and this side) to the front.
    fn render_tabs(&self, cx: &mut Context<Self>) -> Div {
        let side = self.side;
        let colors = &Theme::get(cx).colors;
        let commander = self.commander.read(cx);
        let tabs = commander.tabs(side);
        let front = tabs.index();
        // The tab in front takes the path header's color, so it reads as
        // the top of the panel below it.
        // Its text matches the path header's too: bright on the active
        // side, dim on the other.
        let (front_bg, front_text) = if commander.active() == side {
            (colors.header_active_bg, colors.text)
        } else {
            (colors.header_bg, colors.text_dim)
        };
        div()
            .h(rems_from_px(TAB_HEIGHT))
            .flex_none()
            .flex()
            .items_end()
            .gap(rems_from_px(2.0))
            .text_size(rems_from_px(12.0))
            .children(tabs.iter().enumerate().map(|(ix, panel)| {
                let is_front = ix == front;
                div()
                    .debug_selector(move || format!("tab-{}-{ix}", side_name(side)))
                    .flex_basis(rems_from_px(TAB_WIDTH))
                    .flex_shrink(1.0)
                    .min_w_0()
                    .h(rems_from_px(TAB_HEIGHT - ABOVE_TABS))
                    .px(rems_from_px(10.0))
                    .flex()
                    .items_center()
                    .rounded_t(rems_from_px(6.0))
                    .border_t_1()
                    .border_l_1()
                    .border_r_1()
                    .border_color(colors.border)
                    .bg(if is_front { front_bg } else { colors.panel_bg })
                    .text_color(if is_front {
                        front_text
                    } else {
                        colors.text_dim
                    })
                    .cursor_pointer()
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(tab_label(panel)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            execute(&this.commander, Command::SelectTab(side, ix), cx);
                        }),
                    )
            }))
    }

    /// Clickable column titles; clicking sorts the panel by that column.
    fn render_column_headers(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let (columns, widths) = self.columns(window, cx);
        let side = self.side;
        let colors = &Theme::get(cx).colors;
        let commander = self.commander.read(cx);
        let sort = commander.panel(side).sort();
        div()
            .h(rems_from_px(COLUMN_HEADER_HEIGHT))
            .flex_none()
            .px(rems_from_px(ROW_PADDING))
            .flex()
            .items_center()
            .gap(rems_from_px(CELL_SPACING))
            .border_b_1()
            .border_color(colors.border)
            .text_size(rems_from_px(HEADER_TEXT))
            .children(columns.into_iter().map(|column| {
                let key = column.key;
                column
                    .cell(&widths)
                    .debug_selector(|| format!("header-{}-{:?}", side_name(side), key))
                    .cursor_pointer()
                    .text_color(if sort.key == key {
                        colors.text
                    } else {
                        colors.text_secondary
                    })
                    .child(column.header(sort))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            execute(&this.commander, Command::SortBy(side, key), cx);
                        }),
                    )
            }))
    }
}

impl PanelView {
    /// The mounts dropdown's button at the left end of the path header: the
    /// "you are here" folder glyph (while icons are on; accent on the active
    /// side) and a chevron. It acts in the capture phase and stops there, so
    /// a click on it while the dropdown is open closes it rather than
    /// closing and reopening it (the dropdown's own click-outside handler
    /// would run first otherwise).
    fn mounts_button(
        &self,
        shows_icons: bool,
        is_active: bool,
        colors: &Colors,
    ) -> impl IntoElement {
        let side = self.side;
        let hover_bg = colors.panel_bg;
        div()
            .id("mounts-button")
            .debug_selector(move || format!("mounts-{}", side_name(side)))
            .flex_none()
            .flex()
            .items_center()
            .gap(rems_from_px(2.0))
            .px(rems_from_px(4.0))
            .py(rems_from_px(2.0))
            .rounded(rems_from_px(4.0))
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button != MouseButton::Left {
                    return;
                }
                cx.stop_propagation();
                let action: Box<dyn gpui_kit::Action> = match side {
                    Side::Left => Box::new(crate::actions::MountsLeft),
                    Side::Right => Box::new(crate::actions::MountsRight),
                };
                window.dispatch_action(action, cx);
            })
            .when(shows_icons, |button| {
                button.child(
                    div()
                        .debug_selector(move || format!("pwd-{}", side_name(side)))
                        .font_family(icons::FONT_FAMILY)
                        .text_color(if is_active {
                            colors.accent
                        } else {
                            colors.text_dim
                        })
                        .child(icons::CURRENT_FOLDER.to_string()),
                )
            })
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(rems_from_px(12.0))
                    .text_color(if is_active {
                        colors.text_secondary
                    } else {
                        colors.text_dim
                    }),
            )
    }
}

/// The Git dot's diameter: between `•` and `●` in the UI font.
const DIRTY_DOT: f32 = 7.0;

impl PanelView {
    /// The Git branch for the path header and whether anything changed,
    /// `None` for none.
    pub(crate) fn set_git(&mut self, git: Option<(SharedString, bool)>, cx: &mut Context<Self>) {
        if self.git != git {
            self.git = git;
            cx.notify();
        }
    }

    /// The branch at the right of the path header, after a branch glyph
    /// while icons are on, and a dot when anything changed: drawn, not a
    /// character, since `•` is tiny and `●` large in the UI font. A long
    /// branch name is cut before the path is.
    fn git_part(&self, icons: bool, is_active: bool, colors: &Colors) -> Option<Div> {
        let (label, dirty) = self.git.clone()?;
        let color = if is_active {
            colors.text_secondary
        } else {
            colors.text_dim
        };
        Some(
            div()
                .debug_selector(|| format!("git-{}", side_name(self.side)))
                .ml_auto()
                .flex()
                .flex_shrink(1.0)
                .min_w(rems_from_px(40.0))
                .max_w(relative(0.5))
                .items_center()
                .gap(rems_from_px(4.0))
                .whitespace_nowrap()
                .text_color(color)
                .when(icons, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .font_family(icons::FONT_FAMILY)
                            .child(icons::GIT_BRANCH.to_string()),
                    )
                })
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(label),
                )
                .when(dirty, |d| {
                    d.child(
                        div()
                            .debug_selector(|| format!("git-dirty-{}", side_name(self.side)))
                            .flex_none()
                            .ml(rems_from_px(2.0))
                            .size(rems_from_px(DIRTY_DOT))
                            .rounded_full()
                            .bg(color),
                    )
                }),
        )
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The files went elsewhere, or out of the window.
        if !cx.has_active_drag() {
            self.drop_over = None;
            self.drop_row = None;
        }
        let tabs = self.render_tabs(cx);
        let colors = &Theme::get(cx).colors;
        let commander = self.commander.read(cx);
        let panel = commander.panel(self.side);
        let is_active = commander.active() == self.side;
        // Shown once a read has taken a while (see `file_manager/loads.rs`).
        let loading = panel
            .loading()
            .filter(|l| l.visible)
            .map(|l| loading_text(&l.path, l.entries_read()));

        let header = div()
            .h(rems_from_px(HEADER_HEIGHT))
            .flex_none()
            // The mounts button's own padding brings its glyph to 10 px.
            .pl(rems_from_px(6.0))
            .pr(rems_from_px(10.0))
            .flex()
            .items_center()
            .bg(if is_active {
                colors.header_active_bg
            } else {
                colors.header_bg
            })
            .text_color(if is_active {
                colors.text
            } else {
                colors.text_dim
            })
            .gap(rems_from_px(8.0))
            // "You are here" (an accent glyph on the active side) and the
            // mounts dropdown.
            .child(self.mounts_button(commander.shows_icons(), is_active, colors))
            .child(match &loading {
                Some(text) => div()
                    .debug_selector(|| format!("loading-{}", side_name(self.side)))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .child(text.clone()),
                None => {
                    let (prefix, path) = header_parts(panel);
                    div()
                        .flex()
                        .min_w_0()
                        .whitespace_nowrap()
                        .when_some(prefix, |d, prefix| {
                            d.child(
                                div()
                                    .debug_selector(|| {
                                        format!("results-prefix-{}", side_name(self.side))
                                    })
                                    .flex_none()
                                    .child(prefix),
                            )
                        })
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis_start()
                                .child(path),
                        )
                }
            })
            .children(self.git_part(commander.shows_icons(), is_active, colors));

        // The quick search box sits in the active panel's footer while open.
        let prefix = commander.search().filter(|_| is_active);
        let totals = footer_text(&panel.summary());
        let space = self.space_part(panel.free_space(), &totals, prefix, window, cx);
        let search = prefix.map(|prefix| {
            div()
                .debug_selector(|| format!("search-{}", side_name(self.side)))
                .flex_none()
                .max_w(relative(0.6))
                .overflow_hidden()
                .whitespace_nowrap()
                .px(rems_from_px(SEARCH_PADDING))
                .rounded(rems_from_px(3.0))
                .border_1()
                .border_color(colors.accent)
                .bg(colors.panel_bg)
                .text_color(colors.text)
                .child(prefix.to_owned())
        });
        let footer = div()
            .h(rems_from_px(FOOTER_HEIGHT))
            .flex_none()
            .px(rems_from_px(ROW_PADDING))
            .flex()
            .items_center()
            .gap(rems_from_px(FOOTER_GAP))
            .bg(colors.header_bg)
            .text_color(colors.text_secondary)
            .text_size(rems_from_px(FOOTER_TEXT))
            .children(search)
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(totals),
            )
            .children(space);

        // The same quiet border on both sides: the active one shows by its
        // path header, its front tab and its cursor bar.
        // Files from another app over the panel, not over a folder row,
        // go into its folder.
        let border = if self.drag_and_drop && self.drop_over.is_some() && self.drop_row.is_none() {
            colors.accent
        } else {
            colors.border
        };
        let panel_bg = colors.panel_bg;
        let entry_count = panel.entries().len();

        let list = uniform_list(
            ("entries", self.side as usize),
            entry_count,
            cx.processor(|this, range, window, cx| this.render_rows(range, window, cx)),
        )
        .track_scroll(&self.scroll)
        .debug_selector({
            let side = self.side;
            move || format!("list-{}", if side == Side::Left { "left" } else { "right" })
        })
        .flex_1()
        .when(loading.is_some(), |list| list.opacity(0.5));

        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(rems_from_px(6.0))
            // Square where the first tab sits on top of it.
            .rounded_tl(rems_from_px(0.0))
            .border_1()
            .border_color(border)
            .bg(panel_bg)
            .child(header)
            .child(self.render_column_headers(window, cx))
            .child(list)
            .child(footer);

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let over = event.bounds.contains(&event.event.position);
                    if over != this.drop_over.is_some() {
                        this.drop_over = over.then(|| event.drag(cx).paths().to_vec());
                        cx.notify();
                    }
                }),
            )
            .child(tabs)
            .child(body)
            .child(self.drop_catcher(cx))
    }
}

impl PanelView {
    /// Where dropped files would go now: over the panel, and over which
    /// folder row.
    #[cfg(test)]
    pub(crate) fn drop_target(&self) -> (bool, Option<usize>) {
        (
            self.drop_over.is_some(),
            self.drop_row.as_ref().map(|(ix, _)| *ix),
        )
    }

    /// Takes a drop of another app's files anywhere on the panel, unless
    /// something (a dialog) is over it. Not gpui's `on_drop`: it drops
    /// nothing while the last input was a key, since a drag from Finder
    /// sends no mouse move that would end that (gpui 0.3.0,
    /// `Window::dispatch_event`), and after typing here and switching to
    /// Finder with Cmd-Tab every drop would be lost.
    fn drop_catcher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || !hitbox.is_hovered_at(event.position, window)
                    {
                        return;
                    }
                    if view
                        .update(cx, |this, cx| this.dropped(cx))
                        .unwrap_or(false)
                    {
                        cx.stop_active_drag(window);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Files another app dropped here, into the folder row they were over
    /// or else the panel's own: `FileManager` copies them (or says it
    /// can't). Returns whether there were any.
    fn dropped(&mut self, cx: &mut Context<Self>) -> bool {
        let into = self.drop_row.take().map(|(_, name)| name);
        let Some(paths) = self.drop_over.take() else {
            return false;
        };
        cx.emit(PanelEvent::Dropped { into, paths });
        cx.notify();
        true
    }
}

#[derive(Clone, Copy)]
struct RowState {
    /// `None` if not under the cursor, `Some(bright)` otherwise: bright on
    /// the active panel while the file manager has focus.
    cursor: Option<bool>,
    selected: bool,
}

/// Width of the icon slot before a name: about 1.3 em of the list text.
const ICON_WIDTH: f32 = 18.0;

/// An entry's icon in the bundled Nerd Font, in the row's text color.
fn icon_slot(icon: char, side: Side, ix: usize) -> Div {
    div()
        .debug_selector(move || format!("icon-{}-{ix}", side_name(side)))
        .w(rems_from_px(ICON_WIDTH))
        .flex_none()
        .font_family(icons::FONT_FAMILY)
        .child(icon.to_string())
}

/// One list row. With `icon`, the Name cell starts with it and folders lose
/// their brackets.
fn entry_row(
    entry: &Entry,
    row: RowState,
    colors: &Colors,
    columns: &[&Column],
    widths: &Widths,
    icon: Option<Div>,
) -> Div {
    let icons = icon.is_some();
    let mut icon = icon;
    // Selected rows are orange throughout; under the active cursor the bar
    // itself turns orange so selection stays visible.
    let (name, detail) = if row.selected {
        (colors.selected, colors.selected)
    } else {
        (name_color(entry, colors), colors.text_secondary)
    };
    let (fg, detail, bg) = match row.cursor {
        Some(true) => {
            let (bar, text) = if row.selected {
                (colors.selected, colors.text_on_selected)
            } else {
                (colors.accent, colors.text_on_accent)
            };
            (text, text, Some(bar))
        }
        Some(false) => (name, detail, Some(colors.cursor_inactive_bg)),
        None => (name, detail, None),
    };
    div()
        .w_full()
        .h(rems_from_px(ROW_HEIGHT))
        .px(rems_from_px(ROW_PADDING))
        .flex()
        .items_center()
        .gap(rems_from_px(CELL_SPACING))
        .when_some(bg, |d, bg| d.bg(bg))
        .children(columns.iter().map(|column| {
            let is_name = column.key == SortKey::Name;
            let text = column.text(entry, icons);
            let cell = column
                .cell(widths)
                .when(!is_name, |d| d.text_size(rems_from_px(CELL_TEXT)))
                .text_color(if is_name { fg } else { detail });
            // Name is the only column that takes the icon, so `take` runs once.
            match (is_name, if is_name { icon.take() } else { None }) {
                (true, Some(icon)) => cell
                    .flex()
                    .items_center()
                    .gap(rems_from_px(4.0))
                    .child(icon)
                    .child(div().min_w_0().truncate().child(text)),
                _ => cell.child(text),
            }
        }))
}

/// "2 dirs, 5 files, 1.2 MiB", or with a selection
/// "3 of 7 selected, 512 B of 1.2 MiB".
fn footer_text(summary: &Summary) -> String {
    if summary.selected() == 0 {
        format!(
            "{} dirs, {} files, {}",
            summary.dirs,
            summary.files,
            format_size(summary.bytes)
        )
    } else {
        format!(
            "{} of {} selected, {} of {}",
            summary.selected(),
            summary.total(),
            format_size(summary.selected_bytes),
            format_size(summary.bytes)
        )
    }
}

/// Header text while a folder takes a while to read.
pub(crate) fn loading_text(path: &Path, entries: usize) -> String {
    format!("Loading {}... {entries} entries", path.display())
}

/// For test selectors.
fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
    }
}

/// By kind only: a hidden entry looks like any other (owner, 2026-10-14).
fn name_color(entry: &Entry, colors: &Colors) -> Rgba {
    match entry.kind {
        EntryKind::Parent | EntryKind::Dir if entry.is_symlink => colors.symlink,
        EntryKind::Parent | EntryKind::Dir => colors.directory,
        EntryKind::File => colors.text,
    }
}

/// The path header: for search results, a prefix ("Results: *.rs in ")
/// that is never cut, for a remote folder its host ("box:"), then the path,
/// which a narrow panel shortens from the left.
pub(crate) fn header_parts(panel: &yagni_commander_core::Panel) -> (Option<String>, String) {
    // A remote folder keeps its host in sight however long the path.
    if let Some(location) = yagni_commander_core::remote::parse(panel.path()) {
        let path = String::from_utf8_lossy(location.path).into_owned();
        return (Some(format!("{}:", location.host)), path);
    }
    let prefix = panel.results().map(|r| r.header_prefix());
    (prefix, panel.path().display().to_string())
}

/// A tab's label: the folder's name, `sftp:` before it on a remote folder
/// (the host at its root), the archive's extension (`zip:`) inside an
/// archive (the archive's name without it at its root).
pub(crate) fn tab_label(panel: &yagni_commander_core::Panel) -> String {
    use yagni_commander_core::remote;
    if panel.in_results() {
        return "Results".into();
    }
    if let Some(index) = panel.archive()
        && let Some((prefix, stem)) = index
            .file()
            .file_name()
            .and_then(yagni_commander_core::file_ops::tab_prefix)
    {
        let name = if panel.path() == index.file() {
            stem
        } else {
            label(panel.path())
        };
        return format!("{prefix}:{name}");
    }
    match remote::parse(panel.path()) {
        Some(location) => {
            let name = remote::file_name(panel.path()).map_or_else(
                || location.host.to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            format!("sftp:{name}")
        }
        None => label(panel.path()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_entries_take_their_kinds_color() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".env"), "").unwrap();
        std::os::unix::fs::symlink(".git", dir.path().join(".link")).unwrap();
        let request = yagni_commander_core::LoadRequest {
            id: 0,
            path: dir.path().into(),
            fallback: None,
            progress: Default::default(),
            cancel: Default::default(),
            archive: None,
            results: None,
            up_if_missing: false,
            quiet: false,
        };
        let listing = yagni_commander_core::read_listing(&request).unwrap();
        let colors = Theme::default().colors;
        let color = |name: &str| {
            let entry = listing.entries.iter().find(|e| e.label == name).unwrap();
            assert!(entry.is_hidden());
            name_color(entry, &colors)
        };
        assert_eq!(color(".git"), colors.directory);
        assert_eq!(color(".env"), colors.text);
        assert_eq!(color(".link"), colors.symlink);
    }

    #[test]
    fn footer_shows_totals_without_selection() {
        let summary = Summary {
            dirs: 2,
            files: 5,
            bytes: 1536,
            ..Summary::default()
        };
        assert_eq!(footer_text(&summary), "2 dirs, 5 files, 1.5 KiB");
    }

    #[test]
    fn footer_shows_selection_counts_and_sizes() {
        let summary = Summary {
            dirs: 2,
            files: 5,
            bytes: 1536,
            selected_dirs: 1,
            selected_files: 2,
            selected_bytes: 512,
        };
        assert_eq!(footer_text(&summary), "3 of 7 selected, 512 B of 1.5 KiB");
    }
}
