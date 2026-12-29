use super::*;
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext, VisualTestContext, point, px, size};

fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(Theme::default());
        cx.set_global(AppState::default());
        cx.set_global(crate::config_state::CurrentConfig::default());
        crate::actions::bind_default_keys(cx);
    });
}

fn main_bounds() -> WindowBounds {
    WindowBounds::Windowed(gpui_kit::Bounds::new(
        point(px(0.0), px(0.0)),
        size(px(800.0), px(600.0)),
    ))
}

/// The viewer in `window`, if that window holds one.
pub(crate) fn viewer_in(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Option<Entity<ViewerView>> {
    window
        .update(cx, |_, window, cx| {
            window
                .root::<gpui_kit::base::Root>()
                .flatten()
                .and_then(|root| root.read(cx).view().clone().downcast::<ViewerView>().ok())
        })
        .ok()
        .flatten()
}

/// Opens a viewer on a file with `text`; returns its window context and view.
fn view(
    text: &[u8],
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
    setup(cx);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("file.txt");
    std::fs::write(&path, text).unwrap();
    cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
        .unwrap();
    cx.run_until_parked();
    let window = *cx.windows().last().unwrap();
    let viewer = viewer_in(window, cx).expect("a viewer window");
    let vcx = VisualTestContext::from_window(window, cx);
    vcx.run_until_parked();
    (tmp, viewer, vcx)
}

fn numbered(lines: usize) -> Vec<u8> {
    (1..=lines)
        .map(|n| format!("line {n}\n"))
        .collect::<String>()
        .into_bytes()
}

fn shown(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.run_until_parked();
    viewer.read_with(cx, |v, _| v.shown().to_vec())
}

#[gpui_kit::test]
fn shows_the_start_of_the_file(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
    let rows = shown(&viewer, &mut cx);
    assert_eq!(rows[0], "line 1");
    assert_eq!(rows.len(), viewer.read_with(&cx, |v, _| v.screen_rows()));
}

#[gpui_kit::test]
fn arrows_and_pages_scroll(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
    let screen = viewer.read_with(&cx, |v, _| v.screen_rows());
    cx.simulate_keystrokes("down down");
    assert_eq!(shown(&viewer, &mut cx)[0], "line 3");
    cx.simulate_keystrokes("up");
    assert_eq!(shown(&viewer, &mut cx)[0], "line 2");
    cx.simulate_keystrokes("pagedown");
    assert_eq!(
        shown(&viewer, &mut cx)[0],
        format!("line {}", 2 + screen - 1)
    );
    cx.simulate_keystrokes("pageup");
    assert_eq!(shown(&viewer, &mut cx)[0], "line 2");
}

#[gpui_kit::test]
fn end_and_home_jump(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
    cx.simulate_keystrokes("ctrl-end");
    assert_eq!(shown(&viewer, &mut cx).last().unwrap(), "line 1000");
    cx.simulate_keystrokes("down");
    assert_eq!(
        shown(&viewer, &mut cx).last().unwrap(),
        "line 1000",
        "no blank space below"
    );
    cx.simulate_keystrokes("home");
    assert_eq!(shown(&viewer, &mut cx)[0], "line 1");
    cx.simulate_keystrokes("end ctrl-home");
    assert_eq!(shown(&viewer, &mut cx)[0], "line 1");
}

#[gpui_kit::test]
fn w_toggles_wrap_and_keeps_the_top_line(cx: &mut TestAppContext) {
    let long = format!("{}\nnext\n", "word ".repeat(400));
    let (_tmp, viewer, mut cx) = view(long.as_bytes(), cx);
    assert!(!viewer.read_with(&cx, |v, _| v.wraps()), "no wrap at start");
    assert_eq!(shown(&viewer, &mut cx)[1], "next");
    cx.simulate_keystrokes("w");
    assert!(viewer.read_with(&cx, |v, _| v.wraps()));
    assert!(shown(&viewer, &mut cx).len() > 2, "the long line wraps");
    cx.simulate_keystrokes("down w");
    assert!(!viewer.read_with(&cx, |v, _| v.wraps()));
    // The top row was inside line 1, so line 1 stays on top.
    assert!(shown(&viewer, &mut cx)[0].starts_with("word word"));
    assert_eq!(shown(&viewer, &mut cx)[1], "next");
}

#[gpui_kit::test]
fn the_next_viewer_opens_in_the_last_wrap_mode(cx: &mut TestAppContext) {
    let (tmp, first, mut first_cx) = view(b"x\n", cx);
    first_cx.simulate_keystrokes("w");
    assert!(first.read_with(&first_cx, |v, _| v.wraps()));
    let open_one = |cx: &mut TestAppContext| {
        let path = tmp.path().join("file.txt");
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        (viewer, VisualTestContext::from_window(window, cx))
    };
    let (second, mut second_cx) = open_one(cx);
    assert!(second.read_with(&second_cx, |v, _| v.wraps()), "wrap kept");
    second_cx.simulate_keystrokes("w");
    assert!(
        first.read_with(&first_cx, |v, _| v.wraps()),
        "an open viewer keeps its mode"
    );
    let (third, third_cx) = open_one(cx);
    assert!(
        !third.read_with(&third_cx, |v, _| v.wraps()),
        "no wrap kept"
    );
}

#[gpui_kit::test]
fn left_and_right_scroll_only_without_wrap(cx: &mut TestAppContext) {
    let long = format!("{}\n", "0123456789".repeat(100));
    let (_tmp, viewer, mut cx) = view(long.as_bytes(), cx);
    cx.simulate_keystrokes("w right");
    assert_eq!(
        viewer.read_with(&cx, |v, _| v.h_offset()),
        0,
        "wrap mode ignores Right"
    );
    cx.simulate_keystrokes("w right right");
    assert_eq!(viewer.read_with(&cx, |v, _| v.h_offset()), 16);
    assert!(shown(&viewer, &mut cx)[0].starts_with("6789"));
    cx.simulate_keystrokes("left left left");
    assert_eq!(viewer.read_with(&cx, |v, _| v.h_offset()), 0);
}

fn assert_key_closes(key: &str, cx: &mut TestAppContext) {
    let (_tmp, _viewer, mut vcx) = view(b"text\n", cx);
    assert_eq!(cx.windows().len(), 1);
    vcx.simulate_keystrokes(key);
    vcx.run_until_parked();
    assert!(cx.windows().is_empty(), "{key}");
}

#[gpui_kit::test]
fn escape_closes_the_viewer(cx: &mut TestAppContext) {
    assert_key_closes("escape", cx);
}

#[gpui_kit::test]
fn q_closes_the_viewer(cx: &mut TestAppContext) {
    assert_key_closes("q", cx);
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn cmd_w_closes_the_viewer(cx: &mut TestAppContext) {
    assert_key_closes("cmd-w", cx);
}

#[gpui_kit::test]
fn alt_f4_closes_only_the_viewer(cx: &mut TestAppContext) {
    // The global Alt-F4 is Quit; in a viewer it must close just that window.
    assert_key_closes("alt-f4", cx);
}

#[gpui_kit::test]
fn status_line_counts_lines_in_the_background(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(&numbered(500), cx);
    cx.run_until_parked();
    let status = viewer.update(&mut cx, |v, cx| v.status_text(cx));
    assert!(status.contains("line 1 of 500"), "{status}");
    cx.simulate_keystrokes("down down");
    let status = viewer.update(&mut cx, |v, cx| v.status_text(cx));
    assert!(status.contains("line 3 of 500"), "{status}");
    assert!(
        status.contains("file.txt") && status.contains("wrap"),
        "{status}"
    );
}

#[gpui_kit::test]
fn empty_file_shows_nothing(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(b"", cx);
    assert!(shown(&viewer, &mut cx).is_empty());
    let status = viewer.update(&mut cx, |v, cx| v.status_text(cx));
    assert!(
        status.contains("0 lines") && !status.contains("line 1"),
        "{status}"
    );
    cx.simulate_keystrokes("end pagedown down up");
    assert!(shown(&viewer, &mut cx).is_empty());
}

#[gpui_kit::test]
fn window_title_is_the_full_path_alone() {
    assert_eq!(
        window_title(std::path::Path::new("/a/b/notes.txt")),
        "/a/b/notes.txt"
    );
    assert_eq!(
        window_title(std::path::Path::new("sftp://box/srv/notes.txt")),
        "sftp://box/srv/notes.txt"
    );
}

#[gpui_kit::test]
fn the_next_viewer_opens_where_the_last_one_was(cx: &mut TestAppContext) {
    let (_tmp, _viewer, vcx) = view(b"x\n", cx);
    vcx.run_until_parked();
    let saved = cx.update(|cx| cx.global::<AppState>().state.viewer);
    assert!(saved.is_some(), "the viewer's bounds are remembered");
}

fn bounds_of(
    cx: &mut VisualTestContext,
    selector: &'static str,
) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} not drawn"))
}

#[gpui_kit::test]
fn wheel_scrolls_rows(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
    let at = bounds_of(&mut cx, "viewer-row-0").center();
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: at,
        delta: gpui_kit::ScrollDelta::Lines(point(0.0, -3.0)),
        ..Default::default()
    });
    assert_eq!(shown(&viewer, &mut cx)[0], "line 4");
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: at,
        delta: gpui_kit::ScrollDelta::Lines(point(0.0, 1.0)),
        ..Default::default()
    });
    assert_eq!(shown(&viewer, &mut cx)[0], "line 3");
}

fn wheel(cx: &mut VisualTestContext, delta: gpui_kit::ScrollDelta) {
    let at = bounds_of(cx, "viewer-row-0").center();
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: at,
        delta,
        ..Default::default()
    });
}

#[gpui_kit::test]
fn a_sideways_swipe_scrolls_columns_only_without_wrap(cx: &mut TestAppContext) {
    let long: String = (1..=100)
        .map(|n| format!("line {n} {}\n", "x".repeat(300)))
        .collect();
    let (_tmp, viewer, mut cx) = view(long.as_bytes(), cx);
    let w = viewer.read_with(&cx, |v, _| v.char_width());
    let offset = |cx: &mut VisualTestContext| viewer.read_with(cx, |v, _| v.h_offset());
    let swipe = |cx: &mut VisualTestContext, cols: f32, y: f32| {
        wheel(
            cx,
            gpui_kit::ScrollDelta::Pixels(point(px(cols * w), px(y))),
        )
    };
    // A swipe to the left reveals what is to the right; its slight
    // vertical drift moves no rows.
    swipe(&mut cx, -5.5, 2.0);
    assert_eq!(offset(&mut cx), 5);
    swipe(&mut cx, -0.5, 0.0);
    assert_eq!(offset(&mut cx), 6, "fractions add up");
    assert!(shown(&viewer, &mut cx)[0].starts_with(" xxx"));
    swipe(&mut cx, 100.0, 0.0);
    assert_eq!(offset(&mut cx), 0, "stops at the left");
    swipe(&mut cx, -10_000.0, 0.0);
    let far = offset(&mut cx);
    assert!(far > 0 && far < 309, "stops at the widest row: {far}");
    cx.simulate_keystrokes("w");
    swipe(&mut cx, -20.0, 0.0);
    assert_eq!(offset(&mut cx), 0, "wrap mode ignores it");
    assert!(
        shown(&viewer, &mut cx)[0].starts_with("line 1 "),
        "and moves no rows"
    );
}

#[gpui_kit::test]
fn dragging_the_scrollbar_moves_by_byte_position(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(&numbered(10_000), cx);
    let track = bounds_of(&mut cx, "viewer-scrollbar");
    let thumb = bounds_of(&mut cx, "viewer-thumb");
    let x = track.center().x;
    let modifiers = gpui_kit::Modifiers::default();
    let left = gpui_kit::MouseButton::Left;
    cx.simulate_mouse_down(thumb.center(), left, modifiers);
    let middle = point(x, track.origin.y + track.size.height / 2.0);
    cx.simulate_mouse_move(middle, left, modifiers);
    cx.simulate_mouse_up(middle, left, modifiers);
    let top = viewer.read_with(&cx, |v, _| v.top());
    let len = numbered(10_000).len() as u64;
    assert!(top > len * 4 / 10 && top < len * 6 / 10, "{top} of {len}");
    // Rows still start at line starts.
    assert!(shown(&viewer, &mut cx)[0].starts_with("line "));
    // Dragging to the bottom shows the end, without blank space.
    let bottom = point(x, track.origin.y + track.size.height);
    let thumb = bounds_of(&mut cx, "viewer-thumb");
    cx.simulate_mouse_down(thumb.center(), left, modifiers);
    cx.simulate_mouse_move(bottom, left, modifiers);
    cx.simulate_mouse_up(bottom, left, modifiers);
    assert_eq!(shown(&viewer, &mut cx).last().unwrap(), "line 10000");
}

/// Like every other scrollbar's: long enough to see in a long file, at the
/// track's ends at the file's, and gone when the whole file shows.
#[gpui_kit::test]
fn the_thumb_shows_the_place_in_a_long_file(cx: &mut TestAppContext) {
    let (_tmp, _viewer, mut cx) = view(&numbered(10_000), cx);
    let track = bounds_of(&mut cx, "viewer-scrollbar");
    let thumb = bounds_of(&mut cx, "viewer-thumb");
    assert_eq!(thumb.size, size(px(4.0), px(48.0)));
    let window = cx.update(|window, _| window.viewport_size());
    assert_eq!(track.right(), window.width, "at the window's edge");
    assert_eq!(thumb.top(), track.top());
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let thumb = bounds_of(&mut cx, "viewer-thumb");
    assert!(
        (thumb.bottom() - track.bottom()).abs() < px(1.0),
        "{thumb:?}"
    );
}

#[gpui_kit::test]
fn a_file_shown_whole_has_no_thumb(cx: &mut TestAppContext) {
    let (_tmp, _viewer, mut cx) = view(&numbered(3), cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("viewer-scrollbar").is_some());
    assert!(cx.debug_bounds("viewer-thumb").is_none());
}

#[gpui_kit::test]
fn clicking_the_track_jumps_there(cx: &mut TestAppContext) {
    let (_tmp, viewer, mut cx) = view(&numbered(10_000), cx);
    let track = bounds_of(&mut cx, "viewer-scrollbar");
    let at = point(track.center().x, track.origin.y + track.size.height * 0.75);
    let modifiers = gpui_kit::Modifiers::default();
    cx.simulate_mouse_down(at, gpui_kit::MouseButton::Left, modifiers);
    cx.simulate_mouse_up(at, gpui_kit::MouseButton::Left, modifiers);
    let top = viewer.read_with(&cx, |v, _| v.top());
    let len = numbered(10_000).len() as u64;
    assert!(top > len * 6 / 10, "{top} of {len}");
}

