//! Content that scrolls vertically, with a thin scrollbar at its right
//! edge while it doesn't fit: popups whose rows come from the user's data
//! (hotlist, user commands, mounts, history, Open with, languages), the
//! hotlist dialog's list, the parameter help boxes, and (the scrollbar
//! alone) the find dialog's results.

use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_kit::{
    App, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::zoom::{Zoom, scaled};

/// The thumb's width and its inset at each side, in px at the 16 px base.
/// Only wide enough to be seen: it shows that there is more, and nobody
/// drags it (keys, trackpad and wheel scroll), so it doesn't grow on hover.
const THUMB: f32 = 4.0;
const INSET: f32 = 2.0;

/// The scrollbar's width at the UI zoom: the room content leaves for it.
pub(crate) fn scrollbar_width(cx: &App) -> Pixels {
    px(scaled(THUMB + 2.0 * INSET, Zoom::get(cx).ui))
}

/// A thin vertical scrollbar over `scroll`, drawn while the content doesn't
/// fit and hidden while it does (`Always`: the fading modes freeze under
/// reduce motion). It sits over the content's right edge.
pub(crate) fn thin_scrollbar<H: ScrollbarHandle + Clone>(
    scroll: &H,
    id: impl Into<ElementId>,
    cx: &App,
) -> Scrollbar {
    let level = Zoom::get(cx).ui;
    let (thumb, inset) = (px(scaled(THUMB, level)), px(scaled(INSET, level)));
    let track = scrollbar_width(cx);
    Scrollbar::vertical(scroll)
        .id(id)
        .mode(ScrollbarMode::Always)
        .styles(|s| {
            s.track(|t| t.width(track))
                .track_hover(|t| t.width(track))
                .track_active(|t| t.width(track))
                .thumb(|t| t.width(thumb).inset(inset))
                .thumb_hover(|t| t.width(thumb).inset(inset))
                .thumb_active(|t| t.width(thumb).inset(inset))
        })
}

/// The margin `anchored` keeps between an overlay popup and the window's
/// edges (`snap_to_window_with_margin`).
pub(crate) const POPUP_MARGIN: f32 = 8.0;

/// The tallest an overlay popup may be: the window, less the margin at
/// each edge. `anchored` moves a taller one up as far as it must, and its
/// list scrolls instead of leaving the window.
pub(crate) fn popup_max_height(window: &Window) -> Pixels {
    (window.viewport_size().height - px(2.0 * POPUP_MARGIN)).max(px(0.0))
}

/// Whether the content tracked by `scroll` was taller than its area when
/// last drawn.
fn overflows(scroll: &ScrollHandle) -> bool {
    scroll.max_offset().y > px(0.0)
}

/// For a view that draws a [`scroll_area`]: the area makes room for the
/// scrollbar by what the last frame showed, so after each frame the view
/// is drawn again if the content has started or stopped overflowing (a
/// list grown past a shrinking window, or the first frame of a long one).
pub(crate) fn follow_overflow<T: 'static>(
    scroll: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    let drawn = overflows(scroll);
    let scroll = scroll.clone();
    cx.on_next_frame(window, move |_, _, cx| {
        if overflows(&scroll) != drawn {
            cx.notify();
        }
    });
}

/// `children` in a column that scrolls, named `name` (its element id and
/// debug selector). The caller limits its height, with `max_h` or as a
/// flex item in a column that has one: it shrinks to the room it gets.
/// `scroll.scroll_to_item(ix)` brings child `ix` into view. The
/// [`thin_scrollbar`] shows while the content doesn't fit, and the content
/// then leaves room for it at the right, so it covers no text (rows'
/// right-aligned paths, say); the view calls [`follow_overflow`].
pub(crate) fn scroll_area(
    name: &'static str,
    scroll: &ScrollHandle,
    children: impl IntoIterator<Item = impl IntoElement>,
    cx: &App,
) -> Div {
    area(name, scroll, overflows(scroll), children, cx)
}

/// A [`scroll_area`] that always leaves room for the scrollbar, for text
/// in a box drawn by a closure, which can't be drawn again when the
/// overflow changes.
pub(crate) fn scroll_text(
    name: &'static str,
    scroll: &ScrollHandle,
    content: Div,
    cx: &App,
) -> Div {
    area(name, scroll, true, [content], cx)
}

fn area(
    name: &'static str,
    scroll: &ScrollHandle,
    gutter: bool,
    children: impl IntoIterator<Item = impl IntoElement>,
    cx: &App,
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
                .when(gutter, |d| d.pr(scrollbar_width(cx)))
                .children(children),
        )
        .child(thin_scrollbar(
            scroll,
            gpui_kit::SharedString::from(format!("{name}-scrollbar")),
            cx,
        ))
}
