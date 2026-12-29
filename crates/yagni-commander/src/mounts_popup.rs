//! The mounts dropdown (Alt-F1/Alt-F2, or the button at the right end of a
//! path header): Root, Home and the mounted filesystems (core
//! [`mounts::places`]). Like the hotlist popup, our own view: Up/Down wrap,
//! Enter or a click picks, Escape closes, and a letter moves to the next
//! entry starting with it, or goes there when it is the only one.
//!
//! Alt-Down's folder history is the same popup over other places
//! ([`MountsPopup::titled`]).

use std::path::PathBuf;

use gpui_kit::{
    Context, EventEmitter, FocusHandle, Focusable, HighlightStyle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Render, ScrollHandle, Styled, StyledText,
    UnderlineStyle, Window, div, prelude::FluentBuilder, px,
};
use yagni_commander_core::mounts::{self, Place};

use crate::actions::{MOUNTS_CONTEXT, mounts as act};
use crate::hotlist_popup::passes;
use crate::scroll_area::{follow_overflow, popup_max_height, scroll_area};
use crate::theme::{Theme, popup_frame, popup_title};
use crate::zoom::rems_from_px;

pub enum MountsEvent {
    /// The row picked and its folder.
    Pick(usize, PathBuf),
    Dismiss,
}

pub struct MountsPopup {
    places: Vec<Place>,
    highlight: usize,
    focus: FocusHandle,
    title: &'static str,
    /// Starts the debug selectors: `<id>-popup`, `<id>-row-<ix>`.
    id: &'static str,
    /// The title's debug selector.
    title_id: &'static str,
    /// The rows, which scroll when the window is too short for them.
    scroll: ScrollHandle,
    /// Whether the first frame was drawn: gpui drops a scroll asked for
    /// before it, so the highlight is brought into view on the next one.
    drawn: bool,
}

impl EventEmitter<MountsEvent> for MountsPopup {}

impl Focusable for MountsPopup {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MountsPopup {
    /// The highlight starts on `highlight`, the entry holding the panel's
    /// folder.
    pub fn new(places: Vec<Place>, highlight: usize, cx: &mut Context<Self>) -> Self {
        Self::titled(("Mounts", "mounts", "mounts-title"), places, highlight, cx)
    }

    /// The same popup with a title, the prefix of its debug selectors and
    /// the title's.
    pub fn titled(
        (title, id, title_id): (&'static str, &'static str, &'static str),
        places: Vec<Place>,
        highlight: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            places,
            highlight,
            focus: cx.focus_handle(),
            title,
            id,
            title_id,
            scroll: ScrollHandle::new(),
            drawn: false,
        }
    }

    #[cfg(test)]
    pub fn highlight(&self) -> usize {
        self.highlight
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let rows = self.places.len() as isize;
        self.highlight = (self.highlight as isize + by).rem_euclid(rows) as usize;
        self.scroll.scroll_to_item(self.highlight);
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
        if let Some(place) = self.places.get(row) {
            cx.emit(MountsEvent::Pick(row, place.path.clone()));
        }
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
        if let (Some(ch), None) = (chars.next(), chars.next())
            && let Some((ix, unique)) = mounts::next_with_letter(&self.places, self.highlight, ch)
        {
            self.highlight = ix;
            self.scroll.scroll_to_item(ix);
            if unique {
                self.pick(ix, cx);
            }
            cx.notify();
        }
    }
}

impl Render for MountsPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.drawn {
            self.drawn = true;
            cx.on_next_frame(window, |this, _, cx| {
                this.scroll.scroll_to_item(this.highlight);
                cx.notify();
            });
        }
        follow_overflow(&self.scroll, window, cx);
        let theme = Theme::get(cx).clone();
        let colors = theme.colors.clone();
        let underline = HighlightStyle {
            underline: Some(UnderlineStyle {
                thickness: px(1.0),
                ..Default::default()
            }),
            ..Default::default()
        };
        let id = self.id;
        let rows = self.places.iter().enumerate().map(|(ix, place)| {
            let highlighted = ix == self.highlight;
            let first = place.label.chars().next().map_or(0, char::len_utf8);
            let label =
                StyledText::new(place.label.clone()).with_highlights([(0..first, underline)]);
            div()
                .id((id, ix))
                .debug_selector(move || format!("{id}-row-{ix}"))
                // Sized like the hotlist popup's rows (gpui-component's menu items).
                .h(rems_from_px(26.0))
                .flex_none()
                .flex()
                .items_center()
                .gap(rems_from_px(16.0))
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
                .child(div().flex_none().child(label))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .justify_end()
                        .whitespace_nowrap()
                        .when(!highlighted, |d| d.text_color(colors.text_secondary))
                        .child(place.path.display().to_string()),
                )
        });
        div()
            .key_context(MOUNTS_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &act::Up, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &act::Down, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &act::Pick, _, cx| this.pick(this.highlight, cx)))
            .on_action(cx.listener(|_, _: &act::Close, _, cx| cx.emit(MountsEvent::Dismiss)))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(MountsEvent::Dismiss)))
            .debug_selector(move || format!("{id}-popup"))
            .occlude()
            .min_w(rems_from_px(260.0))
            .max_h(popup_max_height(window, cx))
            .pb(rems_from_px(4.0))
            .flex()
            .flex_col()
            .map(|d| popup_frame(d, &theme))
            .text_sm()
            .text_color(colors.text)
            .child(popup_title(self.title, self.title_id, &theme))
            .child(scroll_area("mounts-list", &self.scroll, rows, cx))
    }
}