#[gpui_kit::test]
fn closing_the_main_window_closes_the_viewers(cx: &mut TestAppContext) {
    setup(cx);
    cx.add_empty_window();
    let main = cx.windows()[0];
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("f");
    std::fs::write(&path, b"x").unwrap();
    cx.update(|cx| {
        crate::windows::close_all_when_main_closes(main, cx).detach();
        open(path.clone(), &path, main_bounds(), None, None, None, cx).unwrap();
        open(path.clone(), &path, main_bounds(), None, None, None, cx).unwrap();
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 3);
    main.update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

mod search {
    use super::*;
    use crate::viewer_view::search::LastSearch;
    use gpui_kit::component::WindowExt;
    use yagni_commander_core::find::text::Text;

    /// Lets the running search end and its result arrive.
    fn settle(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) {
        for _ in 0..400 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
            if !viewer.read_with(cx, |v, _| v.searching()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("the search never ended");
    }

    pub(super) fn dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    /// Ctrl-F, `text` typed over the prefill, Enter; waits for the result.
    fn find(viewer: &Entity<ViewerView>, text: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        settle(viewer, cx);
    }

    #[gpui_kit::test]
    fn alt_letters_toggle_the_options(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        cx.update(|_, cx| cx.set_global(LastSearch(Text::default())));
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_input("line 5");
        // From the text field: the boxes toggle, the focus stays there.
        cx.simulate_keystrokes("alt-c alt-r alt-w alt-r");
        cx.simulate_input("0");
        // From the buttons: Alt-R again, then Enter (Find has no letter).
        cx.simulate_keystrokes("tab tab tab tab alt-r alt-r enter");
        cx.run_until_parked();
        assert!(!dialog_open(&mut cx));
        settle(&viewer, &mut cx);
        let last = cx.update(|_, cx| cx.global::<LastSearch>().0.clone());
        assert_eq!(last.pattern, "line 50");
        assert!(last.case_sensitive && !last.regex && last.whole_words);
        assert!(viewer.read_with(&cx, |v, _| v.current_match()).is_some());
    }

    #[gpui_kit::test]
    fn a_found_match_becomes_the_selection(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        find(&viewer, "line 500", &mut cx);
        let m = viewer.read_with(&cx, |v, _| v.current_match()).unwrap();
        assert_eq!(viewer.read_with(&cx, |v, _| v.selection_range()), Some(m));
        cx.simulate_keystrokes("ctrl-c");
        let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(copied.as_deref(), Some("line 500"));
    }

    fn prefill(
        viewer: &Entity<ViewerView>,
        range: std::ops::Range<u64>,
        cx: &mut VisualTestContext,
    ) -> Option<String> {
        viewer.update(cx, |v, _| {
            v.select_bytes(range);
            v.find_prefill()
        })
    }

    #[gpui_kit::test]
    fn ctrl_f_starts_with_a_short_one_line_selection(cx: &mut TestAppContext) {
        let mut text = b"hello world\nsecond\n".to_vec();
        text.extend(vec![b'x'; 300]);
        text.extend(b"\xff\xfe\n");
        let (_tmp, viewer, mut cx) = view(&text, cx);
        assert_eq!(prefill(&viewer, 6..11, &mut cx).as_deref(), Some("world"));
        assert_eq!(prefill(&viewer, 6..15, &mut cx), None, "spans a line break");
        assert_eq!(prefill(&viewer, 19..319, &mut cx), None, "over 256 bytes");
        assert_eq!(prefill(&viewer, 319..321, &mut cx), None, "invalid UTF-8");
        assert_eq!(prefill(&viewer, 3..3, &mut cx), None, "empty");
    }

    #[gpui_kit::test]
    fn after_a_search_ctrl_f_keeps_the_typed_pattern(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        // Case-insensitive: the match reads "line 500", the pattern doesn't.
        find(&viewer, "LINE 500", &mut cx);
        assert!(viewer.read_with(&cx, |v, _| v.selection_range()).is_some());
        assert_eq!(viewer.update(&mut cx, |v, _| v.find_prefill()), None);
    }

    #[gpui_kit::test]
    fn a_hex_match_extends_in_the_characters(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"0123456789abcdef", cx);
        cx.simulate_keystrokes("h");
        find(&viewer, "45", &mut cx);
        assert_eq!(
            viewer.read_with(&cx, |v, _| v.selection_range()),
            Some(4..6)
        );
        // Shift-press in the characters (they start at column 60), drag on
        // in them: the head follows the characters, not the codes.
        let row = cx.debug_bounds("viewer-row-0").unwrap();
        let w = viewer.read_with(&cx, |v, _| v.char_width());
        let col = |c: f32| point(row.origin.x + px(c * w), row.center().y);
        let shift = gpui_kit::Modifiers {
            shift: true,
            ..Default::default()
        };
        let left = gpui_kit::MouseButton::Left;
        cx.simulate_mouse_down(col(70.2), left, shift);
        cx.simulate_mouse_move(col(72.2), left, shift);
        cx.simulate_mouse_up(col(72.2), left, shift);
        cx.run_until_parked();
        assert_eq!(
            viewer.read_with(&cx, |v, _| v.selection_range()),
            Some(4..12)
        );
    }

    #[gpui_kit::test]
    fn the_prefill_is_what_ctrl_f_searches(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"one two\ntwo three\n", cx);
        cx.update(|_, cx| {
            cx.set_global(LastSearch(Text {
                pattern: "three".into(),
                ..Default::default()
            }))
        });
        viewer.update(&mut cx, |v, _| v.select_bytes(4..7));
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        settle(&viewer, &mut cx);
        assert_eq!(viewer.read_with(&cx, |v, _| v.current_match()), Some(4..7));
    }

    /// (row on screen, marked text) of every marked row.
    fn marks(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> Vec<(usize, String)> {
        cx.run_until_parked();
        viewer.read_with(cx, |v, _| {
            v.shown_marks()
                .iter()
                .enumerate()
                .flat_map(|(ix, m)| m.iter().map(move |m| (ix, m.clone())))
                .collect()
        })
    }

    fn top_row(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> String {
        shown(viewer, cx)[0].clone()
    }

    #[gpui_kit::test]
    fn ctrl_f_finds_and_marks_the_match_a_third_down(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        find(&viewer, "line 500", &mut cx);
        assert!(!dialog_open(&mut cx));
        let screen = viewer.read_with(&cx, |v, _| v.screen_rows());
        assert_eq!(marks(&viewer, &mut cx), [(screen / 3, "line 500".into())]);
        // The view keeps keys: Escape still closes it.
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn a_match_on_screen_leaves_the_view_alone(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        find(&viewer, "line 5", &mut cx);
        assert_eq!(top_row(&viewer, &mut cx), "line 1");
        assert_eq!(marks(&viewer, &mut cx), [(4, "line 5".into())]);
    }

    #[gpui_kit::test]
    fn f3_and_shift_f3_step_through_matches(cx: &mut TestAppContext) {
        let text: String = (0..300)
            .map(|n| {
                if n % 100 == 50 {
                    format!("needle {n}\n")
                } else {
                    format!("{n}\n")
                }
            })
            .collect();
        let (_tmp, viewer, mut cx) = view(text.as_bytes(), cx);
        let current = |cx: &mut VisualTestContext| {
            let m = viewer.read_with(cx, |v, _| v.current_match()).unwrap();
            text[m.start as usize..].lines().next().unwrap().to_owned()
        };
        find(&viewer, "needle", &mut cx);
        assert_eq!(current(&mut cx), "needle 50");
        cx.simulate_keystrokes("f3");
        settle(&viewer, &mut cx);
        assert_eq!(current(&mut cx), "needle 150");
        cx.simulate_keystrokes("f3");
        settle(&viewer, &mut cx);
        assert_eq!(current(&mut cx), "needle 250");
        cx.simulate_keystrokes("f3");
        settle(&viewer, &mut cx);
        assert!(dialog_open(&mut cx), "not found");
        assert_eq!(current(&mut cx), "needle 250", "the match stays");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1, "Escape closed only the box");
        cx.simulate_keystrokes("shift-f3");
        settle(&viewer, &mut cx);
        assert_eq!(current(&mut cx), "needle 150");
        // Off screen, F3 starts at the top of the screen.
        cx.simulate_keystrokes("ctrl-home f3");
        settle(&viewer, &mut cx);
        assert_eq!(current(&mut cx), "needle 50");
        // Enter is F3 too.
        cx.simulate_keystrokes("enter");
        settle(&viewer, &mut cx);
        assert_eq!(current(&mut cx), "needle 150");
    }

    #[gpui_kit::test]
    fn f3_without_a_search_opens_the_dialog(cx: &mut TestAppContext) {
        for key in ["f3", "shift-f3", "enter"] {
            let (_tmp, _viewer, mut vcx) = view(b"text\n", cx);
            vcx.simulate_keystrokes(key);
            vcx.run_until_parked();
            assert!(dialog_open(&mut vcx), "{key}");
            vcx.simulate_keystrokes("escape");
            vcx.run_until_parked();
            assert!(!dialog_open(&mut vcx));
            vcx.simulate_keystrokes("escape");
            vcx.run_until_parked();
        }
    }

    #[gpui_kit::test]
    fn empty_text_does_nothing_and_a_bad_regex_says_so(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"a (b)\n", cx);
        cx.simulate_keystrokes("ctrl-f enter");
        cx.run_until_parked();
        assert!(dialog_open(&mut cx), "empty: the dialog stays");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|_, cx| {
            cx.set_global(LastSearch(Text {
                pattern: "(".into(),
                regex: true,
                ..Text::default()
            }))
        });
        cx.simulate_keystrokes("ctrl-f enter");
        cx.run_until_parked();
        assert!(!viewer.read_with(&cx, |v, _| v.searching()));
        // The error box over the dialog; closing it goes back to the dialog.
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(dialog_open(&mut cx));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(&mut cx));
        assert_eq!(viewer.read_with(&cx, |v, _| v.current_match()), None);
    }

    #[gpui_kit::test]
    fn the_dialog_starts_with_the_last_search_from_any_viewer(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view(b"one Two two\n", cx);
        vcx.simulate_keystrokes("ctrl-f");
        vcx.run_until_parked();
        vcx.simulate_input("two");
        // Tab to Case-sensitive, Space ticks it.
        vcx.simulate_keystrokes("tab space enter");
        vcx.run_until_parked();
        settle(&viewer, &mut vcx);
        assert_eq!(
            viewer.read_with(&vcx, |v, _| v.current_match()),
            Some(8..11)
        );
        // A second viewer's dialog: Enter searches the same way.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("other.txt");
        std::fs::write(&path, b"Two two\n").unwrap();
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let other = viewer_in(window, cx).unwrap();
        let mut ocx = VisualTestContext::from_window(window, cx);
        ocx.run_until_parked();
        ocx.simulate_keystrokes("ctrl-f enter");
        ocx.run_until_parked();
        settle(&other, &mut ocx);
        assert_eq!(other.read_with(&ocx, |v, _| v.current_match()), Some(4..7));
    }

    #[gpui_kit::test]
    fn escape_stops_a_long_search_and_the_status_line_says_so(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        viewer.update(&mut cx, |v, _| v.search.hold = true);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_input("line 900");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let status = |cx: &mut VisualTestContext| viewer.update(cx, |v, cx| v.status_text(cx));
        assert!(!status(&mut cx).contains("searching"), "quiet at first");
        for _ in 0..3 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
        }
        assert!(
            status(&mut cx).contains("searching... 0%"),
            "{}",
            status(&mut cx)
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1, "Escape stopped the search only");
        assert!(!viewer.read_with(&cx, |v, _| v.searching()));
        viewer.update(&mut cx, |v, _| {
            v.search
                .held
                .take()
                .unwrap()
                .store(false, Ordering::Relaxed)
        });
        for _ in 0..5 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
        }
        assert_eq!(viewer.read_with(&cx, |v, _| v.current_match()), None);
        assert_eq!(top_row(&viewer, &mut cx), "line 1");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn without_wrap_the_columns_follow_the_match(cx: &mut TestAppContext) {
        let line = format!("{}needle\n", "x".repeat(500));
        let (_tmp, viewer, mut cx) = view(line.as_bytes(), cx);
        find(&viewer, "needle", &mut cx);
        assert!(viewer.read_with(&cx, |v, _| v.h_offset()) > 0);
        assert_eq!(marks(&viewer, &mut cx), [(0, "needle".into())]);
    }

    #[gpui_kit::test]
    fn a_wrapped_match_is_marked_on_each_row(cx: &mut TestAppContext) {
        let (tmp, first, mut vcx) = view(b"y", cx);
        vcx.simulate_keystrokes("w");
        let cols = first.read_with(&vcx, |v, _| v.cols) as usize;
        let path = tmp.path().join("wide.txt");
        std::fs::write(&path, format!("{}abcdef\n", "x".repeat(cols - 3))).unwrap();
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        let mut cx = VisualTestContext::from_window(window, cx);
        cx.run_until_parked();
        find(&viewer, "abcdef", &mut cx);
        assert_eq!(
            marks(&viewer, &mut cx),
            [(0, "abc".into()), (1, "def".into())]
        );
    }

    #[gpui_kit::test]
    fn alt_f7_text_opens_at_the_first_match(cx: &mut TestAppContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("file.txt");
        std::fs::write(&path, numbered(1000)).unwrap();
        let text = Text {
            pattern: "LINE 700".into(),
            ..Text::default()
        };
        cx.update(|cx| {
            open(
                path.clone(),
                &path,
                main_bounds(),
                None,
                Some(text),
                None,
                cx,
            )
        })
        .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        let mut vcx = VisualTestContext::from_window(window, cx);
        settle(&viewer, &mut vcx);
        let screen = viewer.read_with(&vcx, |v, _| v.screen_rows());
        assert_eq!(marks(&viewer, &mut vcx), [(screen / 3, "line 700".into())]);
        let last = cx.update(|cx| cx.global::<LastSearch>().0.pattern.clone());
        assert_eq!(last, "LINE 700");
    }
}

mod hex {
    use super::*;

    #[gpui_kit::test]
    fn h_shows_hex_and_t_text_keeping_the_top_byte(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        cx.simulate_keystrokes("down down down down down"); // "line 6" at 35
        let top = viewer.read_with(&cx, |v, _| v.top());
        assert_eq!(top, 35);
        cx.simulate_keystrokes("h");
        assert!(viewer.read_with(&cx, |v, _| v.hex()));
        assert_eq!(viewer.read_with(&cx, |v, _| v.top()), 32);
        let rows = shown(&viewer, &mut cx);
        assert!(
            rows[0].starts_with("00000020  20 35 0A 6C 69 6E 65 20  36 0A "),
            "{}",
            rows[0]
        );
        assert!(rows[0].ends_with("   5.line 6.line 7"), "{}", rows[0]);
        cx.simulate_keystrokes("down");
        assert_eq!(viewer.read_with(&cx, |v, _| v.top()), 48);
        cx.simulate_keystrokes("h");
        assert_eq!(
            viewer.read_with(&cx, |v, _| v.top()),
            48,
            "H again does nothing"
        );
        // Back to text: the line holding byte 48 ("line 7" starts at 42).
        cx.simulate_keystrokes("t");
        assert_eq!(viewer.read_with(&cx, |v, _| v.top()), 42);
        assert_eq!(shown(&viewer, &mut cx)[0], "line 7");
    }

    #[gpui_kit::test]
    fn w_does_nothing_in_hex_and_the_wrap_mode_comes_back(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(100), cx);
        cx.simulate_keystrokes("h w");
        assert!(viewer.read_with(&cx, |v, _| v.hex() && !v.wraps()));
        cx.simulate_keystrokes("t");
        assert!(
            viewer.read_with(&cx, |v, _| !v.hex() && !v.wraps()),
            "still no wrap"
        );
        cx.simulate_keystrokes("t");
        assert!(
            viewer.read_with(&cx, |v, _| !v.hex() && !v.wraps()),
            "T in text does nothing"
        );
    }

    #[gpui_kit::test]
    fn the_status_line_shows_the_offset(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(100), cx);
        cx.simulate_keystrokes("h down down");
        cx.run_until_parked();
        let status = viewer.update(&mut cx, |v, cx| v.status_text(cx));
        assert!(status.ends_with(" · hex · offset 20"), "{status}");
    }

    #[gpui_kit::test]
    fn ends_and_pages_work_in_hex(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx); // 8,893 bytes
        cx.simulate_keystrokes("h end");
        let rows = shown(&viewer, &mut cx);
        assert!(rows.last().unwrap().starts_with("000022B0  "), "{rows:?}");
        cx.simulate_keystrokes("home pagedown");
        let screen = viewer.read_with(&cx, |v, _| v.screen_rows()) as u64;
        assert_eq!(viewer.read_with(&cx, |v, _| v.top()), (screen - 1) * 16);
    }

    #[gpui_kit::test]
    fn left_and_right_scroll_a_narrow_hex_view(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(100), cx);
        cx.simulate_resize(gpui_kit::size(px(300.0), px(400.0)));
        cx.simulate_keystrokes("h");
        cx.run_until_parked();
        cx.simulate_keystrokes("right");
        assert_eq!(viewer.read_with(&cx, |v, _| v.h_offset()), 8);
        // Past the offset's 8 digits.
        assert!(shown(&viewer, &mut cx)[0].starts_with("  6C 69 6E "));
    }

    #[gpui_kit::test]
    fn a_match_shows_in_both_columns(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"abc needle xyz\n", cx);
        cx.simulate_keystrokes("h ctrl-f");
        cx.run_until_parked();
        cx.simulate_input("needle");
        cx.simulate_keystrokes("enter");
        for _ in 0..50 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
            if !viewer.read_with(&cx, |v, _| v.searching()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let marks = viewer.read_with(&cx, |v, _| v.shown_marks()[0].clone());
        // Across the gap after the 8th byte.
        assert_eq!(marks, ["6E 65 65 64  6C 65", "needle"]);
    }
}

mod ascii {
    use super::*;

    fn open_named(
        name: &str,
        bytes: &[u8],
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        (tmp, viewer, VisualTestContext::from_window(window, cx))
    }

