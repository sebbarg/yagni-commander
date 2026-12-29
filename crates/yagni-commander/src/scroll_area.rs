//! Content that scrolls vertically, with a thin scrollbar at its right
//! edge while it doesn't fit: popups whose rows come from the user's data
//! (hotlist, user commands, mounts, history, Open with, languages), the
//! hotlist dialog's list, the parameter help boxes, and (the scrollbar
//! alone) the find dialog's results.

use gpui_kit::base::Theme as BaseTheme;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_kit::{
    App, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::zoom::{Zoom, scaled};

/// The thumb's width and its inset at each side, in px at the 16 px base.
/// Only wide enough to be seen: it shows that there is more, and is hardly
/// ever dragged (keys, trackpad and wheel scroll), so it doesn't grow on
/// hover.
const THUMB: f32 = 4.0;
const INSET: f32 = 2.0;

/// The thumb's shortest length (gpui-base's), in px at the 16 px base.
const MIN_THUMB: f32 = 48.0;

/// The scrollbar's width at the UI zoom: the room content leaves for it.
pub(crate) fn scrollbar_width(cx: &App) -> Pixels {
    px(scaled(THUMB + 2.0 * INSET, Zoom::get(cx).ui))
}

pub(crate) fn min_thumb(cx: &App) -> Pixels {
    px(scaled(MIN_THUMB, Zoom::get(cx).ui))
}

/// The scrollbar's corners, half the thumb.
fn radius(cx: &App) -> Pixels {
    px(scaled(THUMB / 2.0, Zoom::get(cx).ui))
}

/// Makes every scrollbar the thin one (owner, 2026-12-14): ours and those
/// gpui-component draws itself (menus, Markdown mode, tall dialogs), through
/// gpui-base's theme. gpui-component rebuilds that theme with its own
/// scrollbars on every theme switch and, on its own, shortly after startup,
/// so ours are put back whenever it changes. Call once, after
/// `gpui_kit::init`.
pub(crate) fn init(cx: &mut App) {
    fn put_back(cx: &mut App) {
        // Ours have this mode and gpui-component's never do (on Linux and
        // macOS); without the check our own change would call the observer
        // again, forever.
        if BaseTheme::global(cx).scrollbar.mode() != ScrollbarMode::Always {
            install_scrollbars(cx);
        }
    }
    cx.observe_global::<BaseTheme>(put_back).detach();
    // gpui activates the observer only after the effects queued so far, and
    // the rebuild after startup is one of those. This runs right after.
    cx.defer(put_back);
}

/// The thin scrollbars at the UI zoom, which calls this when it changes.
/// Drawn while the content doesn't fit and hidden while it does (`Always`:
/// the fading modes freeze under reduce motion).
pub(crate) fn install_scrollbars(cx: &mut App) {
    let level = Zoom::get(cx).ui;
    let (thumb, inset) = (px(scaled(THUMB, level)), px(scaled(INSET, level)));
    let (track, radius) = (scrollbar_width(cx), radius(cx));
    let min_thumb = min_thumb(cx);
    let theme = BaseTheme::global_mut(cx);
    let styles = theme
        .scrollbar
        .styles()
        .clone()
        .track(|t| t.width(track))
        .track_hover(|t| t.width(track))
        .track_active(|t| t.width(track))
        .thumb(|t| {
            t.width(thumb)
                .inset(inset)
                .radius(radius)
                .min_length(min_thumb)
        })
        .thumb_hover(|t| t.width(thumb).inset(inset).radius(radius))
        .thumb_active(|t| t.width(thumb).inset(inset).radius(radius));
    theme.scrollbar = theme
        .scrollbar
        .clone()
        .with_mode(ScrollbarMode::Always)
        .with_styles(styles);
}

/// A vertical scrollbar over `scroll`, at the content's right edge. Its look
/// is [`install_scrollbars`]'s.
pub(crate) fn thin_scrollbar<H: ScrollbarHandle + Clone>(
    scroll: &H,
    id: impl Into<ElementId>,
) -> Scrollbar {
    Scrollbar::vertical(scroll).id(id)
}

/// The thumb of a scrollbar we draw ourselves, over a track
/// [`scrollbar_width`] wide: the viewer's, which goes by byte position. The
/// caller places it (`top`, `h`).
pub(crate) fn thin_thumb(cx: &App) -> Div {
    let inset = px(scaled(INSET, Zoom::get(cx).ui));
    div()
        .absolute()
        .left(inset)
        .right(inset)
        .rounded(radius(cx))
        .bg(cx.theme().tokens.scrollbar_thumb)
}

/// The margin `anchored` keeps between an overlay popup and the window's
/// edges (`snap_to_window_with_margin`).
pub(crate) const POPUP_MARGIN: f32 = 8.0;

/// The tallest an overlay popup may be: the window below our title bar, less
/// the margin at each edge. `anchored` moves a taller one up as far as it must, and its
/// list scrolls instead of leaving the window.
pub(crate) fn popup_max_height(window: &Window, cx: &App) -> Pixels {
    let others = crate::title_bar::height(window, cx) + 2.0 * POPUP_MARGIN;
    (window.viewport_size().height - px(others)).max(px(0.0))
}

/// The height a list in a dialog may take: the window's, less `others` (px
/// at the 16 px base: the dialog's title, fields and buttons, and a margin
/// around it). Past it the list scrolls, not the dialog around it; at least
/// a few rows.
pub(crate) fn dialog_list_room(others: f32, window: &Window, cx: &App) -> Pixels {
    let level = Zoom::get(cx).ui;
    let room = window.viewport_size().height - px(scaled(others, level));
    room.max(px(scaled(120.0, level)))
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
    let gutter = overflows(scroll).then(|| scrollbar_width(cx));
    area(name, scroll, gutter.unwrap_or_default(), children)
}

/// gpui-component's padding around a dialog's body (px, not zoomed).
const DIALOG_PADDING: f32 = 16.0;

/// A [`scroll_area`] for text that fills a dialog's body. It reaches over
/// the body's right padding, so that the scrollbar sits at the dialog's
/// edge and the text stays where it is without one: nothing depends on the
/// overflow, which a box drawn by a closure couldn't follow.
pub(crate) fn scroll_text(name: &'static str, scroll: &ScrollHandle, content: Div) -> Div {
    let padding = px(DIALOG_PADDING);
    area(name, scroll, padding, [content]).mr(-padding)
}

fn area(
    name: &'static str,
    scroll: &ScrollHandle,
    gutter: Pixels,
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
                .pr(gutter)
                .children(children),
        )
        .child(thin_scrollbar(
            scroll,
            gpui_kit::SharedString::from(format!("{name}-scrollbar")),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, switch_theme};
    use gpui_kit::TestAppContext;

    /// gpui-component rebuilds the theme its scrollbars follow on a switch,
    /// and after startup (its theme registry's observer, the font lookup).
    #[gpui_kit::test]
    fn every_scrollbar_stays_ours(cx: &mut TestAppContext) {
        let mode = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            cx.update(|cx| BaseTheme::global(cx).scrollbar.mode())
        };
        cx.update(|cx| {
            // As at startup: gpui-component queues a rebuild (its font
            // lookup) before the theme's first change is reported, so both
            // are over before `init`'s observer is active.
            cx.defer(gpui_kit::component::Theme::sync_base);
            gpui_kit::init(cx);
            Theme::default().install(cx);
            init(cx);
        });
        assert_eq!(mode(cx), ScrollbarMode::Always);
        cx.update(|cx| switch_theme(Theme::named(Some("classic")).0, cx));
        assert_eq!(mode(cx), ScrollbarMode::Always);
        cx.update(gpui_kit::component::Theme::sync_base);
        assert_eq!(mode(cx), ScrollbarMode::Always);
    }
}
