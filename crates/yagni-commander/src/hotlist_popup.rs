//! The directory hotlist popup (Ctrl-D): the entries, then "Add current
//! folder" and "Configure...". The user commands (Ctrl-S) use it too, with
//! the command as an entry's path and no Add. Our own view rather than gpui-component's
//! `PopupMenu`, which has no letter keys. A first letter that an entry
//! marks picks it; other letters search the names (see
//! [`HotlistPopup::typed`]). Up/Down wrap; Enter picks; Escape closes. `FileManager` acts on the events and
//! keeps other keys away while it is open (see [`passes`]).

use gpui_kit::{
    Context, EventEmitter, FocusHandle, Focusable, HighlightStyle, InteractiveElement, IntoElement,
    KeyDownEvent, Keystroke, MouseButton, ParentElement, Render, ScrollHandle, Styled, StyledText,
    UnderlineStyle, Window, div, prelude::FluentBuilder, px,
};
use yagni_commander_core::hotlist::{self, HotlistEntry};

use crate::actions::{HOTLIST_CONTEXT, hotlist as act};
use crate::scroll_area::{follow_overflow, popup_max_height, scroll_area};
use crate::theme::{Theme, popup_frame, popup_title};
use crate::zoom::rems_from_px;

pub enum HotlistEvent {
    /// This entry's folder, as stored (the popup's own copy of the list).
    Pick(String),
    Add,
    Configure,
    Dismiss,
}

pub struct HotlistPopup {
    title: &'static str,
    entries: Vec<HotlistEntry>,
    /// Whether the "Add current folder" row is there.
    add: bool,
    /// Row under the highlight: entries, then Add, then Configure.
    highlight: usize,
    focus: FocusHandle,
    /// The entries' list, which scrolls when the window is too short for
    /// it; Add and Configure stay below it.
    scroll: ScrollHandle,
    /// The quick search so far: the highlight is on the first name starting
    /// with it. Up/Down end it, so the next letter can be a mark again.
    typed: String,
}

impl EventEmitter<HotlistEvent> for HotlistPopup {}

impl Focusable for HotlistPopup {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Keys the open popup acts on: Up/Down/Enter/Escape, and characters typed
/// without Ctrl, Alt or Cmd (letters). Everything else is ignored.
pub fn passes(keystroke: &Keystroke) -> bool {
    let m = keystroke.modifiers;
    if m.control || m.alt || m.platform || m.function {
        return false;
    }
    matches!(keystroke.key.as_str(), "up" | "down" | "enter" | "escape")
        || keystroke.key.chars().count() == 1
}

impl HotlistPopup {
    pub fn new(
        title: &'static str,
        entries: Vec<HotlistEntry>,
        add: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            title,
            entries,
            add,
            highlight: 0,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            typed: String::new(),
        }
    }

    #[cfg(test)]
    pub fn highlight(&self) -> usize {
        self.highlight
    }

    fn rows(&self) -> usize {
        self.entries.len() + usize::from(self.add) + 1
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.typed.clear();
        let rows = self.rows() as isize;
        self.highlight = (self.highlight as isize + by).rem_euclid(rows) as usize;
        if self.highlight < self.entries.len() {
            self.scroll.scroll_to_item(self.highlight);
        }
        cx.notify();
    }

    /// The mouse moved over a row: the highlight goes there, never scrolling.
    /// Called for moves only, so a popup that opens or scrolls under a still
    /// mouse leaves the highlight to the keys.
    fn hover(&mut self, row: usize, cx: &mut Context<Self>) {
        if self.highlight != row {
            self.highlight = row;
            cx.notify();
        }
    }

    fn pick(&mut self, row: usize, cx: &mut Context<Self>) {
        let count = self.entries.len();
        cx.emit(match row {
            r if r < count => HotlistEvent::Pick(self.entries[r].path.clone()),
            r if r == count && self.add => HotlistEvent::Add,
            _ => HotlistEvent::Configure,
        });
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Never let a letter reach the panel's quick search.
        cx.stop_propagation();
        let keystroke = &event.keystroke;
        if !passes(keystroke) {
            return;
        }
        let text = keystroke.key_char.as_deref().unwrap_or(&keystroke.key);
        let mut chars = text.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return;
        };
        // A marked letter picks only as the first key (owner, 2026-12-17).
        if self.typed.is_empty()
            && let Some(ix) = hotlist::find_letter(&self.entries, ch)
        {
            cx.emit(HotlistEvent::Pick(self.entries[ix].path.clone()));
            return;
        }
        // Like the panel's quick search: a letter no name continues with is
        // ignored.
        let typed = format!("{}{ch}", self.typed);
        if let Some(ix) = hotlist::find_prefix(&self.entries, &typed) {
            self.typed = typed;
            self.highlight = ix;
            self.scroll.scroll_to_item(ix);
            cx.notify();
        }
    }
}

impl Render for HotlistPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let colors = theme.colors.clone();
        let count = self.entries.len();
        let configure = self.rows() - 1;
        follow_overflow(&self.scroll, window, cx);
        let row = |ix: usize, highlighted: bool| {
            div()
                .id(("hotlist-row", ix))
                .debug_selector(move || format!("hotlist-row-{ix}"))
                // Sized like gpui-component's menu items, so the popup
                // reads like the menus; never squeezed by a short window.
                .h(rems_from_px(26.0))
                .flex_none()
                .flex()
                .items_center()
                .px(rems_from_px(10.0))
                .when(highlighted, |d| {
                    d.bg(colors.accent).text_color(colors.text_on_accent)
                })
                .on_mouse_move(cx.listener(move |this, _, _, cx| this.hover(ix, cx)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pick(ix, cx);
                    }),
                )
        };
        let entries = self.entries.iter().enumerate().map(|(ix, entry)| {
            let label = hotlist::display_label(entry);
            let underline = HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: px(1.0),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let text = StyledText::new(label.text)
                .with_highlights(label.underline.map(|range| (range, underline)));
            let highlighted = ix == self.highlight;
            // Names only; Configure shows the paths.
            row(ix, highlighted).child(div().flex_1().child(text))
        });
        div()
            .key_context(HOTLIST_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &act::Up, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &act::Down, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &act::Pick, _, cx| this.pick(this.highlight, cx)))
            .on_action(cx.listener(|_, _: &act::Close, _, cx| cx.emit(HotlistEvent::Dismiss)))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(HotlistEvent::Dismiss)))
            .debug_selector(|| "hotlist-popup".into())
            .occlude()
            .min_w(rems_from_px(260.0))
            .max_h(popup_max_height(window, cx))
            .pb(rems_from_px(4.0))
            .flex()
            .flex_col()
            .map(|d| popup_frame(d, &theme))
            .text_sm()
            .text_color(colors.text)
            .child(popup_title(self.title, "hotlist-title", &theme))
            .child(scroll_area("hotlist-list", &self.scroll, entries, cx))
            .when(count > 0, |d| {
                d.child(
                    div()
                        .flex_none()
                        .my(rems_from_px(4.0))
                        .h(px(1.0))
                        .bg(colors.raised_border),
                )
            })
            .when(self.add, |d| {
                d.child(row(count, self.highlight == count).child("Add current folder"))
            })
            .child(row(configure, self.highlight == configure).child("Configure..."))
    }
}