    /// The first row, and whether the status line says ASCII (else UTF-8).
    fn first(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> (String, bool) {
        let row = shown(viewer, cx)[0].clone();
        let status = viewer.update(cx, |v, cx| v.status_text(cx));
        let ascii = status.contains("wrap · ASCII · ");
        assert_ne!(ascii, status.contains("wrap · UTF-8 · "), "{status}");
        (row, ascii)
    }

    #[gpui_kit::test]
    fn a_binary_file_opens_in_ascii_and_a_toggles(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view("\0æ日 x\n".as_bytes(), cx);
        assert_eq!(first(&viewer, &mut cx), ("······ x".into(), true));
        cx.simulate_keystrokes("a");
        assert_eq!(first(&viewer, &mut cx), ("·æ日 x".into(), false));
        cx.simulate_keystrokes("a");
        assert_eq!(first(&viewer, &mut cx), ("······ x".into(), true));
    }

    #[gpui_kit::test]
    fn a_text_file_opens_in_utf8_and_a_toggles(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view("smørrebrød\n".as_bytes(), cx);
        assert_eq!(first(&viewer, &mut cx), ("smørrebrød".into(), false));
        cx.simulate_keystrokes("a");
        assert_eq!(first(&viewer, &mut cx), ("sm··rrebr··d".into(), true));
    }

    #[gpui_kit::test]
    fn a_keeps_the_place_and_the_mode_survives_hex(cx: &mut TestAppContext) {
        let text = "æøå ord ".repeat(2000);
        let (_tmp, viewer, mut cx) = view(text.as_bytes(), cx);
        cx.simulate_keystrokes("w pagedown pagedown");
        shown(&viewer, &mut cx);
        let top = viewer.read_with(&cx, |v, _| v.top());
        assert!(top > 0);
        cx.simulate_keystrokes("a");
        shown(&viewer, &mut cx);
        let (now, end) = viewer.read_with(&cx, |v, _| (v.top(), v.drawn[0].end));
        assert!(now <= top && top < end, "{now}..{end} holds {top}");
        cx.simulate_keystrokes("h a t");
        assert!(first(&viewer, &mut cx).1, "A does nothing in hex");
    }

    #[gpui_kit::test]
    fn a_does_nothing_over_other_modes(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view("# æ\n".as_bytes(), cx);
        cx.simulate_keystrokes("m a t");
        assert_eq!(first(&viewer, &mut cx), ("# æ".into(), false));
        cx.simulate_keystrokes("s a t");
        assert_eq!(first(&viewer, &mut cx), ("# æ".into(), false));
    }

    #[gpui_kit::test]
    fn source_mode_shows_everything(cx: &mut TestAppContext) {
        // A NUL is valid UTF-8, so source mode takes the file.
        let (_tmp, viewer, mut cx) = open_named("a.rs", "// æ\0\n".as_bytes(), cx);
        assert!(viewer.read_with(&cx, |v, _| v.source().is_some()));
        assert_eq!(first(&viewer, &mut cx), ("// æ·".into(), false));
        cx.simulate_keystrokes("t");
        assert_eq!(first(&viewer, &mut cx), ("// ···".into(), true));
        cx.simulate_keystrokes("s");
        assert_eq!(first(&viewer, &mut cx), ("// æ·".into(), false));
    }

    #[gpui_kit::test]
    fn reload_keeps_the_choice(cx: &mut TestAppContext) {
        let (tmp, viewer, mut cx) = view("\0æ\n".as_bytes(), cx);
        cx.simulate_keystrokes("a");
        std::fs::write(tmp.path().join("file.txt"), "\0ø\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(first(&viewer, &mut cx), ("·ø".into(), false));
        cx.simulate_keystrokes("a");
        std::fs::write(tmp.path().join("file.txt"), "å\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(first(&viewer, &mut cx), ("··".into(), true));
    }

    #[gpui_kit::test]
    fn copy_takes_the_bytes_behind_the_placeholders(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view("smørrebrød\n".as_bytes(), cx);
        cx.simulate_keystrokes("a ctrl-a ctrl-c");
        assert!(first(&viewer, &mut cx).1);
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("smørrebrød\n"));
    }
}

mod select {
    use super::*;
    use gpui_kit::{Modifiers, MouseButton, Pixels, Point};

    /// The window point of column `col` (fractional) on screen row `row`.
    fn at(
        viewer: &Entity<ViewerView>,
        row: usize,
        col: f32,
        cx: &mut VisualTestContext,
    ) -> Point<Pixels> {
        let selector: &'static str = Box::leak(format!("viewer-row-{row}").into_boxed_str());
        let b = bounds_of(cx, selector);
        let w = viewer.read_with(cx, |v, _| v.char_width());
        point(b.origin.x + px(col * w), b.center().y)
    }

    fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
        let m = Modifiers::default();
        cx.simulate_mouse_down(from, MouseButton::Left, m);
        cx.simulate_mouse_move(to, MouseButton::Left, m);
        cx.simulate_mouse_up(to, MouseButton::Left, m);
        cx.run_until_parked();
    }

    fn clicks(p: Point<Pixels>, count: usize, shift: bool, cx: &mut VisualTestContext) {
        let modifiers = Modifiers {
            shift,
            ..Default::default()
        };
        cx.simulate_event(gpui_kit::MouseDownEvent {
            button: MouseButton::Left,
            position: p,
            modifiers,
            click_count: count,
            first_mouse: false,
        });
        cx.simulate_event(gpui_kit::MouseUpEvent {
            button: MouseButton::Left,
            position: p,
            modifiers,
            click_count: count,
        });
        cx.run_until_parked();
    }

    pub(super) fn selection(
        viewer: &Entity<ViewerView>,
        cx: &mut VisualTestContext,
    ) -> Option<std::ops::Range<u64>> {
        cx.run_until_parked();
        viewer.read_with(cx, |v, _| v.selection_range())
    }

    pub(super) fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()))
    }

    #[gpui_kit::test]
    fn dragging_selects_and_ctrl_c_copies(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"line 1\nline 2\nline 3\n", cx);
        let (from, to) = (at(&viewer, 0, 5.2, &mut cx), at(&viewer, 1, 4.8, &mut cx));
        drag(from, to, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(5..12));
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("1\nline "));
        let shown = viewer.read_with(&cx, |v, _| v.shown_selection().to_vec());
        assert_eq!(shown[0], ["1"]);
        assert_eq!(shown[1], ["line "]);
        assert!(shown[2].is_empty());
    }

    #[gpui_kit::test]
    fn ctrl_insert_copies_too(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"abc def\n", cx);
        let (from, to) = (at(&viewer, 0, 0.1, &mut cx), at(&viewer, 0, 2.9, &mut cx));
        drag(from, to, &mut cx);
        cx.simulate_keystrokes("ctrl-insert");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("abc"));
    }

    #[gpui_kit::test]
    fn shift_click_extends_from_the_anchor(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"0123456789\n", cx);
        let (from, to) = (at(&viewer, 0, 2.1, &mut cx), at(&viewer, 0, 4.1, &mut cx));
        drag(from, to, &mut cx);
        let p = at(&viewer, 0, 8.1, &mut cx);
        clicks(p, 1, true, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(2..8));
        let p = at(&viewer, 0, 0.1, &mut cx);
        clicks(p, 1, true, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(0..2));
    }

    #[gpui_kit::test]
    fn double_click_selects_a_word_and_triple_click_a_line(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"say hello_world now\nnext\n", cx);
        let p = at(&viewer, 0, 6.5, &mut cx);
        clicks(p, 2, false, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(4..15));
        clicks(p, 3, false, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(0..20));
    }

    #[gpui_kit::test]
    fn double_click_past_the_last_line_selects_its_last_word(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"first\nsay hello", cx);
        let p = at(&viewer, 1, 30.0, &mut cx);
        clicks(p, 2, false, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(10..15));
        clicks(p, 3, false, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(6..15));
    }

    #[gpui_kit::test]
    fn a_click_clears_the_selection(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"abc def\n", cx);
        let (from, to) = (at(&viewer, 0, 0.1, &mut cx), at(&viewer, 0, 2.9, &mut cx));
        drag(from, to, &mut cx);
        let p = at(&viewer, 0, 5.0, &mut cx);
        clicks(p, 1, false, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), None);
    }

    #[gpui_kit::test]
    fn ctrl_c_without_a_selection_copies_nothing(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"abc\n", cx);
        cx.update(|_, cx| {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".into()))
        });
        let p = at(&viewer, 0, 1.0, &mut cx);
        clicks(p, 1, false, &mut cx);
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("before"));
    }

    #[gpui_kit::test]
    fn ctrl_a_selects_the_whole_file(cx: &mut TestAppContext) {
        let text = numbered(1000);
        let (_tmp, viewer, mut cx) = view(&text, cx);
        cx.simulate_keystrokes("ctrl-a");
        assert_eq!(selection(&viewer, &mut cx), Some(0..text.len() as u64));
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(&mut cx).unwrap().as_bytes(), &text[..]);
    }

    #[gpui_kit::test]
    fn a_selection_over_the_cap_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"abc\n", cx);
        let cap = yagni_commander_core::viewer::COPY_CAP;
        viewer.update(&mut cx, |v, _| v.select_bytes(0..cap + 1));
        cx.simulate_keystrokes("ctrl-c");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| {
            use gpui_kit::component::WindowExt;
            window.has_active_dialog(cx)
        }));
    }

    #[gpui_kit::test]
    fn the_selection_survives_w_h_and_scrolling(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        let (from, to) = (at(&viewer, 1, 0.1, &mut cx), at(&viewer, 2, 2.1, &mut cx));
        drag(from, to, &mut cx);
        let before = selection(&viewer, &mut cx);
        assert!(before.is_some());
        cx.simulate_keystrokes("w h down down pagedown pageup t w");
        assert_eq!(selection(&viewer, &mut cx), before);
    }

    #[gpui_kit::test]
    fn hex_copies_the_column_the_drag_started_in(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"0123456789abcdefXYZ", cx);
        cx.simulate_keystrokes("h");
        // Byte i's code starts at column 10 + 3i (+1 from the 9th on).
        let code = |i: usize| (10 + i * 3 + usize::from(i >= 8)) as f32;
        let (from, to) = (
            at(&viewer, 0, code(1) + 0.2, &mut cx),
            at(&viewer, 0, code(3) + 1.8, &mut cx),
        );
        drag(from, to, &mut cx);
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("31 32 33"));
        let marks = viewer.read_with(&cx, |v, _| v.shown_selection()[0].clone());
        assert_eq!(marks, ["31 32 33", "123"]);
        // The characters start at column 60.
        let (from, to) = (at(&viewer, 0, 60.2, &mut cx), at(&viewer, 1, 60.9, &mut cx));
        drag(from, to, &mut cx);
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("0123456789abcdefX"));
    }

    #[gpui_kit::test]
    fn the_scrollbar_does_not_touch_the_selection(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        let (from, to) = (at(&viewer, 0, 0.1, &mut cx), at(&viewer, 0, 3.9, &mut cx));
        drag(from, to, &mut cx);
        let track = bounds_of(&mut cx, "viewer-scrollbar");
        clicks(track.center(), 1, false, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(0..4));
    }

    #[gpui_kit::test]
    fn a_release_outside_the_window_ends_the_drag(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"0123456789\n", cx);
        let m = Modifiers::default();
        let (a, b, c) = (
            at(&viewer, 0, 0.1, &mut cx),
            at(&viewer, 0, 3.1, &mut cx),
            at(&viewer, 0, 8.1, &mut cx),
        );
        cx.simulate_mouse_down(a, MouseButton::Left, m);
        cx.simulate_mouse_move(b, MouseButton::Left, m);
        // Released elsewhere: the next move has no button.
        cx.simulate_mouse_move(c, None::<MouseButton>, m);
        cx.simulate_mouse_move(a, MouseButton::Left, m);
        assert_eq!(selection(&viewer, &mut cx), Some(0..3));
    }

    #[gpui_kit::test]
    fn dragging_below_the_end_selects_the_last_byte(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"ab\ncd", cx);
        let p = at(&viewer, 1, 0.0, &mut cx);
        let below = point(p.x, p.y + px(5.0 * LINE_HEIGHT));
        let from = at(&viewer, 0, 0.1, &mut cx);
        drag(from, below, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(0..5));
    }

    fn tick(cx: &mut VisualTestContext) {
        cx.executor()
            .advance_clock(crate::viewer_view::select::TICK);
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn dragging_past_the_bottom_scrolls_and_extends(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        let m = Modifiers::default();
        let start = at(&viewer, 0, 0.1, &mut cx);
        let status = bounds_of(&mut cx, "viewer-status").center();
        cx.simulate_mouse_down(start, MouseButton::Left, m);
        cx.simulate_mouse_move(status, MouseButton::Left, m);
        let shown_end = selection(&viewer, &mut cx).unwrap().end;
        for _ in 0..5 {
            tick(&mut cx);
        }
        assert!(viewer.read_with(&cx, |v, _| v.top()) > 0, "scrolled");
        let sel = selection(&viewer, &mut cx).unwrap();
        assert_eq!(sel.start, 0);
        assert!(sel.end > shown_end, "{sel:?} past {shown_end}");
        cx.simulate_mouse_up(status, MouseButton::Left, m);
        let top = viewer.read_with(&cx, |v, _| v.top());
        tick(&mut cx);
        tick(&mut cx);
        assert_eq!(
            viewer.read_with(&cx, |v, _| v.top()),
            top,
            "stops on release"
        );
    }

    #[gpui_kit::test]
    fn dragging_past_the_right_edge_scrolls_sideways_without_wrap(cx: &mut TestAppContext) {
        let long = format!("{}\n", "0123456789".repeat(100));
        let (_tmp, viewer, mut cx) = view(long.as_bytes(), cx);
        let m = Modifiers::default();
        let track = bounds_of(&mut cx, "viewer-scrollbar");
        let start = at(&viewer, 0, 0.1, &mut cx);
        cx.simulate_mouse_down(start, MouseButton::Left, m);
        let right = point(track.origin.x + px(1.0), start.y);
        cx.simulate_mouse_move(right, MouseButton::Left, m);
        tick(&mut cx);
        tick(&mut cx);
        assert!(viewer.read_with(&cx, |v, _| v.h_offset()) > 0);
        cx.simulate_mouse_up(right, MouseButton::Left, m);
    }

    #[gpui_kit::test]
    fn wrap_mode_never_scrolls_sideways(cx: &mut TestAppContext) {
        let long = format!("{}\n", "0123456789".repeat(100));
        let (_tmp, viewer, mut cx) = view(long.as_bytes(), cx);
        cx.simulate_keystrokes("w");
        let m = Modifiers::default();
        let track = bounds_of(&mut cx, "viewer-scrollbar");
        let start = at(&viewer, 0, 0.1, &mut cx);
        cx.simulate_mouse_down(start, MouseButton::Left, m);
        let right = point(track.origin.x + px(1.0), start.y);
        cx.simulate_mouse_move(right, MouseButton::Left, m);
        tick(&mut cx);
        assert_eq!(viewer.read_with(&cx, |v, _| v.h_offset()), 0);
        cx.simulate_mouse_up(right, MouseButton::Left, m);
    }

    #[gpui_kit::test]
    fn a_release_below_the_window_stops_auto_scroll(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        let m = Modifiers::default();
        let start = at(&viewer, 0, 0.1, &mut cx);
        let status = bounds_of(&mut cx, "viewer-status");
        cx.simulate_mouse_down(start, MouseButton::Left, m);
        cx.simulate_mouse_move(status.center(), MouseButton::Left, m);
        tick(&mut cx);
        let outside = point(status.center().x, status.bottom() + px(100.0));
        cx.simulate_mouse_up(outside, MouseButton::Left, m);
        cx.run_until_parked();
        let top = viewer.read_with(&cx, |v, _| v.top());
        let sel = selection(&viewer, &mut cx);
        tick(&mut cx);
        tick(&mut cx);
        assert_eq!(viewer.read_with(&cx, |v, _| v.top()), top, "stopped");
        assert_eq!(selection(&viewer, &mut cx), sel);
    }

    #[gpui_kit::test]
    fn further_below_the_window_scrolls_faster(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        let m = Modifiers::default();
        let start = at(&viewer, 0, 0.1, &mut cx);
        let status = bounds_of(&mut cx, "viewer-status");
        cx.simulate_mouse_down(start, MouseButton::Left, m);
        let far = point(status.center().x, status.bottom() + px(10.0 * LINE_HEIGHT));
        cx.simulate_mouse_move(far, MouseButton::Left, m);
        tick(&mut cx);
        // "line N": the top row after one tick is well past line 3.
        let top_row = shown(&viewer, &mut cx)[0].clone();
        let n: usize = top_row["line ".len()..].parse().unwrap();
        assert!(n > 5, "one tick scrolled to {top_row}");
        cx.simulate_mouse_up(far, MouseButton::Left, m);
    }

    #[gpui_kit::test]
    fn a_drag_selects_under_the_mouse_when_zoomed(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"line 1\nline 2\nline 3\n", cx);
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cx.run_until_parked();
        // `at` places the mouse by the drawn row and the measured character
        // width, so a hit test that ignores the zoom picks other bytes.
        let (from, to) = (at(&viewer, 0, 5.2, &mut cx), at(&viewer, 1, 4.8, &mut cx));
        drag(from, to, &mut cx);
        assert_eq!(selection(&viewer, &mut cx), Some(5..12));
    }

    #[gpui_kit::test]
    fn a_click_hits_the_last_row_at_every_zoom(cx: &mut TestAppContext) {
        // gpui draws a row at whole device pixels: a hit test with the
        // unrounded height drifts, row by row, off the row under the mouse.
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        cx.simulate_resize(gpui_kit::size(px(900.0), px(1400.0)));
        for _ in 0..6 {
            cx.simulate_keystrokes("ctrl--");
        }
        for level in 10..=32 {
            cx.run_until_parked();
            let zoom = cx.update(|_, cx| crate::zoom::Zoom::get(cx).viewer);
            assert_eq!(zoom, level as f32);
            let last = viewer.read_with(&cx, |v, _| v.screen_rows()) - 1;
            let p = at(&viewer, last, 0.1, &mut cx);
            // A double click: the row's first word.
            clicks(p, 2, false, &mut cx);
            let start = viewer.read_with(&cx, |v, _| v.drawn[last].start);
            let hit = selection(&viewer, &mut cx).map(|word| word.start);
            assert_eq!(hit, Some(start), "row {last} at {level} px");
            cx.simulate_keystrokes("ctrl-=");
        }
    }
}

mod zoom {
    use super::*;

    #[gpui_kit::test]
    fn ctrl_equals_zooms_the_viewer_only(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        let rows = viewer.read_with(&cx, |v, _| v.screen_rows());
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cx.run_until_parked();
        let zoomed = viewer.read_with(&cx, |v, _| v.screen_rows());
        assert!(zoomed < rows, "{zoomed} rows at 24 px, {rows} at 16 px");
        let zoom = cx.update(|_, cx| crate::zoom::Zoom::get(cx));
        assert_eq!((zoom.ui, zoom.viewer), (16.0, 24.0));
        let row = bounds_of(&mut cx, "viewer-row-0");
        assert_eq!(row.size.height, px(LINE_HEIGHT * 1.5), "rows drawn zoomed");
        cx.simulate_keystrokes("ctrl-- ctrl-0");
        cx.run_until_parked();
        assert_eq!(viewer.read_with(&cx, |v, _| v.screen_rows()), rows);
        assert_eq!(cx.update(|_, cx| crate::zoom::Zoom::get(cx).viewer), 16.0);
    }

    #[gpui_kit::test]
    fn keypad_plus_and_minus_zoom_the_viewer(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut cx) = view(&numbered(10), cx);
        cx.simulate_keystrokes("ctrl-add ctrl-add ctrl-subtract");
        cx.run_until_parked();
        let zoom = cx.update(|_, cx| crate::zoom::Zoom::get(cx));
        assert_eq!((zoom.ui, zoom.viewer), (16.0, 17.0));
    }

    #[gpui_kit::test]
    fn a_second_viewer_follows_the_level(cx: &mut TestAppContext) {
        let (tmp, first, mut cx) = view(&numbered(1000), cx);
        let rows = first.read_with(&cx, |v, _| v.screen_rows());
        cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-= ctrl-=");
        cx.run_until_parked();
        let path = tmp.path().join("file.txt");
        cx.update(|_, cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let second = viewer_in(window, &mut cx).unwrap();
        let second_cx = VisualTestContext::from_window(window, &cx);
        second_cx.run_until_parked();
        let (a, b) = (
            first.read_with(&cx, |v, _| v.screen_rows()),
            second.read_with(&second_cx, |v, _| v.screen_rows()),
        );
        assert_eq!(a, b);
        assert!(a < rows, "zoomed: {a} rows, {rows} at 16 px");
    }

    #[gpui_kit::test]
    fn the_find_dialog_follows_the_ui_level(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut cx) = view(&numbered(10), cx);
        let find_dialog = |cx: &mut VisualTestContext| {
            cx.simulate_keystrokes("ctrl-f");
            let sizes = (
                bounds_of(cx, "dialog-0").size.width,
                bounds_of(cx, "prompt-field").size.height,
            );
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            sizes
        };
        let base = find_dialog(&mut cx);
        cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-= ctrl-=");
        cx.run_until_parked();
        let size =
            cx.update(|_, cx| f32::from(gpui_kit::component::ActiveTheme::theme(cx).font_size));
        assert_eq!(size, 16.0, "dialogs use the UI level, not the viewer's");
        assert_eq!(
            find_dialog(&mut cx),
            base,
            "the viewer level leaves it alone"
        );
        // 20 px: 650 px wide still fits the 800 px window.
        cx.update(|_, cx| crate::zoom::change_ui(4.0, cx));
        cx.run_until_parked();
        let (width, field) = find_dialog(&mut cx);
        assert_eq!(width, base.0 * 1.25, "the UI level sizes it");
        assert_eq!(field, base.1 * 1.25);
    }
}

mod edit {
    use super::*;
    use gpui_kit::component::WindowExt;

    fn set_editor(editor: &str, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            cx.set_global(crate::config_state::CurrentConfig {
                config: yagni_commander_core::Config {
                    editor: Some(editor.to_owned()),
                    ..Default::default()
                },
                ..Default::default()
            })
        });
    }

    fn dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    /// An editor command that writes the path it was given to `out`.
    fn recording_editor(out: &std::path::Path) -> String {
        format!("sh -c 'printf %s \"$0\" > \"{}\"'", out.display())
    }

    fn wait_for(out: &std::path::Path) -> String {
        for _ in 0..500 {
            if let Ok(text) = std::fs::read_to_string(out)
                && !text.is_empty()
            {
                return text;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the editor never ran");
    }

    #[gpui_kit::test]
    fn f4_opens_the_viewed_file_in_the_editor(cx: &mut TestAppContext) {
        let (tmp, viewer, mut cx) = view(b"text\n", cx);
        let out = tmp.path().join("out");
        set_editor(&recording_editor(&out), &mut cx);
        cx.simulate_keystrokes("f4");
        let path = tmp.path().join("file.txt");
        assert_eq!(wait_for(&out), path.display().to_string());
        assert!(!dialog_open(&mut cx));
        assert!(viewer.read_with(&cx, |_, _| true), "the viewer stays open");
    }

    #[gpui_kit::test]
    fn f4_without_an_editor_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut cx) = view(b"text\n", cx);
        cx.simulate_keystrokes("f4");
        assert!(dialog_open(&mut cx));
    }

    #[gpui_kit::test]
    fn f4_on_an_archive_entry_is_refused(cx: &mut TestAppContext) {
        setup(cx);
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("entry.txt");
        std::fs::write(&path, b"text\n").unwrap();
        let out = temp.path().join("out");
        cx.update(|cx| {
            open(
                path.clone(),
                &path,
                main_bounds(),
                Some(temp),
                None,
                None,
                cx,
            )
        })
        .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let mut cx = VisualTestContext::from_window(window, cx);
        set_editor(&recording_editor(&out), &mut cx);
        cx.simulate_keystrokes("f4");
        assert!(dialog_open(&mut cx), "a box says why");
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!out.exists(), "the private copy is never edited");
    }
}

