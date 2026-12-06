//! Content that scrolls vertically, with a scrollbar over its right edge
//! while it doesn't fit: popups whose rows come from the user's data
//! (hotlist, user commands, mounts, history, Open with, languages), the
//! hotlist dialog's list and the parameter help boxes.

use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::{
    Div, InteractiveElement, IntoElement, ParentElement, Pixels, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

/// The margin `anchored` keeps between an overlay popup and the window's
/// edges (`snap_to_window_with_margin`).
pub(crate) const POPUP_MARGIN: f32 = 8.0;

/// The tallest an overlay popup may be: the window, less the margin at
/// each edge. `anchored` moves a taller one up as far as it must, and its
/// list scrolls instead of leaving the window.
pub(crate) fn popup_max_height(window: &Window) -> Pixels {
    (window.viewport_size().height - px(2.0 * POPUP_MARGIN)).max(px(0.0))
}

/// `children` in a column that scrolls, named `name` (its element id and
/// debug selector). The caller limits its height, with `max_h` or as a
/// flex item in a column that has one: it shrinks to the room it gets.
/// `scroll.scroll_to_item(ix)` brings child `ix` into view. The scrollbar
/// is always drawn while the content doesn't fit and hidden while it does
/// (the fading modes freeze under reduce motion); it sits over the
/// content's right edge.
pub(crate) fn scroll_area(
    name: &'static str,
    scroll: &ScrollHandle,
    children: impl IntoIterator<Item = impl IntoElement>,
) -> Div {
    div()
        .debug_selector(move || name.into())
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .child(
            div()
                .id(name)
                .flex()
                .flex_col()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .children(children),
        )
        .child(
            Scrollbar::vertical(scroll)
                .id(SharedString::from(format!("{name}-scrollbar")))
                .mode(ScrollbarMode::Always),
        )
}
