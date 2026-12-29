//! Our own title bar on macOS, in the theme's colors: AppKit's is made
//! transparent and hides its title, the content reaches the window's top
//! edge, and `strip` is drawn there. AppKit still draws the traffic lights.
//! Dragging and double clicks are ours (`follow_mouse`), also while a dialog
//! is open: with a transparent title bar AppKit drops the double click.
//! Elsewhere there is no strip: the desktop draws the title bar, or has none.

use gpui_kit::{
    App, Bounds, DispatchPhase, Div, Entity, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, SharedString, Styled, TitlebarOptions, Window,
    WindowOptions, canvas, div, point, prelude::*, px,
};

use crate::theme::Theme;

/// In px, like the title: the traffic lights don't zoom. A click above
/// gpui-component's own 34 px (`TITLE_BAR_HEIGHT`) closes no dialog.
const HEIGHT: f32 = 34.0;
const TITLE_SIZE: f32 = 13.0;
/// The first traffic light's corner, where VS Code has it (owner,
/// 2026-12-29). The buttons are 14 px high, so they are centered in `HEIGHT`.
const LIGHTS: (f32, f32) = (11.0, 10.0);
/// Kept free for the traffic lights, at both ends so the title is centered.
const LIGHTS_ROOM: f32 = 80.0;

/// Replaces the platform's default in app tests.
#[cfg(test)]
pub(crate) struct Drawn(pub bool);

#[cfg(test)]
impl gpui_kit::Global for Drawn {}

fn drawn(_cx: &App) -> bool {
    #[cfg(test)]
    if let Some(drawn) = _cx.try_global::<Drawn>() {
        return drawn.0;
    }
    cfg!(target_os = "macos")
}

/// What every window's options start from.
pub(crate) fn window_options() -> WindowOptions {
    if !cfg!(target_os = "macos") {
        return WindowOptions::default();
    }
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: None,
            appears_transparent: true,
            traffic_light_position: Some(point(px(LIGHTS.0), px(LIGHTS.1))),
        }),
        // Else AppKit drags too, and on some versions also takes the double
        // click, which would then zoom twice.
        app_owns_titlebar_drag: true,
        ..Default::default()
    }
}

/// The strip's height in px: 0 without one, and in fullscreen, where macOS
/// hides the title bar.
pub(crate) fn height(window: &Window, cx: &App) -> f32 {
    if drawn(cx) && !window.is_fullscreen() {
        HEIGHT
    } else {
        0.0
    }
}

/// What the mouse asks of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Act {
    Move,
    DoubleClick,
}

/// The acts asked for: a test window can't do them.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Acts(pub Vec<Act>);

#[cfg(test)]
impl gpui_kit::Global for Acts {}

#[cfg(test)]
fn perform(act: Act, _window: &mut Window, cx: &mut App) {
    cx.default_global::<Acts>().0.push(act);
}

#[cfg(not(test))]
fn perform(act: Act, window: &mut Window, _cx: &mut App) {
    match act {
        Act::Move => window.start_window_move(),
        // What System Settings has for it: zoom, fill, minimize or nothing.
        Act::DoubleClick => window.titlebar_double_click(),
    }
}

/// Whether the button went down on the strip, so the next move drags the
/// window.
struct Pressed(bool);

/// Window-wide listeners, seen before any element's, since an open dialog
/// covers the strip.
fn follow_mouse(bounds: Bounds<Pixels>, pressed: Entity<Pressed>, window: &mut Window) {
    let down = pressed.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        let on_strip = bounds.contains(&event.position);
        let double = on_strip && event.click_count == 2;
        // Not after a double click: a trembling hand would drag the window
        // while it zooms.
        down.update(cx, |pressed, _| pressed.0 = on_strip && !double);
        if double {
            perform(Act::DoubleClick, window, cx);
        }
    });
    let moved = pressed.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || !moved.read(cx).0 {
            return;
        }
        // Once: AppKit runs the drag from here, to the button's release.
        moved.update(cx, |pressed, _| pressed.0 = false);
        if event.pressed_button == Some(MouseButton::Left) {
            perform(Act::Move, window, cx);
        }
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            pressed.update(cx, |pressed, _| pressed.0 = false);
        }
    });
}

/// The strip with `title`, cut at its start when too long: a path's end
/// says more. Quieter in an inactive window, as AppKit's.
pub(crate) fn strip(
    title: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Div> {
    let height = height(window, cx);
    if height == 0.0 {
        return None;
    }
    let pressed = window.use_keyed_state("title-bar", cx, |_, _| Pressed(false));
    let colors = &Theme::get(cx).colors;
    Some(
        div()
            .debug_selector(|| "title-bar".into())
            .relative()
            .w_full()
            .h(px(height))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .px(px(LIGHTS_ROOM))
            .bg(colors.window_bg)
            .text_size(px(TITLE_SIZE))
            .text_color(if window.is_window_active() {
                colors.text
            } else {
                colors.text_secondary
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| follow_mouse(bounds, pressed, window),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .debug_selector(|| "title-bar-text".into())
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .child(title.into()),
            ),
    )
}