#[gpui_kit::test]
fn viewer_windows_follow_a_theme_switch(cx: &mut TestAppContext) {
    let (_tmp, _viewer, mut cx) = view(&numbered(10), cx);
    cx.update(|_, cx| crate::theme::switch_theme(Theme::named(Some("classic")).0, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("viewer-status").is_some(), "redrawn");
    assert_eq!(cx.update(|_, cx| Theme::get(cx).name.clone()), "Classic");
}

#[gpui_kit::test]
fn the_find_dialog_goes_field_options_buttons(cx: &mut TestAppContext) {
    use crate::file_manager::tests::tab_order::{assert_focus, assert_order};
    let (_tmp, _viewer, mut cx) = view(&numbered(10), cx);
    cx.update(|window, _| window.activate_window());
    cx.simulate_keystrokes("ctrl-f");
    assert_focus(&mut cx, "Input", &[]);
    let order = [
        "FindOption",
        "FindOption",
        "FindOption",
        "button:Find",
        "button:Cancel",
        "Input",
    ];
    assert_order(&mut cx, "tab", &order, &[]);
    let back = [
        "button:Cancel",
        "button:Find",
        "FindOption",
        "FindOption",
        "FindOption",
        "Input",
    ];
    assert_order(&mut cx, "shift-tab", &back, &[]);
}

mod markdown_mode {
    use super::*;
    use crate::viewer_view::search::LastSearch;
    use gpui_kit::component::WindowExt;
    use yagni_commander_core::find::text::Text;

    /// Lets the parse land and the list lay out its blocks.
    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        cx.run_until_parked();
    }

    fn rendered(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> Option<String> {
        settle(cx);
        viewer.read_with(cx, |v, cx| v.markdown().map(|m| m.rendered(cx)))
    }

    fn status(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> String {
        settle(cx);
        viewer.update(cx, |v, cx| v.status_text(cx))
    }

    #[gpui_kit::test]
    fn a_reload_shows_the_new_text_at_the_same_place(cx: &mut TestAppContext) {
        let text: String = (1..=200).map(|n| format!("Paragraph {n}\n\n")).collect();
        let (_tmp, viewer, mut vcx) = view_named("long.md", text.as_bytes(), None, cx);
        settle(&mut vcx);
        vcx.simulate_keystrokes("pagedown pagedown");
        settle(&mut vcx);
        let top = viewer.read_with(&vcx, |v, cx| v.markdown().unwrap().top(cx));
        assert!(top.item_ix > 0);

        // One paragraph more: another block count, which resets the list.
        let path = viewer.read_with(&vcx, |v, _| v.path.clone());
        std::fs::write(&path, format!("{text}Added\n\nAnother\n")).unwrap();
        vcx.simulate_keystrokes("ctrl-r");
        settle(&mut vcx);
        for _ in 0..3 {
            vcx.executor()
                .advance_clock(std::time::Duration::from_millis(10));
            settle(&mut vcx);
        }
        assert!(rendered(&viewer, &mut vcx).unwrap().contains("Added"));
        let now = viewer.read_with(&vcx, |v, cx| v.markdown().unwrap().top(cx));
        assert_eq!(now.item_ix, top.item_ix);
    }

    /// Lets a mode change's scroll land: it waits for the blocks, then for
    /// the top block's height.
    fn land(cx: &mut VisualTestContext) {
        settle(cx);
        for _ in 0..5 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(10));
            settle(cx);
        }
    }

    fn markdown_top(
        viewer: &Entity<ViewerView>,
        cx: &mut VisualTestContext,
    ) -> gpui_kit::ListOffset {
        viewer.read_with(cx, |v, cx| v.markdown().unwrap().top(cx))
    }

    /// The number in the top row's `<word> <n>`, or the next row's when
    /// the top one is blank.
    fn top_number(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> usize {
        let rows = shown(viewer, cx);
        let row = rows.iter().find(|r| !r.trim().is_empty()).unwrap();
        row.split_whitespace().last().unwrap().parse().unwrap()
    }

    /// Places are found by block index, so our blocks must be the view's:
    /// fails if a gpui-base upgrade lists blocks another way.
    #[gpui_kit::test]
    fn our_blocks_are_the_blocks_the_view_lists(cx: &mut TestAppContext) {
        let text = "\
---
title: not front matter, a rule and a heading
---

# Heading

Setext heading
==============

A paragraph with *emphasis*, `code`, $x^2$, a [link](https://x) and a
remote ![image](https://example.com/x.png), which becomes its alt text,
and a footnote[^1].

- a list
  - nested
- [ ] a task

1. ordered
2. list

> a quote
> > nested

```rust
fn code() {}
```

    indented code

| a | b |
|---|---|
| 1 | 2 |

<div>
an HTML block
</div>

***

$$
math
$$

[ref]: https://x
[^1]: The footnote.

Last paragraph.
";
        let (_tmp, viewer, mut vcx) = view_named("blocks.md", text.as_bytes(), None, cx);
        settle(&mut vcx);
        let (ours, listed) = viewer.read_with(&vcx, |v, cx| v.markdown().unwrap().block_counts(cx));
        assert!(listed > 15, "{listed} blocks listed");
        assert_eq!(ours, listed);
    }

    #[gpui_kit::test]
    fn switching_modes_keeps_the_place(cx: &mut TestAppContext) {
        let text: String = (1..=200).map(|n| format!("Paragraph {n}\n\n")).collect();
        let (_tmp, viewer, mut vcx) = view_named("long.md", text.as_bytes(), None, cx);
        land(&mut vcx);
        vcx.simulate_keystrokes("pagedown pagedown");
        settle(&mut vcx);
        let top = markdown_top(&viewer, &mut vcx).item_ix;
        assert!(top > 0);

        vcx.simulate_keystrokes("t");
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_none()));
        let paragraph = top_number(&viewer, &mut vcx);
        assert!(
            paragraph == top + 1 || paragraph == top + 2,
            "block {top} on top in Markdown, paragraph {paragraph} in text"
        );

        vcx.simulate_keystrokes("pagedown pagedown pagedown");
        let paragraph = top_number(&viewer, &mut vcx);
        vcx.simulate_keystrokes("m");
        land(&mut vcx);
        let top = markdown_top(&viewer, &mut vcx).item_ix;
        assert!(
            top + 1 == paragraph || top + 2 == paragraph,
            "paragraph {paragraph} on top in text, block {top} in Markdown"
        );

        // Source mode, like text mode.
        vcx.simulate_keystrokes("s");
        settle(&mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.source.is_some()));
        let paragraph = top_number(&viewer, &mut vcx);
        assert!(paragraph == top + 1 || paragraph == top + 2);
    }

    #[gpui_kit::test]
    fn the_place_inside_a_long_block_is_kept(cx: &mut TestAppContext) {
        let lines: String = (1..=300).map(|n| format!("line {n}\n")).collect();
        let text = format!("# Code\n\n```\n{lines}```\n\nAfter\n");
        let (_tmp, viewer, mut vcx) = view_named("code.md", text.as_bytes(), None, cx);
        land(&mut vcx);
        vcx.simulate_keystrokes("t");
        for _ in 0..5 {
            vcx.simulate_keystrokes("pagedown");
        }
        let line = top_number(&viewer, &mut vcx);
        assert!(line > 100, "line {line}");

        vcx.simulate_keystrokes("m");
        land(&mut vcx);
        let top = markdown_top(&viewer, &mut vcx);
        assert_eq!(top.item_ix, 1, "the code block");
        assert!(top.offset_in_item > px(0.0), "scrolled into it");

        vcx.simulate_keystrokes("t");
        let back = top_number(&viewer, &mut vcx);
        assert!(back.abs_diff(line) <= 10, "line {line}, then line {back}");
    }

    #[gpui_kit::test]
    fn a_reload_past_the_limits_falls_back_to_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("doc.md", b"# Title\n", None, cx);
        settle(&mut vcx);
        let path = viewer.read_with(&vcx, |v, _| v.path.clone());
        std::fs::write(&path, vec![b'a'; super::super::markdown::CAP as usize + 1]).unwrap();
        vcx.simulate_keystrokes("ctrl-r");
        settle(&mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_none()));
        assert!(dialog_open(&mut vcx));
    }

    fn dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    fn copied(cx: &mut VisualTestContext) -> Option<String> {
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()))
    }

    /// Paragraphs `para 1` to `para n`, far taller than the window.
    fn paragraphs(n: usize) -> Vec<u8> {
        (1..=n)
            .map(|i| format!("para {i} with **bold**\n\n"))
            .collect::<String>()
            .into_bytes()
    }

    #[gpui_kit::test]
    fn m_shows_the_file_as_markdown_and_back(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"# Title\n\nSome **bold** text\n", cx);
        assert!(rendered(&viewer, &mut cx).is_none(), "never the start mode");
        cx.simulate_keystrokes("m");
        let text = rendered(&viewer, &mut cx).expect("markdown mode");
        assert!(text.contains("Title"), "{text:?}");
        assert!(text.contains("Some bold text"), "{text:?}");
        assert!(!text.contains('*') && !text.contains('#'), "{text:?}");
        cx.simulate_keystrokes("m");
        assert!(rendered(&viewer, &mut cx).is_some(), "M again does nothing");
        cx.simulate_keystrokes("t");
        assert!(rendered(&viewer, &mut cx).is_none());
        assert_eq!(shown(&viewer, &mut cx)[0], "# Title");
    }

    /// A viewer on a file named `name` holding `bytes`, opened as F3 does.
    fn view_named(
        name: &str,
        bytes: &[u8],
        search: Option<Text>,
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, search, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        (tmp, viewer, VisualTestContext::from_window(window, cx))
    }

    #[gpui_kit::test]
    fn a_md_file_opens_as_markdown(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("README.md", b"# Title\n", None, cx);
        assert_eq!(rendered(&viewer, &mut vcx).as_deref(), Some("Title\n"));
        vcx.simulate_keystrokes("t");
        assert_eq!(shown(&viewer, &mut vcx)[0], "# Title");
    }

    #[gpui_kit::test]
    fn a_md_file_over_the_cap_opens_as_text_without_a_box(cx: &mut TestAppContext) {
        let long = vec![b'a'; super::super::markdown::PARAGRAPH_CAP as usize + 1];
        let (_tmp, viewer, mut vcx) = view_named("long.markdown", &long, None, cx);
        assert!(rendered(&viewer, &mut vcx).is_none());
        assert!(!dialog_open(&mut vcx));
    }

    #[gpui_kit::test]
    fn a_md_file_opened_for_a_search_opens_as_text(cx: &mut TestAppContext) {
        let text = Text {
            pattern: "Title".into(),
            ..Text::default()
        };
        let (_tmp, viewer, mut vcx) = view_named("README.md", b"# Title\n", Some(text), cx);
        assert!(rendered(&viewer, &mut vcx).is_none());
    }

    #[gpui_kit::test]
    fn a_file_over_the_cap_is_refused(cx: &mut TestAppContext) {
        let big = vec![b'a'; super::super::markdown::CAP as usize + 1];
        let (_tmp, viewer, mut cx) = view(&big, cx);
        cx.simulate_keystrokes("m");
        cx.run_until_parked();
        assert!(dialog_open(&mut cx));
        assert!(viewer.read_with(&cx, |v, _| v.markdown().is_none()));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(&mut cx));
    }

    #[gpui_kit::test]
    fn a_paragraph_over_the_cap_is_refused(cx: &mut TestAppContext) {
        let long = vec![b'a'; super::super::markdown::PARAGRAPH_CAP as usize + 1];
        let (_tmp, viewer, mut cx) = view(&long, cx);
        cx.simulate_keystrokes("m");
        cx.run_until_parked();
        assert!(dialog_open(&mut cx));
        assert!(viewer.read_with(&cx, |v, _| v.markdown().is_none()));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(&mut cx));
        assert!(
            shown(&viewer, &mut cx)[0].starts_with("aaa"),
            "the text view stays"
        );
    }

    #[gpui_kit::test]
    fn local_images_load_and_the_rest_show_their_alt_text(cx: &mut TestAppContext) {
        let source = "![local pic](pic.png) ![remote badge](https://x/b.svg) \
                      ![missing pic](gone.png) <img src=\"pic.png\" alt=\"tag pic\">\n";
        let (tmp, viewer, mut cx) = view(source.as_bytes(), cx);
        std::fs::write(tmp.path().join("pic.png"), b"png").unwrap();
        cx.simulate_keystrokes("m");
        let text = rendered(&viewer, &mut cx).unwrap();
        assert!(text.contains("remote badge"), "{text:?}");
        assert!(text.contains("missing pic"), "{text:?}");
        assert!(!text.contains("https"), "{text:?}");
        let images = viewer.read_with(&cx, |v, _| v.markdown().unwrap().image_files());
        assert_eq!(
            images,
            vec![("pic.png".to_owned(), tmp.path().join("pic.png"))]
        );
    }

    #[gpui_kit::test]
    fn invalid_utf8_is_shown_as_replacement_characters(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"a\xffb\n", cx);
        cx.simulate_keystrokes("m");
        assert_eq!(rendered(&viewer, &mut cx).unwrap().trim(), "a\u{fffd}b");
    }

    #[gpui_kit::test]
    fn w_and_left_right_do_nothing_and_t_h_leave(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"# Title\n", cx);
        cx.simulate_keystrokes("h m");
        assert!(rendered(&viewer, &mut cx).is_some());
        cx.simulate_keystrokes("w right");
        let state = |cx: &mut VisualTestContext| {
            viewer.read_with(cx, |v, _| (v.hex(), v.wraps(), v.h_offset()))
        };
        assert_eq!(state(&mut cx), (true, false, 0));
        assert!(rendered(&viewer, &mut cx).is_some());
        cx.simulate_keystrokes("t");
        assert!(rendered(&viewer, &mut cx).is_none());
        assert_eq!(state(&mut cx), (false, false, 0), "text, from hex below");
        cx.simulate_keystrokes("m h");
        assert!(rendered(&viewer, &mut cx).is_none());
        assert!(viewer.read_with(&cx, |v, _| v.hex()), "straight to hex");
    }

    #[gpui_kit::test]
    fn keys_scroll_and_the_status_line_follows(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&paragraphs(300), cx);
        cx.simulate_keystrokes("m");
        let start = status(&viewer, &mut cx);
        assert!(
            start.starts_with("file.txt · ") && start.ends_with(" · markdown · 0%"),
            "{start}"
        );
        let percent = |cx: &mut VisualTestContext| {
            settle(cx);
            viewer.read_with(cx, |v, cx| v.markdown().unwrap().percent(cx))
        };
        cx.simulate_keystrokes("down");
        let line = percent(&mut cx);
        cx.simulate_keystrokes("pagedown");
        let page = percent(&mut cx);
        assert!(page > line, "{line} then {page}");
        cx.simulate_keystrokes("up pageup");
        assert_eq!(percent(&mut cx), 0);
        cx.simulate_keystrokes("end");
        assert_eq!(percent(&mut cx), 100);
        assert!(status(&viewer, &mut cx).ends_with("markdown · 100%"));
        cx.simulate_keystrokes("home");
        assert_eq!(percent(&mut cx), 0);
        // The text mode below didn't move.
        assert_eq!(viewer.read_with(&cx, |v, _| v.top()), 0);
    }

    #[gpui_kit::test]
    fn a_short_file_is_all_shown(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"one line\n", cx);
        cx.simulate_keystrokes("m");
        assert!(status(&viewer, &mut cx).ends_with("markdown · 100%"));
    }

    #[gpui_kit::test]
    fn ctrl_a_ctrl_c_copies_the_text_as_shown(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut cx) = view(b"# Title\n\n- **one**\n- two\n", cx);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".into()));
        cx.simulate_keystrokes("m");
        settle(&mut cx);
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(
            copied(&mut cx).as_deref(),
            Some("before"),
            "nothing selected"
        );
        cx.simulate_keystrokes("ctrl-a ctrl-c");
        let text = copied(&mut cx).unwrap();
        assert!(text.contains("Title") && text.contains("one") && text.contains("two"));
        assert!(!text.contains("**") && !text.contains('#'), "{text:?}");
    }

    /// Ctrl-F, `text` typed over the prefill, Enter.
    fn find(text: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
        settle(cx);
    }

    fn current(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> Option<String> {
        settle(cx);
        viewer.read_with(cx, |v, cx| {
            let markdown = v.markdown()?;
            let text = markdown.rendered(cx);
            Some(text[markdown.current.clone()?].to_owned())
        })
    }

    /// The paragraph holding the current match.
    fn current_para(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> usize {
        settle(cx);
        viewer.read_with(cx, |v, cx| {
            let markdown = v.markdown().unwrap();
            let text = markdown.rendered(cx);
            let start = markdown.current.clone().unwrap().start;
            let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
            let line = text[line_start..].lines().next().unwrap();
            line.split(' ').nth(1).unwrap().parse().unwrap()
        })
    }

    #[gpui_kit::test]
    fn f3_and_shift_f3_walk_the_matches_in_the_shown_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&paragraphs(300), cx);
        cx.simulate_keystrokes("m");
        settle(&mut cx);
        find("with bold", &mut cx);
        assert!(!dialog_open(&mut cx));
        assert_eq!(current(&viewer, &mut cx).as_deref(), Some("with bold"));
        assert_eq!(current_para(&viewer, &mut cx), 1);
        cx.simulate_keystrokes("f3 f3");
        assert_eq!(current_para(&viewer, &mut cx), 3);
        cx.simulate_keystrokes("shift-f3");
        assert_eq!(current_para(&viewer, &mut cx), 2);
        // The match is scrolled to.
        cx.simulate_keystrokes("end");
        find("para 150 ", &mut cx);
        assert_eq!(current_para(&viewer, &mut cx), 150);
        let percent = viewer.read_with(&cx, |v, cx| v.markdown().unwrap().percent(cx));
        assert!((20..80).contains(&percent), "{percent}");
        // A new search starts at the top, whatever is on screen.
        find("para 2 ", &mut cx);
        assert_eq!(current_para(&viewer, &mut cx), 2);
        assert_eq!(
            cx.update(|_, cx| cx.global::<LastSearch>().0.pattern.clone()),
            "para 2 "
        );
    }

    #[gpui_kit::test]
    fn without_a_match_f3_starts_at_the_top_and_shift_f3_at_the_end(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&paragraphs(5), cx);
        cx.update(|_, cx| {
            cx.set_global(LastSearch(Text {
                pattern: "para".into(),
                ..Default::default()
            }))
        });
        cx.simulate_keystrokes("m");
        settle(&mut cx);
        find("", &mut cx); // keeps the last search's "para"
        assert_eq!(current_para(&viewer, &mut cx), 1);
        // Back to text and in again: a new view, no current match.
        cx.simulate_keystrokes("t m");
        settle(&mut cx);
        cx.simulate_keystrokes("shift-f3");
        assert_eq!(current_para(&viewer, &mut cx), 5);
    }

    #[gpui_kit::test]
    fn no_match_shows_a_box_and_keeps_the_current_one(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&paragraphs(3), cx);
        cx.simulate_keystrokes("m");
        settle(&mut cx);
        find("para 3", &mut cx);
        cx.simulate_keystrokes("f3");
        cx.run_until_parked();
        assert!(dialog_open(&mut cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(&mut cx));
        assert_eq!(current_para(&viewer, &mut cx), 3);
        // Markdown marks aren't in the shown text.
        find("**", &mut cx);
        assert!(dialog_open(&mut cx));
    }

    #[gpui_kit::test]
    fn text_and_markdown_keep_their_own_match(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&paragraphs(5), cx);
        find("para 4", &mut cx);
        for _ in 0..400 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
            if !viewer.read_with(&cx, |v, _| v.searching()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let in_text = viewer.read_with(&cx, |v, _| v.current_match());
        assert!(in_text.is_some());
        cx.simulate_keystrokes("m f3");
        assert_eq!(current_para(&viewer, &mut cx), 4, "the query carries over");
        cx.simulate_keystrokes("t");
        assert_eq!(viewer.read_with(&cx, |v, _| v.current_match()), in_text);
    }

    #[gpui_kit::test]
    fn ctrl_f_starts_with_a_one_line_selection(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"word\n", cx);
        cx.simulate_keystrokes("m");
        settle(&mut cx);
        let prefill = |cx: &mut VisualTestContext| {
            viewer.read_with(cx, |v, cx| v.markdown().unwrap().prefill(cx))
        };
        assert_eq!(prefill(&mut cx), None, "nothing selected");
        cx.simulate_keystrokes("ctrl-a");
        assert_eq!(prefill(&mut cx).as_deref(), Some("word"));
        // Not the match last found.
        find("word", &mut cx);
        cx.simulate_keystrokes("ctrl-a");
        assert_eq!(prefill(&mut cx), None);
    }

    #[gpui_kit::test]
    fn ctrl_f_ignores_a_selection_of_two_lines(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"one\n\ntwo\n", cx);
        cx.simulate_keystrokes("m");
        settle(&mut cx);
        cx.simulate_keystrokes("ctrl-a");
        let two_lines = viewer.read_with(&cx, |v, cx| v.markdown().unwrap().prefill(cx));
        assert_eq!(two_lines, None);
    }

    #[gpui_kit::test]
    fn escape_still_closes_the_viewer(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut vcx) = view(b"# Title\n", cx);
        vcx.simulate_keystrokes("m");
        settle(&mut vcx);
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(cx.windows().is_empty());
    }
}

