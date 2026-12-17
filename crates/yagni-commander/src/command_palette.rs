//! The command palette (Ctrl-Shift-P, Commands > Command palette...): every
//! command of [`crate::menus::palette`] as "Menu: Label" with its key, under a
//! field that filters them through core `fuzzy`. Up/Down and Page Up/Page Down
//! move in the list while the field keeps the focus; Home/End stay the
//! field's. What a pick runs is up to the caller ([`Palette::chosen`]).

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    Action, AppContext, ClickEvent, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use yagni_commander_core::fuzzy;

use crate::file_manager::commands::dialog_field;
use crate::scroll_area::{dialog_list_room, follow_overflow, scroll_area};
use crate::theme::Theme;
use crate::zoom::rems_from_px;

/// Rows shown before the list scrolls.
const VISIBLE_ROWS: f32 = 15.0;
/// Rows Page Up/Page Down move: a screenful less one, so a row stays.
const PAGE: isize = VISIBLE_ROWS as isize - 1;
const ROW_HEIGHT: f32 = 24.0;
/// The dialog around the list, px at the 16 px base: title, field, padding
/// and a margin; no buttons.
const AROUND_LIST: f32 = 170.0;

/// One command of the palette.
pub struct Command {
    /// "Menu: Label", what the field filters.
    pub text: String,
    pub action: Box<dyn Action>,
    /// The key as the menus show it; `None` when unbound.
    pub keys: Option<SharedString>,
}

pub struct Palette {
    commands: Vec<Command>,
    /// The commands shown, by index, best match first.
    rows: Vec<usize>,
    cursor: usize,
    pub(crate) field: Entity<InputState>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl Palette {
    pub(crate) fn new(commands: Vec<Command>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Type a command"));
        let subscription = cx.subscribe_in(&field, window, |this, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                this.refilter(cx);
            }
        });
        let mut this = Self {
            commands,
            rows: Vec::new(),
            cursor: 0,
            field,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        this.refilter(cx);
        this
    }

    /// The rows for the field's text; the cursor goes back to the first.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        let typed = self.field.read(cx).value().to_string();
        self.rows = fuzzy::rank(&typed, self.commands.iter().map(|c| c.text.as_str()));
        self.cursor = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() as isize - 1;
        self.cursor = (self.cursor as isize + by).clamp(0, last) as usize;
        self.scroll.scroll_to_item(self.cursor);
        cx.notify();
    }

    /// The highlighted command's action; `None` when nothing matches.
    pub fn chosen(&self) -> Option<Box<dyn Action>> {
        let ix = *self.rows.get(self.cursor)?;
        Some(self.commands[ix].action.boxed_clone())
    }

    /// The rows' texts, in their order.
    #[cfg(test)]
    pub fn texts(&self) -> Vec<&str> {
        self.rows
            .iter()
            .map(|&ix| self.commands[ix].text.as_str())
            .collect()
    }

    /// The highlighted row.
    #[cfg(test)]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The rows' keys, in their order.
    #[cfg(test)]
    pub fn keys(&self) -> Vec<Option<&str>> {
        self.rows
            .iter()
            .map(|&ix| self.commands[ix].keys.as_deref())
            .collect()
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        follow_overflow(&self.scroll, window, cx);
        let colors = Theme::get(cx).colors.clone();
        let rows = self.rows.iter().enumerate().map(|(ix, &command)| {
            let at_cursor = ix == self.cursor;
            let command = &self.commands[command];
            let (text, secondary) = if at_cursor {
                (colors.text_on_accent, colors.text_on_accent)
            } else {
                (colors.text, colors.text_secondary)
            };
            div()
                .id(("palette-row", ix))
                .debug_selector(move || format!("palette-row-{ix}"))
                .flex()
                .items_center()
                .h(rems_from_px(ROW_HEIGHT))
                .flex_none()
                .gap(rems_from_px(8.0))
                .px(rems_from_px(8.0))
                .text_color(text)
                .when(at_cursor, |d| d.bg(colors.accent))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.cursor = ix;
                    cx.notify();
                    if event.click_count() >= 2 {
                        window.dispatch_action(
                            Box::new(gpui_kit::base::actions::Confirm { secondary: false }),
                            cx,
                        );
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(command.text.clone()),
                )
                .when_some(command.keys.clone(), |d, keys| {
                    d.child(
                        div()
                            .debug_selector(move || format!("palette-key-{ix}"))
                            .flex_none()
                            .text_color(secondary)
                            .child(keys),
                    )
                })
        });
        div()
            .flex()
            .flex_col()
            .gap(rems_from_px(8.0))
            .capture_action(
                cx.listener(|this, _: &gpui_kit::base::input::MoveUp, _, cx| {
                    this.step(-1, cx);
                    cx.stop_propagation();
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_kit::base::input::MoveDown, _, cx| {
                    this.step(1, cx);
                    cx.stop_propagation();
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_kit::base::input::MovePageUp, _, cx| {
                    this.step(-PAGE, cx);
                    cx.stop_propagation();
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_kit::base::input::MovePageDown, _, cx| {
                    this.step(PAGE, cx);
                    cx.stop_propagation();
                }),
            )
            .child(dialog_field(&self.field))
            .child(
                div()
                    .debug_selector(|| "palette-list".into())
                    .flex()
                    .flex_col()
                    .h(rems_from_px(ROW_HEIGHT * VISIBLE_ROWS))
                    .max_h(dialog_list_room(AROUND_LIST, window, cx))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.panel_bg)
                    .when(self.rows.is_empty(), |d| {
                        d.child(
                            div()
                                .debug_selector(|| "palette-empty".into())
                                .p(rems_from_px(8.0))
                                .text_color(colors.text_dim)
                                .child("No matching command."),
                        )
                    })
                    .child(scroll_area("palette-rows", &self.scroll, rows, cx)),
            )
    }
}