mod help {
    use super::*;
    use crate::viewer_view::help::{COLUMNS, Modes, Needs, key_label};

    fn click(selector: &'static str, cx: &mut VisualTestContext) {
        let at = bounds_of(cx, selector).center();
        cx.simulate_click(at, gpui_kit::Modifiers::default());
        cx.run_until_parked();
    }

    fn shows(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        let state = viewer.read_with(cx, |v, _| v.shows_help());
        assert_eq!(state, cx.debug_bounds("viewer-help").is_some(), "drawn");
        state
    }

    #[gpui_kit::test]
    fn question_mark_toggles_the_keys(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view(&numbered(100), cx);
        assert!(!shows(&viewer, &mut vcx));
        vcx.simulate_keystrokes("?");
        assert!(shows(&viewer, &mut vcx));
        vcx.simulate_keystrokes("?");
        assert!(!shows(&viewer, &mut vcx));
    }

    #[gpui_kit::test]
    fn escape_closes_the_keys_before_the_window(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view(&numbered(100), cx);
        vcx.simulate_keystrokes("? escape");
        assert!(!shows(&viewer, &mut vcx));
        assert_eq!(cx.windows().len(), 1, "the viewer stays");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn keys_work_while_the_keys_show(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view(&numbered(100), cx);
        vcx.simulate_keystrokes("? down h");
        assert!(shows(&viewer, &mut vcx));
        assert!(viewer.read_with(&vcx, |v, _| v.hex()));
        assert_eq!(
            viewer.read_with(&vcx, |v, _| v.top()),
            0,
            "hex row of line 2"
        );
    }

    #[gpui_kit::test]
    fn question_mark_in_the_find_field_is_typed(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view(&numbered(100), cx);
        vcx.simulate_keystrokes("ctrl-f");
        vcx.run_until_parked();
        vcx.simulate_keystrokes("?");
        assert!(!shows(&viewer, &mut vcx), "the field took it");
        assert!(search::dialog_open(&mut vcx));
    }

    #[gpui_kit::test]
    fn the_status_button_toggles_and_a_click_closes(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view(&numbered(100), cx);
        click("viewer-help-button", &mut vcx);
        assert!(shows(&viewer, &mut vcx));
        click("viewer-help-button", &mut vcx);
        assert!(!shows(&viewer, &mut vcx));
        click("viewer-help-button", &mut vcx);
        click("viewer-help", &mut vcx);
        assert!(
            !shows(&viewer, &mut vcx),
            "a click on the overlay closes it"
        );
        assert_eq!(
            viewer.read_with(&vcx, |v, _| v.selection_range()),
            None,
            "and selects nothing"
        );
    }

    #[gpui_kit::test]
    fn the_button_stays_beside_a_long_status(cx: &mut TestAppContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("n".repeat(200));
        std::fs::write(&path, b"x\n").unwrap();
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let mut vcx = VisualTestContext::from_window(window, cx);
        let status = bounds_of(&mut vcx, "viewer-status");
        let button = bounds_of(&mut vcx, "viewer-help-button");
        assert!(button.right() <= status.right(), "{button:?} in {status:?}");
    }

    /// Every key listed is bound in the viewer, and every viewer action has
    /// a listed key, so the list can't drift from the keymap.
    #[gpui_kit::test]
    fn the_list_matches_the_keymap(cx: &mut TestAppContext) {
        setup(cx);
        let listed: Vec<&str> = COLUMNS
            .iter()
            .flat_map(|groups| groups.iter())
            .flat_map(|(_, entries)| entries.iter())
            .flat_map(|e| e.keys.iter().copied())
            .collect();
        cx.update(|cx| {
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let viewer: Vec<_> = keymap
                .bindings()
                .filter(|b| {
                    b.predicate()
                        .is_some_and(|p| p.to_string() == crate::actions::VIEWER_CONTEXT)
                })
                .collect();
            let bound = |key: &str| {
                viewer
                    .iter()
                    .filter(|b| matches!(b.keystrokes(), [k] if k.inner().unparse(gpui_kit::OperatingSystem::Mac) == key))
                    .map(|b| b.action().name())
                    .next()
            };
            let mut covered = Vec::new();
            for key in &listed {
                let action = bound(key).unwrap_or_else(|| panic!("{key} is not bound"));
                covered.push(action);
            }
            for name in cx.all_action_names() {
                if name.starts_with("viewer::") {
                    assert!(covered.contains(name), "{name} is not listed");
                }
            }
        });
    }

    #[test]
    fn keys_read_like_the_menus() {
        assert_eq!(key_label("ctrl-f"), "Ctrl-F");
        assert_eq!(key_label("shift-f3"), "Shift-F3");
        assert_eq!(key_label("ctrl--"), "Ctrl--");
        assert_eq!(key_label("ctrl-="), "Ctrl-=");
        assert_eq!(key_label("ctrl-insert"), "Ctrl-Ins");
        assert_eq!(key_label("pagedown"), "PageDown");
        assert_eq!(key_label("escape"), "Esc");
        assert_eq!(key_label("w"), "W");
        assert_eq!(key_label("?"), "?");
        assert_eq!(key_label("up"), "Up");
    }

    #[test]
    fn keys_that_do_nothing_now_are_dimmed() {
        let text = Modes::default();
        let no_wrap = Modes {
            sideways: true,
            ..text
        };
        let hex = Modes {
            hex: true,
            sideways: true,
            ..text
        };
        let markdown = Modes {
            markdown: true,
            ..text
        };
        let archive = Modes {
            archive: true,
            ..text
        };
        assert!(!Needs::Sideways.met(text));
        assert!(Needs::Sideways.met(no_wrap) && Needs::Sideways.met(hex));
        assert!(!Needs::Sideways.met(Modes {
            sideways: true,
            ..markdown
        }));
        assert!(Needs::Text.met(text) && !Needs::Text.met(hex) && !Needs::Text.met(markdown));
        let source = Modes {
            source: true,
            ..text
        };
        assert!(Needs::PlainText.met(text) && !Needs::PlainText.met(hex));
        assert!(Needs::Text.met(source) && !Needs::PlainText.met(source));
        assert!(Needs::NotMarkdown.met(hex) && !Needs::NotMarkdown.met(markdown));
        assert!(!Needs::NotText.met(text) && Needs::NotText.met(hex));
        assert!(Needs::NotText.met(markdown));
        assert!(Needs::NotHex.met(text) && !Needs::NotHex.met(hex));
        let markdown_over_hex = Modes {
            markdown: true,
            ..hex
        };
        assert!(Needs::NotHex.met(markdown_over_hex), "H leaves Markdown");
        assert!(Needs::File.met(text) && !Needs::File.met(archive));
        assert!(Needs::Always.met(markdown));
        let image = Modes {
            image: true,
            sideways: true,
            ..text
        };
        assert!(!Needs::NotImage.met(image) && Needs::NotImage.met(text));
        assert!(!Needs::Sideways.met(image) && !Needs::Text.met(image));
        assert!(Needs::NotText.met(image) && Needs::NotHex.met(image));
        assert!(Needs::NotMarkdown.met(image));
        let image_over_hex = Modes { hex: true, ..image };
        assert!(Needs::NotHex.met(image_over_hex), "H leaves the image");
        let image_over_markdown = Modes {
            markdown: true,
            ..image
        };
        assert!(Needs::NotMarkdown.met(image_over_markdown), "M leaves it");
        assert!(Needs::Moves.met(text) && !Needs::Moves.met(image));
        let zoomed = Modes {
            zoomed: true,
            ..image
        };
        assert!(Needs::Moves.met(zoomed) && Needs::Sideways.met(zoomed));
        assert!(!Needs::Text.met(zoomed) && !Needs::NotImage.met(zoomed));
        let album = Modes {
            album: true,
            ..text
        };
        assert!(!Needs::Album.met(album), "the text view's pages");
        assert!(!Needs::Album.met(image), "no other picture");
        assert!(Needs::Album.met(Modes {
            album: true,
            ..image
        }));
    }
}

mod reload {
    use super::*;
    use gpui_kit::component::WindowExt;
    use yagni_commander_core::viewer::FileStamp;

    fn file(viewer: &Entity<ViewerView>, cx: &VisualTestContext) -> PathBuf {
        viewer.read_with(cx, |v, _| v.path.clone())
    }

    /// What the watcher reports after a change.
    fn report(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) {
        let path = file(viewer, cx);
        let stamp = FileStamp::of(&path);
        viewer.update(cx, |v, cx| v.file_seen(&path, stamp, cx));
    }

    fn changed(viewer: &Entity<ViewerView>, cx: &VisualTestContext) -> bool {
        viewer.read_with(cx, |v, _| v.changed)
    }

    #[gpui_kit::test]
    fn a_change_lights_the_button_and_leaves_the_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"old\n", cx);
        report(&viewer, &mut cx);
        assert!(!changed(&viewer, &cx), "a sibling's change is no change");
        std::fs::write(file(&viewer, &cx), b"newer\n").unwrap();
        report(&viewer, &mut cx);
        assert!(changed(&viewer, &cx));
        assert_eq!(shown(&viewer, &mut cx)[0], "old");
    }

    #[gpui_kit::test]
    fn a_deleted_file_lights_nothing(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"old\n", cx);
        std::fs::write(file(&viewer, &cx), b"newer\n").unwrap();
        report(&viewer, &mut cx);
        std::fs::remove_file(file(&viewer, &cx)).unwrap();
        report(&viewer, &mut cx);
        assert!(!changed(&viewer, &cx));
    }

    #[gpui_kit::test]
    fn ctrl_r_reads_the_new_version(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"old\n", cx);
        std::fs::write(file(&viewer, &cx), b"newer\nlines\n").unwrap();
        report(&viewer, &mut cx);
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(shown(&viewer, &mut cx)[..2], ["newer", "lines"]);
        assert!(!changed(&viewer, &cx));
        let lines = viewer.read_with(&cx, |v, _| v.lines.as_ref().map(|l| l.lines()));
        assert_eq!(lines, Some(2), "counted again");
        report(&viewer, &mut cx);
        assert!(!changed(&viewer, &cx), "the new version is the one shown");
    }

    #[gpui_kit::test]
    fn the_button_reloads(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"old\n", cx);
        std::fs::write(file(&viewer, &cx), b"newer\n").unwrap();
        cx.run_until_parked();
        let at = cx
            .debug_bounds("viewer-reload-button")
            .expect("drawn")
            .center();
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        cx.simulate_mouse_down(at, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        cx.simulate_mouse_up(at, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        assert_eq!(shown(&viewer, &mut cx)[0], "newer");
    }

    #[gpui_kit::test]
    fn after_the_help_button_the_keys_still_reach_the_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        cx.update(|window, cx| {
            window.activate_window();
            window.blur(cx);
        });
        cx.run_until_parked();
        let at = cx
            .debug_bounds("viewer-help-button")
            .expect("drawn")
            .center();
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        cx.simulate_mouse_down(at, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        cx.simulate_mouse_up(at, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        cx.run_until_parked();
        cx.simulate_keystrokes("down");
        assert_eq!(shown(&viewer, &mut cx)[0], "line 2");
    }

    #[gpui_kit::test]
    fn after_the_button_the_keys_still_reach_the_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        // Focus is elsewhere, as after coming back from the editor.
        cx.update(|window, cx| {
            window.activate_window();
            window.blur(cx);
        });
        cx.run_until_parked();
        let at = cx
            .debug_bounds("viewer-reload-button")
            .expect("drawn")
            .center();
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        cx.simulate_mouse_down(at, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        cx.simulate_mouse_up(at, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        cx.run_until_parked();
        cx.simulate_keystrokes("down");
        assert_eq!(shown(&viewer, &mut cx)[0], "line 2");
    }

    #[gpui_kit::test]
    fn a_reload_keeps_the_place_and_clamps_to_a_shorter_file(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(&numbered(1000), cx);
        cx.simulate_keystrokes("pagedown pagedown");
        let top = shown(&viewer, &mut cx)[0].clone();
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(shown(&viewer, &mut cx)[0], top);

        std::fs::write(file(&viewer, &cx), numbered(3)).unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(shown(&viewer, &mut cx)[0], "line 1");
    }

    #[gpui_kit::test]
    fn a_reload_keeps_hex_mode(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"old\n", cx);
        cx.simulate_keystrokes("h");
        std::fs::write(file(&viewer, &cx), b"AB\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert!(viewer.read_with(&cx, |v, _| v.hex));
        assert!(shown(&viewer, &mut cx)[0].contains("41 42"));
    }

    /// The search runs on a real thread, so simulated time alone can't
    /// tell when it has found something.
    fn wait_for_match(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) {
        for _ in 0..400 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
            if viewer.read_with(cx, |v, _| v.search.current.is_some()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("no match");
    }

    #[gpui_kit::test]
    fn a_reload_drops_positions_but_keeps_the_search(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"one two\n", cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.simulate_input("two");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        wait_for_match(&viewer, &mut cx);
        assert!(viewer.read_with(&cx, |v, _| v.search.current.is_some()));
        std::fs::write(file(&viewer, &cx), b"two one\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        viewer.read_with(&cx, |v, _| {
            assert!(v.search.current.is_none());
            assert!(v.selection.is_none());
        });
        cx.simulate_keystrokes("f3");
        wait_for_match(&viewer, &mut cx);
        let current = viewer.read_with(&cx, |v, _| v.search.current.clone());
        assert_eq!(current, Some(0..3));
    }

    #[gpui_kit::test]
    fn a_failed_reload_keeps_the_text_and_says_why(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view(b"old\n", cx);
        std::fs::remove_file(file(&viewer, &cx)).unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
        assert_eq!(shown(&viewer, &mut cx)[0], "old");
    }

    #[gpui_kit::test]
    fn a_private_copy_has_no_reload(cx: &mut TestAppContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("entry.txt");
        std::fs::write(&path, b"old\n").unwrap();
        let copy = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            open(
                path.clone(),
                &path,
                main_bounds(),
                Some(copy),
                None,
                None,
                cx,
            )
        })
        .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        let mut cx = VisualTestContext::from_window(window, cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("viewer-reload-button").is_none());
        std::fs::write(&path, b"newer\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(shown(&viewer, &mut cx)[0], "old");
    }
}

mod image_mode {
    use super::*;
    use crate::file_manager::commands::OPENER_POLL;
    use gpui_kit::component::WindowExt;
    use gpui_kit::{Modifiers, MouseButton};
    use std::io::Cursor;
    use yagni_commander_core::find::text::Text;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = ::image::RgbaImage::new(width, height);
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ::image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn open_named(
        name: &str,
        bytes: &[u8],
        search: Option<Text>,
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, search, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        (tmp, viewer, VisualTestContext::from_window(window, cx))
    }

    /// Lets the running read end and its result arrive.
    fn settle(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) {
        for _ in 0..2000 {
            cx.executor().advance_clock(OPENER_POLL);
            cx.run_until_parked();
            let loading = viewer.read_with(cx, |v, _| v.picture().is_some_and(|p| p.is_loading()));
            if !loading {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("the picture never arrived");
    }

    fn status(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> String {
        settle(viewer, cx);
        viewer.update(cx, |v, cx| v.status_text(cx))
    }

    fn in_image_mode(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> bool {
        settle(viewer, cx);
        viewer.read_with(cx, |v, _| v.picture().is_some())
    }

    fn dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    #[gpui_kit::test]
    fn an_image_name_opens_in_image_mode(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.PNG", &png(3, 2), None, cx);
        assert_eq!(
            status(&viewer, &mut vcx),
            format!(
                "a.PNG · {} · image · 3x2 · PNG",
                format_size(png(3, 2).len() as u64)
            )
        );
        assert!(vcx.debug_bounds("viewer-picture").is_some());
        assert!(
            vcx.debug_bounds("viewer-row-0").is_none(),
            "no text under it"
        );
    }

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
        <rect width="40" height="20" fill="#336699"/></svg>"##;

    /// The mouse cursor's shape at the center of `selector`, if one is set.
    fn cursor_over(selector: &'static str, vcx: &mut VisualTestContext) -> Option<String> {
        let p = bounds_of(vcx, selector).center();
        vcx.simulate_mouse_move(p, None::<gpui_kit::MouseButton>, Default::default());
        let id = vcx.update(|window, _| window.window_handle().window_id().as_u64());
        // Outside the window's update: gpui lists one being updated by id only.
        let state = (**vcx).update(|cx| cx.debug_state());
        let windows = state["windows"].as_array().unwrap();
        let window = windows.iter().find(|w| w["id"] == id).unwrap();
        window["cursor_style"].as_str().map(str::to_owned)
    }

    #[gpui_kit::test]
    fn the_mouse_is_an_i_beam_over_text_only(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        assert_eq!(cursor_over("viewer-picture-area", &mut vcx), None);
        for mode in ["t", "h"] {
            vcx.simulate_keystrokes(mode);
            let over = cursor_over("viewer-row-0", &mut vcx);
            assert_eq!(over.as_deref(), Some("IBeam"), "{mode}");
            assert_eq!(cursor_over("viewer-scrollbar", &mut vcx), None, "{mode}");
            assert_eq!(cursor_over("viewer-status", &mut vcx), None, "{mode}");
        }
        vcx.simulate_keystrokes("i");
        assert_eq!(cursor_over("viewer-picture-area", &mut vcx), None);
    }

    #[gpui_kit::test]
    fn an_svg_opens_in_image_mode_and_is_drawn_for_its_zoom(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.svg", SVG.as_bytes(), None, cx);
        assert!(in_image_mode(&viewer, &mut vcx));
        assert!(status(&viewer, &mut vcx).ends_with("image · 40x20 · SVG"));
        let factor = vcx.update(|window, _| window.scale_factor());
        let decoded = |vcx: &mut VisualTestContext| {
            settle(&viewer, vcx);
            viewer.read_with(vcx, |v, _| v.picture().unwrap().decoded().unwrap())
        };
        let side = |zoom: f32| (40.0 * zoom * factor).round() as u32;
        assert_eq!(decoded(&mut vcx).0, side(1.0), "its own size at fit");
        vcx.simulate_keystrokes("ctrl-= ctrl-= ctrl-=");
        assert!(status(&viewer, &mut vcx).ends_with("SVG · 300%"));
        assert_eq!(decoded(&mut vcx).0, side(3.0), "drawn again, sharp");
        vcx.simulate_keystrokes("ctrl-0");
        assert_eq!(decoded(&mut vcx).0, side(1.0), "and small again at fit");
    }

    #[gpui_kit::test]
    fn a_text_file_named_svg_says_why_and_shows_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.svg", b"not markup", None, cx);
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(dialog_open(&mut vcx));
    }

    #[gpui_kit::test]
    fn the_status_line_says_while_it_loads(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        let text = viewer.update(&mut vcx, |v, cx| v.status_text(cx));
        assert!(text.ends_with("image · loading..."), "{text}");
        settle(&viewer, &mut vcx);
    }

    #[gpui_kit::test]
    fn a_picture_shows_within_10_ms_of_being_read(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        // The read is on a real thread: give it longer if the machine is busy.
        for ms in [50, 100, 200, 400, 800, 1600] {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            vcx.executor()
                .advance_clock(std::time::Duration::from_millis(10));
            vcx.run_until_parked();
            if !viewer.read_with(&vcx, |v, _| v.picture().unwrap().is_loading()) {
                return;
            }
            vcx.simulate_keystrokes("ctrl-r"); // a new read, polled from its start
        }
        panic!("the picture was not looked for within 10 ms");
    }

    #[gpui_kit::test]
    fn another_name_opens_as_text_and_i_shows_the_image(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.bin", &png(3, 2), None, cx);
        assert!(!in_image_mode(&viewer, &mut vcx));
        vcx.simulate_keystrokes("i");
        assert!(in_image_mode(&viewer, &mut vcx));
        assert!(status(&viewer, &mut vcx).ends_with("3x2 · PNG"));
    }

    #[gpui_kit::test]
    fn t_and_h_leave_the_image_and_i_comes_back(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        assert!(in_image_mode(&viewer, &mut vcx));
        vcx.simulate_keystrokes("h");
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(viewer.read_with(&vcx, |v, _| v.hex()));
        vcx.simulate_keystrokes("i");
        assert!(in_image_mode(&viewer, &mut vcx));
        vcx.simulate_keystrokes("t");
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(!viewer.read_with(&vcx, |v, _| v.hex()));
    }

    #[gpui_kit::test]
    fn leaving_frees_the_texture(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        settle(&viewer, &mut vcx);
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        let image = viewer.read_with(&vcx, |v, _| v.picture().unwrap().image().unwrap().clone());
        assert!(vcx.update(|window, _| window.has_image_atlas_entry(&image)));
        vcx.simulate_keystrokes("t");
        assert!(!vcx.update(|window, _| window.has_image_atlas_entry(&image)));
    }

    #[gpui_kit::test]
    fn i_on_what_is_no_image_says_so_and_stays(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.txt", b"plain\n", None, cx);
        vcx.simulate_keystrokes("i");
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(dialog_open(&mut vcx));
        vcx.simulate_keystrokes("enter");
        assert!(!dialog_open(&mut vcx));
        assert_eq!(shown(&viewer, &mut vcx)[0], "plain");
    }

    #[gpui_kit::test]
    fn a_damaged_image_opens_as_text_with_a_box(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.png", b"not a png\n", None, cx);
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(dialog_open(&mut vcx));
        vcx.simulate_keystrokes("enter");
        assert_eq!(shown(&viewer, &mut vcx)[0], "not a png");
    }

    #[gpui_kit::test]
    fn a_failed_i_goes_back_to_markdown(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.md", b"# Title\n", None, cx);
        vcx.simulate_keystrokes("i");
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_some()));
    }

    #[gpui_kit::test]
    fn m_leaves_the_image(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        assert!(in_image_mode(&viewer, &mut vcx));
        vcx.simulate_keystrokes("m");
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_some()));
    }

    #[gpui_kit::test]
    fn a_refused_m_stays_on_the_image(cx: &mut TestAppContext) {
        let mut big = png(3, 2);
        big.resize(2 << 20, 0);
        let (_tmp, viewer, mut vcx) = open_named("a.png", &big, None, cx);
        assert!(in_image_mode(&viewer, &mut vcx));
        vcx.simulate_keystrokes("m");
        assert!(dialog_open(&mut vcx));
        vcx.simulate_keystrokes("enter");
        assert!(in_image_mode(&viewer, &mut vcx));
    }

    #[gpui_kit::test]
    fn the_text_keys_do_nothing(cx: &mut TestAppContext) {
        let mut bytes = png(3, 2);
        bytes.extend(numbered(500));
        let (_tmp, viewer, mut vcx) = open_named("a.png", &bytes, None, cx);
        assert!(in_image_mode(&viewer, &mut vcx));
        let wrapped = viewer.read_with(&vcx, |v, _| v.wraps());
        vcx.simulate_keystrokes("down pagedown end right w ctrl-a");
        viewer.read_with(&vcx, |v, _| {
            assert_eq!((v.top(), v.h_offset()), (0, 0));
            assert_eq!(v.wraps(), wrapped);
            assert!(v.selection_range().is_none());
        });
        for key in ["ctrl-f", "f3", "enter", "shift-f3"] {
            vcx.simulate_keystrokes(key);
            assert!(!dialog_open(&mut vcx), "{key}");
        }
    }

    #[gpui_kit::test]
    fn the_wheel_does_nothing(cx: &mut TestAppContext) {
        let mut bytes = png(3, 2);
        bytes.extend(numbered(500));
        let (_tmp, viewer, mut vcx) = open_named("a.png", &bytes, None, cx);
        assert!(in_image_mode(&viewer, &mut vcx));
        vcx.simulate_event(gpui_kit::ScrollEvent {
            position: point(px(100.0), px(100.0)),
            delta: gpui_kit::ScrollDelta::Lines(point(0.0, -5.0)),
            ..Default::default()
        });
        assert_eq!(viewer.read_with(&vcx, |v, _| v.top()), 0);
    }

    #[gpui_kit::test]
    fn a_search_from_alt_f7_opens_as_text(cx: &mut TestAppContext) {
        let text = Text {
            pattern: "PNG".into(),
            ..Default::default()
        };
        let (_tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), Some(text), cx);
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(!dialog_open(&mut vcx));
    }

    #[gpui_kit::test]
    fn the_whole_image_shows_at_any_window_size(cx: &mut TestAppContext) {
        for (width, height) in [(1500, 500), (500, 1500), (200, 100), (100, 200)] {
            let (_tmp, viewer, mut vcx) = open_named("a.png", &png(width, height), None, cx);
            settle(&viewer, &mut vcx);
            for (w, h) in [
                (900.0, 650.0),
                (400.0, 700.0),
                (1000.0, 200.0),
                (300.0, 300.0),
            ] {
                vcx.simulate_resize(size(px(w), px(h)));
                vcx.run_until_parked();
                vcx.update(|window, cx| window.draw(cx).clear(cx));
                let area = vcx.debug_bounds("viewer-picture").unwrap();
                let image = vcx.debug_bounds("viewer-picture-image").unwrap();
                let at = format!("{width}x{height} in {w}x{h}: {image:?} in {area:?}");
                assert!(area.contains(&image.origin), "{at}");
                assert!(image.right() <= area.right(), "{at}");
                assert!(image.bottom() <= area.bottom(), "{at}");
            }
        }
    }

    #[gpui_kit::test]
    fn a_reload_shows_the_new_picture(cx: &mut TestAppContext) {
        let (tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        settle(&viewer, &mut vcx);
        std::fs::write(tmp.path().join("a.png"), png(5, 4)).unwrap();
        vcx.simulate_keystrokes("ctrl-r");
        let during = viewer.update(&mut vcx, |v, cx| v.status_text(cx));
        assert!(during.ends_with("3x2 · PNG"), "stays until ready: {during}");
        assert!(status(&viewer, &mut vcx).ends_with("5x4 · PNG"));
    }

    #[gpui_kit::test]
    fn a_reload_that_fails_shows_the_text_and_says_so(cx: &mut TestAppContext) {
        let (tmp, viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        settle(&viewer, &mut vcx);
        std::fs::write(tmp.path().join("a.png"), b"now text\n").unwrap();
        vcx.simulate_keystrokes("ctrl-r");
        assert!(!in_image_mode(&viewer, &mut vcx));
        assert!(dialog_open(&mut vcx));
        vcx.simulate_keystrokes("enter");
        assert_eq!(shown(&viewer, &mut vcx)[0], "now text");
    }

    /// A 3x2 GIF of one-color frames: the color's red and the delay in ms.
    fn gif(frames: &[(u8, u32)]) -> Vec<u8> {
        let mut out = Vec::new();
        ::image::codecs::gif::GifEncoder::new(&mut out)
            .encode_frames(frames.iter().map(|&(red, ms)| {
                let pixels = ::image::RgbaImage::from_pixel(3, 2, ::image::Rgba([red, 0, 0, 255]));
                let delay = ::image::Delay::from_numer_denom_ms(ms, 1);
                ::image::Frame::from_parts(pixels, 0, 0, delay)
            }))
            .unwrap();
        out
    }

    /// The red of the picture on screen.
    fn red(viewer: &Entity<ViewerView>, vcx: &VisualTestContext) -> u8 {
        viewer.read_with(vcx, |v, _| {
            let image = v.picture().unwrap().image().unwrap();
            image.as_bytes(0).unwrap()[2]
        })
    }

    /// Steps the clock by 10 ms until the picture's red changes: the new red
    /// and the ms it took.
    fn next_red(viewer: &Entity<ViewerView>, vcx: &mut VisualTestContext) -> (u8, u64) {
        let old = red(viewer, vcx);
        for step in 1..=1000 {
            // The decoder is a real thread: let it get ahead.
            std::thread::sleep(std::time::Duration::from_millis(2));
            vcx.executor()
                .advance_clock(std::time::Duration::from_millis(10));
            vcx.run_until_parked();
            let new = red(viewer, vcx);
            if new != old {
                return (new, step * 10);
            }
        }
        panic!("the animation stands still at {old}");
    }

    #[gpui_kit::test]
    fn a_gif_plays_at_its_own_speed_over_and_over(cx: &mut TestAppContext) {
        let bytes = gif(&[(10, 500), (20, 300), (30, 700)]);
        let (_tmp, viewer, mut vcx) = open_named("a.gif", &bytes, None, cx);
        assert!(status(&viewer, &mut vcx).ends_with("image · 3x2 · GIF"));
        assert_eq!(red(&viewer, &vcx), 10);
        assert_eq!(next_red(&viewer, &mut vcx).0, 20);
        // Steps of 10 ms: a frame is seen at most one late.
        for (red, ms) in [(30, 300), (10, 700), (20, 500), (30, 300)] {
            let (next, took) = next_red(&viewer, &mut vcx);
            assert_eq!(next, red);
            assert!(took.abs_diff(ms) <= 10, "{red} after {took} ms, not {ms}");
        }
        assert!(status(&viewer, &mut vcx).ends_with("image · 3x2 · GIF"));
    }

    #[gpui_kit::test]
    fn a_playing_gif_keeps_its_zoom_and_frees_its_frames(cx: &mut TestAppContext) {
        let bytes = gif(&[(10, 100), (20, 100)]);
        let (_tmp, viewer, mut vcx) = open_named("a.gif", &bytes, None, cx);
        settle(&viewer, &mut vcx);
        vcx.simulate_keystrokes("ctrl-=");
        next_red(&viewer, &mut vcx);
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        let image = viewer.read_with(&vcx, |v, _| v.picture().unwrap().image().unwrap().clone());
        assert!(vcx.update(|window, _| window.has_image_atlas_entry(&image)));
        next_red(&viewer, &mut vcx);
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(!vcx.update(|window, _| window.has_image_atlas_entry(&image)));
        assert!(status(&viewer, &mut vcx).ends_with("GIF · 150%"));
    }

    #[gpui_kit::test]
    fn an_animation_stops_with_its_picture(cx: &mut TestAppContext) {
        let animated = gif(&[(10, 100), (20, 100)]);
        let still = gif(&[(99, 100)]);
        let files: [(&str, &[u8]); 2] = [("a.gif", &animated), ("b.gif", &still)];
        let (_tmp, viewer, mut vcx) = open_album(&files, 0, cx);
        settle(&viewer, &mut vcx);
        next_red(&viewer, &mut vcx);
        vcx.simulate_keystrokes("pagedown");
        settle(&viewer, &mut vcx);
        let stays = |vcx: &mut VisualTestContext| {
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(2));
                vcx.executor().advance_clock(OPENER_POLL);
                vcx.run_until_parked();
                assert_eq!(red(&viewer, vcx), 99);
            }
        };
        stays(&mut vcx);
        // Back on it, it plays again; T leaves it, and I comes back to it.
        vcx.simulate_keystrokes("pageup");
        settle(&viewer, &mut vcx);
        next_red(&viewer, &mut vcx);
        vcx.simulate_keystrokes("t");
        vcx.executor().advance_clock(OPENER_POLL * 5);
        vcx.run_until_parked();
        assert!(!in_image_mode(&viewer, &mut vcx));
        vcx.simulate_keystrokes("i");
        settle(&viewer, &mut vcx);
        next_red(&viewer, &mut vcx);
    }

    /// The picture's bounds and its area's, drawn at a window of `w` x `h`.
    fn drawn(
        vcx: &mut VisualTestContext,
    ) -> (
        gpui_kit::Bounds<gpui_kit::Pixels>,
        gpui_kit::Bounds<gpui_kit::Pixels>,
    ) {
        vcx.run_until_parked();
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        (
            vcx.debug_bounds("viewer-picture-image").unwrap(),
            vcx.debug_bounds("viewer-picture-area").unwrap(),
        )
    }

    fn zoomed_png(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        let (tmp, viewer, mut vcx) = open_named("a.png", &png(400, 300), None, cx);
        settle(&viewer, &mut vcx);
        vcx.simulate_resize(size(px(500.0), px(400.0)));
        (tmp, viewer, vcx)
    }

    #[gpui_kit::test]
    fn the_zoom_keys_zoom_the_picture_not_the_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = zoomed_png(cx);
        let level = vcx.update(|_, cx| Zoom::get(cx).viewer);
        assert!(status(&viewer, &mut vcx).ends_with("400x300 · PNG"), "fit");
        vcx.simulate_keystrokes("ctrl-=");
        assert!(status(&viewer, &mut vcx).ends_with("400x300 · PNG · 150%"));
        let sharp = viewer.read_with(&vcx, |v, _| v.picture().unwrap().is_sharp());
        assert!(!sharp, "every pixel was decoded already: no second read");
        let (image, area) = drawn(&mut vcx);
        assert_eq!(f32::from(image.size.width), 600.0);
        assert_eq!(f32::from(image.size.height), 450.0);
        assert!(image.left() < area.left() && image.right() > area.right());
        assert_eq!(image.center().x, area.center().x, "zooms around the middle");
        vcx.simulate_keystrokes("ctrl-- ctrl--");
        assert!(status(&viewer, &mut vcx).ends_with("400x300 · PNG · 75%"));
        vcx.simulate_keystrokes("ctrl-0");
        assert!(
            status(&viewer, &mut vcx).ends_with("400x300 · PNG"),
            "fit again"
        );
        assert_eq!(vcx.update(|_, cx| Zoom::get(cx).viewer), level);
        vcx.simulate_keystrokes("t ctrl-=");
        assert_eq!(
            vcx.update(|_, cx| Zoom::get(cx).viewer),
            level + 1.0,
            "text zooms"
        );
        vcx.update(|_, cx| crate::zoom::reset_viewer(cx));
    }

    #[gpui_kit::test]
    fn the_arrows_move_a_zoomed_picture_to_its_edges(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut vcx) = zoomed_png(cx);
        vcx.simulate_keystrokes("ctrl-= ctrl-=");
        let (start, area) = drawn(&mut vcx);
        vcx.simulate_keystrokes("down right");
        let (moved, _) = drawn(&mut vcx);
        assert!(moved.top() < start.top() && moved.left() < start.left());
        let mut press = |key: &str| {
            for _ in 0..20 {
                vcx.simulate_keystrokes(key);
            }
            drawn(&mut vcx).0
        };
        assert_eq!(press("down").bottom(), area.bottom(), "never past it");
        assert_eq!(press("up").top(), area.top());
        assert_eq!(press("right").right(), area.right());
        assert_eq!(press("left").left(), area.left());
    }

    /// A viewer on file `at` of `files`, which it can flip through.
    fn open_album(
        files: &[(&str, &[u8])],
        at: usize,
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let paths: Vec<_> = files
            .iter()
            .map(|(name, bytes)| {
                let path = tmp.path().join(name);
                std::fs::write(&path, bytes).unwrap();
                path
            })
            .collect();
        let path = paths[at].clone();
        let album = Album::new(paths, at);
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, album, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        (tmp, viewer, VisualTestContext::from_window(window, cx))
    }

    /// Three pictures, 10, 20 and 30 pixels wide, the first one shown.
    fn three(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        let files = [png(10, 5), png(20, 5), png(30, 5)];
        let files = [
            ("a.png", &files[0][..]),
            ("b.png", &files[1][..]),
            ("c.png", &files[2][..]),
        ];
        let (tmp, viewer, mut vcx) = open_album(&files, 0, cx);
        settle(&viewer, &mut vcx);
        (tmp, viewer, vcx)
    }

    /// The status line without the file's size: "b.png · 2 / 3 · ...".
    fn flipped(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> String {
        let text = status(viewer, cx);
        let parts: Vec<_> = text.split(" · ").collect();
        [&parts[..2], &parts[3..]].concat().join(" · ")
    }

    #[gpui_kit::test]
    fn page_keys_flip_through_the_pictures_and_stop_at_the_ends(cx: &mut TestAppContext) {
        let (tmp, viewer, mut vcx) = three(cx);
        assert_eq!(
            flipped(&viewer, &mut vcx),
            "a.png · 1 / 3 · image · 10x5 · PNG"
        );
        vcx.simulate_keystrokes("pageup");
        assert!(flipped(&viewer, &mut vcx).starts_with("a.png · 1 / 3"));
        vcx.simulate_keystrokes("pagedown");
        assert_eq!(
            flipped(&viewer, &mut vcx),
            "b.png · 2 / 3 · image · 20x5 · PNG"
        );
        let path = viewer.read_with(&vcx, |v, _| v.path().to_path_buf());
        assert_eq!(path, tmp.path().join("b.png"), "F4 and Ctrl-R follow");
        vcx.simulate_keystrokes("pagedown");
        assert!(flipped(&viewer, &mut vcx).starts_with("c.png · 3 / 3"));
        vcx.simulate_keystrokes("pagedown");
        assert!(flipped(&viewer, &mut vcx).starts_with("c.png · 3 / 3"));
        vcx.simulate_keystrokes("pageup");
        assert!(flipped(&viewer, &mut vcx).starts_with("b.png · 2 / 3"));
    }

    #[gpui_kit::test]
    fn home_and_end_show_the_first_and_last_picture(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = three(cx);
        vcx.simulate_keystrokes("end");
        assert!(flipped(&viewer, &mut vcx).starts_with("c.png · 3 / 3"));
        vcx.simulate_keystrokes("home");
        assert!(flipped(&viewer, &mut vcx).starts_with("a.png · 1 / 3"));
    }

    #[gpui_kit::test]
    fn a_zoomed_picture_flips_too_and_the_next_one_fits(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = three(cx);
        vcx.simulate_keystrokes("ctrl-= ctrl-=");
        assert!(status(&viewer, &mut vcx).ends_with("200%"));
        vcx.simulate_keystrokes("pagedown");
        assert!(flipped(&viewer, &mut vcx).ends_with("20x5 · PNG"));
    }

    #[gpui_kit::test]
    fn the_old_picture_stays_until_the_new_one_is_read(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = three(cx);
        vcx.simulate_keystrokes("ctrl-=");
        let (before, _) = drawn(&mut vcx);
        let image = |vcx: &VisualTestContext| {
            viewer.read_with(vcx, |v, _| v.picture().unwrap().image().unwrap().clone())
        };
        let old = image(&vcx);
        vcx.simulate_keystrokes("pagedown");
        assert_eq!(drawn(&mut vcx).0, before, "no jump to fit meanwhile");
        let text = viewer.update(&mut vcx, |v, cx| v.status_text(cx));
        assert!(text.starts_with("b.png"), "{text}");
        assert!(
            text.ends_with("loading..."),
            "not the old one's size: {text}"
        );
        // The zoom is the old picture's: it can't be changed any more.
        vcx.simulate_keystrokes("ctrl-= ctrl-0");
        assert_eq!(drawn(&mut vcx).0, before);
        assert!(flipped(&viewer, &mut vcx).ends_with("20x5 · PNG"));
        assert!(!vcx.update(|window, _| window.has_image_atlas_entry(&old)));
    }

    #[gpui_kit::test]
    fn flipping_on_before_a_picture_is_read_shows_only_the_last(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = three(cx);
        vcx.simulate_keystrokes("pagedown pagedown");
        assert_eq!(
            viewer.read_with(&vcx, |v, _| v.reads_started()),
            2,
            "the first, and b's: c's waits for it, so a held key can't pile up reads"
        );
        assert_eq!(
            flipped(&viewer, &mut vcx),
            "c.png · 3 / 3 · image · 30x5 · PNG"
        );
        assert_eq!(viewer.read_with(&vcx, |v, _| v.reads_started()), 3);
    }

    #[gpui_kit::test]
    fn a_deleted_picture_is_skipped_and_not_counted(cx: &mut TestAppContext) {
        let (tmp, viewer, mut vcx) = three(cx);
        std::fs::remove_file(tmp.path().join("b.png")).unwrap();
        vcx.simulate_keystrokes("pagedown");
        assert!(flipped(&viewer, &mut vcx).starts_with("c.png · 2 / 2"));
        assert!(!dialog_open(&mut vcx));
        std::fs::remove_file(tmp.path().join("a.png")).unwrap();
        vcx.simulate_keystrokes("home");
        let text = status(&viewer, &mut vcx);
        assert!(text.starts_with("c.png"), "{text}");
        assert!(!text.contains(" / "), "the only one left: {text}");
    }

    #[gpui_kit::test]
    fn a_picture_that_cannot_be_opened_says_so_and_is_passed(cx: &mut TestAppContext) {
        let (tmp, viewer, mut vcx) = three(cx);
        std::fs::remove_file(tmp.path().join("b.png")).unwrap();
        std::fs::create_dir(tmp.path().join("b.png")).unwrap();
        vcx.simulate_keystrokes("pagedown");
        assert!(dialog_open(&mut vcx));
        assert!(status(&viewer, &mut vcx).starts_with("a.png"));
        vcx.simulate_keystrokes("enter");
        assert!(!dialog_open(&mut vcx));
        vcx.simulate_keystrokes("pagedown");
        assert!(flipped(&viewer, &mut vcx).starts_with("c.png · 2 / 2"));
    }

    #[gpui_kit::test]
    fn a_damaged_picture_says_so_and_flipping_goes_on(cx: &mut TestAppContext) {
        let picture = png(10, 5);
        let files = [
            ("a.png", &picture[..]),
            ("b.png", b"no picture\n"),
            ("c.png", &picture[..]),
        ];
        let (_tmp, viewer, mut vcx) = open_album(&files, 0, cx);
        settle(&viewer, &mut vcx);
        vcx.simulate_keystrokes("pagedown");
        assert_eq!(
            flipped(&viewer, &mut vcx),
            "b.png · 2 / 3 · image · can't be shown"
        );
        assert!(dialog_open(&mut vcx));
        vcx.simulate_keystrokes("enter");
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            vcx.debug_bounds("viewer-picture-image").is_none(),
            "not the one before it"
        );
        vcx.simulate_keystrokes("pagedown");
        assert!(flipped(&viewer, &mut vcx).starts_with("c.png · 3 / 3"));
        vcx.simulate_keystrokes("pageup");
        settle(&viewer, &mut vcx);
        vcx.simulate_keystrokes("enter t");
        assert_eq!(shown(&viewer, &mut vcx)[0], "no picture");
    }

    #[gpui_kit::test]
    fn the_modes_below_show_the_new_file(cx: &mut TestAppContext) {
        let picture = png(10, 5);
        let files = [("a.svg", SVG.as_bytes()), ("b.png", &picture[..])];
        let (_tmp, viewer, mut vcx) = open_album(&files, 0, cx);
        settle(&viewer, &mut vcx);
        vcx.simulate_keystrokes("s");
        assert!(viewer.read_with(&vcx, |v, _| v.source().is_some()));
        vcx.simulate_keystrokes("i pagedown");
        settle(&viewer, &mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.source().is_none()));
        vcx.simulate_keystrokes("pageup m");
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_some()));
        vcx.simulate_keystrokes("i pagedown");
        settle(&viewer, &mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_none()));
        assert_eq!(
            viewer.read_with(&vcx, |v, _| v.doc.encoding()),
            Encoding::Ascii
        );
        vcx.simulate_keystrokes("t");
        assert!(shown(&viewer, &mut vcx)[0].contains("PNG"));
        vcx.simulate_keystrokes("pageup");
        assert!(status(&viewer, &mut vcx).starts_with("b.png"), "text pages");
    }

    #[gpui_kit::test]
    fn a_report_on_the_picture_before_lights_nothing(cx: &mut TestAppContext) {
        let (tmp, viewer, mut vcx) = three(cx);
        let (a, b) = (tmp.path().join("a.png"), tmp.path().join("b.png"));
        let seen = |path: &std::path::Path, vcx: &mut VisualTestContext| {
            let stamp = FileStamp::of(path);
            viewer.update(vcx, |v, cx| v.file_seen(path, stamp, cx));
            viewer.read_with(vcx, |v, _| v.changed)
        };
        std::fs::write(&a, png(11, 5)).unwrap();
        assert!(seen(&a, &mut vcx));
        vcx.simulate_keystrokes("pagedown");
        settle(&viewer, &mut vcx);
        assert!(!viewer.read_with(&vcx, |v, _| v.changed), "a new file");
        assert!(!seen(&a, &mut vcx));
        std::fs::write(&b, png(21, 5)).unwrap();
        assert!(seen(&b, &mut vcx));
    }

    #[gpui_kit::test]
    fn without_other_pictures_the_page_keys_do_nothing(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = zoomed_png(cx);
        vcx.simulate_keystrokes("ctrl-= ctrl-=");
        let before = drawn(&mut vcx).0;
        vcx.simulate_keystrokes("pagedown pageup end home");
        assert_eq!(drawn(&mut vcx).0, before);
        let text = status(&viewer, &mut vcx);
        assert!(!text.contains(" / "), "{text}");
    }

    #[gpui_kit::test]
    fn a_picture_smaller_than_the_window_stays_centered(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = open_named("a.png", &png(30, 20), None, cx);
        settle(&viewer, &mut vcx);
        vcx.simulate_keystrokes("ctrl-= right down");
        let (image, area) = drawn(&mut vcx);
        assert_eq!(f32::from(image.size.width), 45.0);
        assert_eq!(image.center(), area.center());
    }

    #[gpui_kit::test]
    fn the_wheel_and_a_drag_move_a_zoomed_picture(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut vcx) = zoomed_png(cx);
        vcx.simulate_keystrokes("ctrl-= ctrl-=");
        let (start, area) = drawn(&mut vcx);
        vcx.simulate_event(gpui_kit::ScrollEvent {
            position: area.center(),
            delta: gpui_kit::ScrollDelta::Pixels(point(px(-30.0), px(-20.0))),
            ..Default::default()
        });
        let (wheeled, _) = drawn(&mut vcx);
        assert_eq!(wheeled.origin, start.origin + point(px(-30.0), px(-20.0)));
        let from = area.center();
        let to = from + point(px(25.0), px(10.0));
        vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        let (dragged, _) = drawn(&mut vcx);
        assert_eq!(dragged.origin, wheeled.origin + point(px(25.0), px(10.0)));
        vcx.simulate_mouse_move(from, None, Modifiers::none());
        assert_eq!(drawn(&mut vcx).0, dragged, "the drag ended with the button");
    }

    #[gpui_kit::test]
    fn a_reload_keeps_the_zoom(cx: &mut TestAppContext) {
        let (tmp, viewer, mut vcx) = zoomed_png(cx);
        vcx.simulate_keystrokes("ctrl-=");
        std::fs::write(tmp.path().join("a.png"), png(800, 600)).unwrap();
        vcx.simulate_keystrokes("ctrl-r");
        assert!(status(&viewer, &mut vcx).ends_with("800x600 · PNG · 150%"));
        vcx.simulate_keystrokes("t i");
        assert!(
            status(&viewer, &mut vcx).ends_with("800x600 · PNG"),
            "a new mode fits"
        );
    }

    #[gpui_kit::test]
    fn escape_closes_while_it_loads(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut vcx) = open_named("a.png", &png(3, 2), None, cx);
        let before = cx.windows().len();
        vcx.simulate_keystrokes("escape");
        cx.executor().advance_clock(OPENER_POLL);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), before - 1);
    }
}

mod source_mode {
    use super::*;
    use gpui_kit::component::WindowExt;
    use yagni_commander_core::find::text::Text;
    use yagni_commander_core::viewer::SOURCE_CAP;

    fn view_named(
        name: &str,
        bytes: &[u8],
        search: Option<Text>,
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        setup(cx);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        cx.update(|cx| open(path.clone(), &path, main_bounds(), None, search, None, cx))
            .unwrap();
        cx.run_until_parked();
        let window = *cx.windows().last().unwrap();
        let viewer = viewer_in(window, cx).unwrap();
        (tmp, viewer, VisualTestContext::from_window(window, cx))
    }

    /// Lets the parse (and a search) end and their results arrive.
    fn settle(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) {
        for _ in 0..400 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
            let done = viewer.read_with(cx, |v, _| {
                !v.searching() && v.source().is_none_or(|s| s.parsed())
            });
            if done {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("the parse never ended");
    }

    /// The colored parts of the rows on screen, each with its role's name
    /// (by the theme's color).
    fn colored(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> Vec<(String, String)> {
        settle(viewer, cx);
        let c = Theme::default().colors;
        let roles = [
            ("keyword", c.syntax_keyword),
            ("string", c.syntax_string),
            ("comment", c.syntax_comment),
            ("type", c.syntax_type),
            ("function", c.syntax_function),
            ("constant", c.syntax_constant),
            ("property", c.syntax_property),
            ("punctuation", c.syntax_punctuation),
            ("added", c.success),
            ("removed", c.error),
        ];
        viewer.read_with(cx, |v, _| {
            v.shown_colored()
                .iter()
                .flatten()
                .map(|(text, color)| {
                    let role = roles
                        .iter()
                        .find(|(_, rgba)| gpui_kit::Hsla::from(*rgba) == *color)
                        .map_or("?", |(name, _)| name);
                    (text.clone(), role.to_owned())
                })
                .collect()
        })
    }

    fn has(parts: &[(String, String)], text: &str, role: &str) -> bool {
        parts.iter().any(|(t, r)| t == text && r == role)
    }

    fn status(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> String {
        settle(viewer, cx);
        viewer.update(cx, |v, cx| v.status_text(cx))
    }

    /// The language at the right of the status line, if drawn.
    fn shown_language(
        viewer: &Entity<ViewerView>,
        cx: &mut VisualTestContext,
    ) -> Option<&'static str> {
        settle(viewer, cx);
        let name = viewer.read_with(cx, |v, _| v.source_name());
        assert_eq!(
            name.is_some(),
            cx.debug_bounds("viewer-language").is_some(),
            "drawn"
        );
        name
    }

    fn dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    const RUST: &[u8] = b"fn main() {\n    let s = \"hi\"; // done\n}\n";

    #[gpui_kit::test]
    fn xml_opens_in_source_mode_with_colors(cx: &mut TestAppContext) {
        let xml = b"<?xml version=\"1.0\"?>\n<Project Sdk=\"Web\"><!-- note --></Project>\n";
        let (_tmp, viewer, mut vcx) = view_named("web.config", xml, None, cx);
        let parts = colored(&viewer, &mut vcx);
        assert!(has(&parts, "Project", "keyword"), "{parts:?}");
        assert!(has(&parts, "Sdk", "property"), "{parts:?}");
        assert!(has(&parts, "<!-- note -->", "comment"), "{parts:?}");
        assert_eq!(shown_language(&viewer, &mut vcx), Some("XML"));
    }

    #[gpui_kit::test]
    fn a_file_with_a_grammar_opens_in_source_mode_with_colors(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
        let parts = colored(&viewer, &mut vcx);
        assert!(has(&parts, "fn", "keyword"), "{parts:?}");
        assert!(has(&parts, "main", "function"), "{parts:?}");
        assert!(has(&parts, "\"hi\"", "string"), "{parts:?}");
        assert!(has(&parts, "// done", "comment"), "{parts:?}");
        assert!(parts.iter().all(|(_, role)| role != "?"), "{parts:?}");
        assert_eq!(shown_language(&viewer, &mut vcx), Some("Rust"));
        assert!(status(&viewer, &mut vcx).contains(" · no wrap · "));
        assert!(
            !status(&viewer, &mut vcx).contains("Rust"),
            "at the right, apart"
        );
        // The rows are the text view's.
        assert_eq!(shown(&viewer, &mut vcx)[1], "    let s = \"hi\"; // done");
    }

    #[gpui_kit::test]
    fn t_shows_plain_text_and_s_the_colors_again(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
        assert!(!colored(&viewer, &mut vcx).is_empty());
        vcx.simulate_keystrokes("t");
        assert!(colored(&viewer, &mut vcx).is_empty());
        assert_eq!(shown_language(&viewer, &mut vcx), None);
        vcx.simulate_keystrokes("h s");
        assert!(!viewer.read_with(&vcx, |v, _| v.hex()));
        assert!(has(&colored(&viewer, &mut vcx), "fn", "keyword"));
    }

    #[gpui_kit::test]
    fn s_on_a_file_without_a_grammar_shows_it_as_plain_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("notes.txt", b"fn x\n", None, cx);
        settle(&viewer, &mut vcx);
        assert!(
            viewer.read_with(&vcx, |v, _| v.source().is_none()),
            "opens as text"
        );
        vcx.simulate_keystrokes("s");
        vcx.run_until_parked();
        assert!(!dialog_open(&mut vcx));
        assert_eq!(shown_language(&viewer, &mut vcx), Some("Plain text"));
        assert!(colored(&viewer, &mut vcx).is_empty());
        // Not UTF-8: source mode can't take any grammar, so it says why.
        vcx.simulate_keystrokes("t");
        let path = viewer.read_with(&vcx, |v, _| v.path.clone());
        std::fs::write(&path, [0xff, 0xfe, b'\n']).unwrap();
        vcx.simulate_keystrokes("ctrl-r s");
        vcx.run_until_parked();
        assert!(dialog_open(&mut vcx));
        assert_eq!(shown_language(&viewer, &mut vcx), None);
    }

    #[gpui_kit::test]
    fn a_file_over_the_cap_opens_as_text_without_a_box(cx: &mut TestAppContext) {
        let big = vec![b'a'; SOURCE_CAP as usize + 1];
        let (_tmp, viewer, mut vcx) = view_named("big.rs", &big, None, cx);
        settle(&viewer, &mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.source().is_none()));
        assert!(!dialog_open(&mut vcx));
        vcx.simulate_keystrokes("s");
        vcx.run_until_parked();
        assert!(dialog_open(&mut vcx), "asked for, it says why");
    }

    #[gpui_kit::test]
    fn a_script_without_an_extension_goes_by_its_first_line(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("run", b"#!/bin/sh\necho hi\n", None, cx);
        assert_eq!(shown_language(&viewer, &mut vcx), Some("Bash"));
    }

    #[gpui_kit::test]
    fn a_markdown_file_opens_rendered_and_s_shows_its_source(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("README.md", b"# Title\n", None, cx);
        settle(&viewer, &mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_some()));
        vcx.simulate_keystrokes("s");
        assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_none()));
        assert_eq!(shown_language(&viewer, &mut vcx), Some("Markdown"));
        assert!(!colored(&viewer, &mut vcx).is_empty());
    }

    #[gpui_kit::test]
    fn a_search_from_find_files_opens_in_source_mode_at_the_match(cx: &mut TestAppContext) {
        let text = Text {
            pattern: "\"hi\"".into(),
            ..Text::default()
        };
        let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, Some(text), cx);
        settle(&viewer, &mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.source().is_some()));
        assert_eq!(
            viewer.read_with(&vcx, |v, _| v.current_match()),
            Some(24..28)
        );
        // Marked on top of the string's color (`highlight_runs` draws the
        // mark over a class).
        assert_eq!(
            viewer.read_with(&vcx, |v, _| v.shown_marks()[1].clone()),
            ["\"hi\""]
        );
        assert!(has(&colored(&viewer, &mut vcx), "\"hi\"", "string"));
    }

    #[gpui_kit::test]
    fn a_reload_parses_again_and_past_the_cap_falls_back_to_text(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
        assert!(has(&colored(&viewer, &mut vcx), "fn", "keyword"));
        let path = viewer.read_with(&vcx, |v, _| v.path.clone());
        std::fs::write(&path, b"struct Added;\n").unwrap();
        vcx.simulate_keystrokes("ctrl-r");
        assert!(has(&colored(&viewer, &mut vcx), "struct", "keyword"));
        std::fs::write(&path, vec![b'a'; SOURCE_CAP as usize + 1]).unwrap();
        vcx.simulate_keystrokes("ctrl-r");
        settle(&viewer, &mut vcx);
        assert!(viewer.read_with(&vcx, |v, _| v.source().is_none()));
        assert!(dialog_open(&mut vcx));
    }

    /// `L`: the grammar picked by hand, remembered for the session.
    mod picked_by_hand {
        use super::*;

        /// Another viewer in the same app, on `name` in `dir`.
        fn open_another(
            dir: &std::path::Path,
            name: &str,
            bytes: &[u8],
            cx: &mut TestAppContext,
        ) -> (Entity<ViewerView>, VisualTestContext) {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            cx.update(|cx| open(path.clone(), &path, main_bounds(), None, None, None, cx))
                .unwrap();
            cx.run_until_parked();
            let window = *cx.windows().last().unwrap();
            let viewer = viewer_in(window, cx).unwrap();
            (viewer, VisualTestContext::from_window(window, cx))
        }

        fn popup(viewer: &Entity<ViewerView>, cx: &mut VisualTestContext) -> Option<usize> {
            cx.run_until_parked();
            let highlight = viewer.read_with(cx, |v, cx| {
                v.language.as_ref().map(|(p, _)| p.read(cx).highlight())
            });
            assert_eq!(
                highlight.is_some(),
                cx.debug_bounds("language-popup").is_some(),
                "drawn"
            );
            highlight
        }

        /// The row of `name` in the popup (Plain text is row 0).
        fn row_of(name: &str) -> usize {
            1 + yagni_commander_core::viewer::LANGUAGES
                .iter()
                .position(|(n, _)| *n == name)
                .unwrap()
        }

        #[gpui_kit::test]
        fn a_dockerfile_opens_as_bash(cx: &mut TestAppContext) {
            let (_tmp, viewer, mut vcx) = view_named(
                "Dockerfile",
                b"FROM alpine\nRUN echo \"hi\" # note\n",
                None,
                cx,
            );
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Bash"));
            assert!(has(&colored(&viewer, &mut vcx), "# note", "comment"));
        }

        #[gpui_kit::test]
        fn l_opens_the_popup_on_the_grammar_in_use_and_escape_closes_it(cx: &mut TestAppContext) {
            let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
            settle(&viewer, &mut vcx);
            vcx.simulate_keystrokes("l");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("rust")));
            vcx.simulate_keystrokes("down up up");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("rust") - 1));
            vcx.simulate_keystrokes("escape");
            assert_eq!(popup(&viewer, &mut vcx), None);
            assert_eq!(
                shown_language(&viewer, &mut vcx),
                Some("Rust"),
                "nothing picked"
            );
            // The viewer has its keys back, and the window stays open.
            vcx.simulate_keystrokes("t");
            assert_eq!(shown_language(&viewer, &mut vcx), None);
        }

        #[gpui_kit::test]
        fn the_mouse_moves_the_highlight_and_ends_the_search(cx: &mut TestAppContext) {
            let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
            settle(&viewer, &mut vcx);
            vcx.simulate_keystrokes("l");
            assert!(popup(&viewer, &mut vcx).is_some());
            vcx.simulate_input("b");
            let typed = |vcx: &mut VisualTestContext| {
                viewer.read_with(vcx, |v, cx| {
                    v.language.as_ref().unwrap().0.read(cx).typed.clone()
                })
            };
            assert_eq!(typed(&mut vcx), "b");
            assert_ne!(popup(&viewer, &mut vcx), Some(2));
            let at = vcx.debug_bounds("language-row-2").unwrap().center();
            vcx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
            assert_eq!(popup(&viewer, &mut vcx), Some(2));
            assert_eq!(typed(&mut vcx), "");
        }

        #[gpui_kit::test]
        fn l_works_only_in_source_mode(cx: &mut TestAppContext) {
            let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
            settle(&viewer, &mut vcx);
            for mode in ["t", "h", "m"] {
                vcx.simulate_keystrokes(&format!("{mode} l"));
                assert_eq!(popup(&viewer, &mut vcx), None, "{mode}");
            }
            vcx.simulate_keystrokes("s l");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("rust")));
        }

        #[gpui_kit::test]
        fn typing_in_the_popup_searches_and_never_picks(cx: &mut TestAppContext) {
            let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
            settle(&viewer, &mut vcx);
            let typed = |vcx: &mut VisualTestContext| {
                viewer.read_with(vcx, |v, cx| {
                    v.language.as_ref().map(|(p, _)| p.read(cx).typed.clone())
                })
            };
            // `m` is Make, `mar` Markdown; the letters aren't the viewer's
            // keys (`m` would be Markdown mode).
            vcx.simulate_keystrokes("l m");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("make")));
            vcx.simulate_keystrokes("a r");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("markdown")));
            assert_eq!(typed(&mut vcx).as_deref(), Some("mar"));
            // A character matching nothing is ignored.
            vcx.simulate_keystrokes("x");
            assert_eq!(typed(&mut vcx).as_deref(), Some("mar"));
            // Backspace takes one back: `ma` is Make again.
            vcx.simulate_keystrokes("backspace");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("make")));
            // Up/Down clear the search.
            vcx.simulate_keystrokes("down");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("markdown")));
            assert_eq!(typed(&mut vcx).as_deref(), Some(""));
            assert!(viewer.read_with(&vcx, |v, _| v.markdown().is_none()));
            // Even a unique match only highlights; Enter picks.
            vcx.simulate_keystrokes("k");
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("kotlin")));
            vcx.simulate_keystrokes("enter");
            assert_eq!(popup(&viewer, &mut vcx), None);
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Kotlin"));
        }

        #[gpui_kit::test]
        fn a_grammar_for_an_unknown_file_s_then_l(cx: &mut TestAppContext) {
            let (tmp, viewer, mut vcx) = view_named("notes.txt", b"fn x() {}\n", None, cx);
            assert_eq!(shown_language(&viewer, &mut vcx), None);
            vcx.simulate_keystrokes("s l");
            assert_eq!(popup(&viewer, &mut vcx), Some(0), "on Plain text");
            vcx.simulate_keystrokes("r u s enter");
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Rust"));
            assert!(has(&colored(&viewer, &mut vcx), "fn", "keyword"));

            // Remembered by extension, any case; another name isn't.
            let (other, mut ocx) = open_another(tmp.path(), "more.TXT", b"fn y() {}\n", cx);
            assert_eq!(shown_language(&other, &mut ocx), Some("Rust"));
            let (plain, mut pcx) = open_another(tmp.path(), "notes", b"fn z() {}\n", cx);
            assert_eq!(shown_language(&plain, &mut pcx), None, "another key");
        }

        #[gpui_kit::test]
        fn a_pick_on_a_file_with_a_grammar_is_for_that_viewer_only(cx: &mut TestAppContext) {
            let (tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
            settle(&viewer, &mut vcx);
            vcx.simulate_keystrokes("l g o enter");
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Go"));

            let (other, mut ocx) = open_another(tmp.path(), "lib.rs", RUST, cx);
            assert_eq!(shown_language(&other, &mut ocx), Some("Rust"));
            assert!(has(&colored(&other, &mut ocx), "fn", "keyword"));
        }

        #[gpui_kit::test]
        fn plain_text_picked_stays_in_source_mode(cx: &mut TestAppContext) {
            let (tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
            settle(&viewer, &mut vcx);
            vcx.simulate_keystrokes("l p l enter");
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Plain text"));
            assert!(colored(&viewer, &mut vcx).is_empty());
            // `L` still works there.
            vcx.simulate_keystrokes("l");
            assert_eq!(popup(&viewer, &mut vcx), Some(0));
            vcx.simulate_keystrokes("escape");

            // Not remembered: `.rs` gives a grammar.
            let (other, mut ocx) = open_another(tmp.path(), "lib.rs", RUST, cx);
            assert_eq!(shown_language(&other, &mut ocx), Some("Rust"));
        }

        #[gpui_kit::test]
        fn plain_text_picked_opens_such_files_as_text(cx: &mut TestAppContext) {
            // `.config` gives no grammar; the XML declaration does.
            const XML: &[u8] = b"<?xml version=\"1.0\"?>\n<a b=\"c\"/>\n";
            let (tmp, viewer, mut vcx) = view_named("web.config", XML, None, cx);
            settle(&viewer, &mut vcx);
            assert_eq!(shown_language(&viewer, &mut vcx), Some("XML"));
            vcx.simulate_keystrokes("l p l enter");
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Plain text"));

            let (other, mut ocx) = open_another(tmp.path(), "app.config", XML, cx);
            assert_eq!(shown_language(&other, &mut ocx), None, "text mode");
            ocx.simulate_keystrokes("s");
            assert_eq!(
                shown_language(&other, &mut ocx),
                Some("XML"),
                "by its first line"
            );
        }

        #[gpui_kit::test]
        fn a_reload_keeps_a_picked_grammar(cx: &mut TestAppContext) {
            let (_tmp, viewer, mut vcx) = view_named("notes.txt", b"fn x() {}\n", None, cx);
            vcx.simulate_keystrokes("s l r u s enter");
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Rust"));
            let path = viewer.read_with(&vcx, |v, _| v.path.clone());
            std::fs::write(&path, b"struct Added;\n").unwrap();
            vcx.simulate_keystrokes("ctrl-r");
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Rust"));
            assert!(has(&colored(&viewer, &mut vcx), "struct", "keyword"));
        }

        #[gpui_kit::test]
        fn a_click_on_the_language_in_the_status_line_opens_the_popup(cx: &mut TestAppContext) {
            let (_tmp, viewer, mut vcx) = view_named("main.rs", RUST, None, cx);
            settle(&viewer, &mut vcx);
            let at = bounds_of(&mut vcx, "viewer-language").center();
            vcx.simulate_click(at, gpui_kit::Modifiers::default());
            assert_eq!(popup(&viewer, &mut vcx), Some(row_of("rust")));
            let row: &'static str = format!("language-row-{}", row_of("go")).leak();
            let at = bounds_of(&mut vcx, row).center();
            vcx.simulate_click(at, gpui_kit::Modifiers::default());
            assert_eq!(popup(&viewer, &mut vcx), None);
            assert_eq!(shown_language(&viewer, &mut vcx), Some("Go"));
        }
    }
}

mod own_title_bar {
    use super::*;
    use crate::title_bar::Drawn;

    fn view_below_a_bar(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<ViewerView>, VisualTestContext) {
        cx.update(|cx| cx.set_global(Drawn(true)));
        view(&numbered(1000), cx)
    }

    #[gpui_kit::test]
    fn the_viewer_lies_below_it(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut cx) = view_below_a_bar(cx);
        let window = cx.update(|window, _| window.viewport_size());
        let bar = bounds_of(&mut cx, "title-bar");
        assert_eq!((bar.top(), bar.size.height), (px(0.0), px(34.0)));
        assert_eq!(bar.size.width, window.width);
        assert_eq!(
            bounds_of(&mut cx, "viewer-row-0").top(),
            px(34.0 + PADDING),
            "the first row"
        );
        assert_eq!(bounds_of(&mut cx, "viewer-status").bottom(), window.height);
        let track = bounds_of(&mut cx, "viewer-scrollbar");
        assert_eq!(track.top(), px(34.0 + PADDING));
    }

    #[gpui_kit::test]
    fn the_last_row_shows_whole_and_takes_the_click(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view_below_a_bar(cx);
        let last = viewer.read_with(&cx, |v, _| v.screen_rows()) - 1;
        let row = bounds_of(&mut cx, format!("viewer-row-{last}").leak());
        let status = bounds_of(&mut cx, "viewer-status");
        assert!(row.bottom() <= status.top(), "{row:?} above {status:?}");
        let click = gpui_kit::MouseDownEvent {
            button: gpui_kit::MouseButton::Left,
            position: point(row.left() + px(2.0), row.center().y),
            modifiers: Default::default(),
            click_count: 2,
            first_mouse: false,
        };
        cx.simulate_event(click);
        cx.run_until_parked();
        let (start, hit) = viewer.read_with(&cx, |v, _| (v.drawn[last].start, v.selection_range()));
        assert_eq!(hit.map(|word| word.start), Some(start));
    }

    #[gpui_kit::test]
    fn the_thumb_drags_from_its_place_to_the_end(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view_below_a_bar(cx);
        let track = bounds_of(&mut cx, "viewer-scrollbar");
        let (left, none) = (gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        cx.simulate_mouse_down(point(track.center().x, track.top()), left, none);
        assert_eq!(shown(&viewer, &mut cx)[0], "line 1");
        let bottom = point(track.center().x, track.bottom());
        cx.simulate_mouse_move(bottom, left, none);
        cx.simulate_mouse_up(bottom, left, none);
        assert_eq!(shown(&viewer, &mut cx).last().unwrap(), "line 1000");
    }

    #[gpui_kit::test]
    fn it_keeps_its_height_at_every_zoom_and_goes_in_fullscreen(cx: &mut TestAppContext) {
        let (_tmp, viewer, mut cx) = view_below_a_bar(cx);
        cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-= ctrl-=");
        assert_eq!(bounds_of(&mut cx, "title-bar").size.height, px(34.0));
        cx.simulate_keystrokes("ctrl-0");
        let rows = viewer.read_with(&cx, |v, _| v.screen_rows());
        cx.update(|window, _| window.toggle_fullscreen());
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        assert!(cx.debug_bounds("title-bar").is_none());
        assert_eq!(bounds_of(&mut cx, "viewer-row-0").top(), px(PADDING));
        assert!(viewer.read_with(&cx, |v, _| v.screen_rows()) > rows);
    }

    #[gpui_kit::test]
    fn the_language_popup_stays_below_it_in_a_short_window(cx: &mut TestAppContext) {
        let (_tmp, _viewer, mut cx) = view_below_a_bar(cx);
        cx.simulate_resize(size(px(600.0), px(250.0)));
        cx.simulate_keystrokes("s l");
        let popup = bounds_of(&mut cx, "language-popup");
        assert!(popup.top() >= px(34.0), "{popup:?}");
    }

    #[gpui_kit::test]
    fn it_has_the_windows_title(cx: &mut TestAppContext) {
        let (tmp, viewer, mut cx) = view_below_a_bar(cx);
        let path = tmp.path().join("file.txt").display().to_string();
        assert_eq!(viewer.read_with(&cx, |v, _| v.title.to_string()), path);
        assert_eq!(cx.window_title().as_deref(), Some(path.as_str()));
    }

    #[gpui_kit::test]
    fn without_it_the_viewer_starts_at_the_top(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Drawn(false)));
        let (_tmp, _viewer, mut cx) = view(&numbered(1000), cx);
        assert!(cx.debug_bounds("title-bar").is_none());
        assert_eq!(bounds_of(&mut cx, "viewer-row-0").top(), px(PADDING));
    }

    #[gpui_kit::test]
    fn a_double_click_on_it_is_the_windows_not_the_texts(cx: &mut TestAppContext) {
        use crate::title_bar::{Act, Acts};
        let (_tmp, viewer, mut cx) = view_below_a_bar(cx);
        let click = gpui_kit::MouseDownEvent {
            button: gpui_kit::MouseButton::Left,
            position: bounds_of(&mut cx, "title-bar").center(),
            modifiers: Default::default(),
            click_count: 2,
            first_mouse: false,
        };
        cx.simulate_event(click);
        let acts = cx.update(|_, cx| cx.default_global::<Acts>().0.clone());
        assert_eq!(acts, [Act::DoubleClick]);
        assert_eq!(viewer.read_with(&cx, |v, _| v.selection_range()), None);
    }
}
