use super::*;
use gpui_kit::{TestAppContext, VisualTestContext};
use yagni_commander_core::watch::Report;

/// The globals and keymap a file manager window needs.
fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::fonts::register(cx);
        cx.set_global(Theme::default());
        cx.set_global(AppState::default());
        cx.set_global(crate::config_state::CurrentConfig::default());
        crate::actions::bind_default_keys(cx);
    });
}

/// A file manager window on `commander`, wrapped in Root like the real
/// window so dialogs and notifications work. Reads run on threads.
fn window_on(commander: Entity<Commander>, cx: &mut TestAppContext) -> &mut VisualTestContext {
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| FileManager::new(commander, None, window, cx));
        gpui_kit::base::Root::new(view, window, cx)
    });
    // No real watchers (see `FileManager::new`): tests report changes with
    // `changed`. Enter on a file must never start a real application.
    file_manager(cx).update(cx, |this, _| {
        this.opener = "true".into();
        this.terminal = Some("true".into());
        // Never GitHub: nothing listens on port 1.
        this.update_url = "http://127.0.0.1:1/".into();
        this.state_file = None;
    });
    cx
}

/// A file manager window on a directory with dirs `a`, `b`, file `f` and
/// hidden file `.dot` (not shown), using the default keymap. Directory reads
/// run inline, so keys take effect at once.
/// Select all and copy in a text field: gpui-component binds them to Cmd on
/// macOS, where Ctrl-A is the start of the line, as in every macOS field.
const FIELD_ALL: &str = if cfg!(target_os = "macos") {
    "cmd-a"
} else {
    "ctrl-a"
};
const FIELD_COPY: &str = if cfg!(target_os = "macos") {
    "cmd-c"
} else {
    "ctrl-c"
};

fn open(cx: &mut TestAppContext) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("a")).unwrap();
    std::fs::create_dir(tmp.path().join("b")).unwrap();
    std::fs::write(tmp.path().join("f"), b"").unwrap();
    std::fs::write(tmp.path().join(".dot"), b"").unwrap();

    setup(cx);
    let commander = Commander::new(tmp.path(), tmp.path(), false).unwrap();
    let commander = cx.new(|_| commander);
    let cx = window_on(commander.clone(), cx);
    file_manager(cx).update(cx, |this, _| this.load = None);
    (tmp, commander, cx)
}

fn cursor(commander: &Entity<Commander>, side: Side, cx: &VisualTestContext) -> usize {
    commander.read_with(cx, |c, _| c.panel(side).cursor())
}

#[gpui_kit::test]
fn arrow_keys_home_end_and_ctrl_home_end_move_the_cursor(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down down");
    assert_eq!(cursor(&commander, Side::Left, cx), 2);
    cx.simulate_keystrokes("up");
    assert_eq!(cursor(&commander, Side::Left, cx), 1);
    cx.simulate_keystrokes("end");
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    cx.simulate_keystrokes("home");
    assert_eq!(cursor(&commander, Side::Left, cx), 0);
    cx.simulate_keystrokes("ctrl-end");
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    cx.simulate_keystrokes("ctrl-home");
    assert_eq!(cursor(&commander, Side::Left, cx), 0);
}

#[gpui_kit::test]
fn tab_switches_the_panel_that_keys_act_on(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab down");
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Right));
    assert_eq!(cursor(&commander, Side::Right, cx), 1);
    assert_eq!(cursor(&commander, Side::Left, cx), 0);
    cx.simulate_keystrokes("tab");
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
}

#[gpui_kit::test]
fn shift_tab_also_switches_panels(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("shift-tab");
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Right));
    cx.simulate_keystrokes("shift-tab");
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
}

fn tab_state(commander: &Entity<Commander>, side: Side, cx: &VisualTestContext) -> (usize, usize) {
    commander.read_with(cx, |c, _| (c.tabs(side).count(), c.tabs(side).index()))
}

#[gpui_kit::test]
fn ctrl_t_opens_a_tab_on_the_same_folder_and_ctrl_w_closes_it(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-w");
    assert_eq!(
        tab_state(&commander, Side::Left, cx),
        (1, 0),
        "the last tab stays"
    );
    cx.simulate_keystrokes("down ctrl-t");
    assert_eq!(tab_state(&commander, Side::Left, cx), (2, 1));
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    assert_eq!(cursor(&commander, Side::Left, cx), 1);
    cx.simulate_keystrokes("ctrl-w");
    assert_eq!(tab_state(&commander, Side::Left, cx), (1, 0));
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn cmd_w_closes_a_tab_on_macos(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-t ctrl-t");
    assert_eq!(tab_state(&commander, Side::Left, cx), (3, 2));
    cx.simulate_keystrokes("cmd-w");
    assert_eq!(tab_state(&commander, Side::Left, cx), (2, 1));
    cx.simulate_keystrokes("ctrl-w");
    assert_eq!(tab_state(&commander, Side::Left, cx), (1, 0));
}

#[gpui_kit::test]
fn ctrl_tab_and_ctrl_shift_tab_cycle_the_active_sides_tabs(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-t down enter"); // the second tab enters "a"
    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(
        path(&commander, Side::Left, cx),
        tmp.path(),
        "wrapped to the first"
    );
    cx.simulate_keystrokes("ctrl-shift-tab");
    assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    assert_eq!(tab_state(&commander, Side::Right, cx), (1, 0));
}

#[gpui_kit::test]
fn a_background_tab_shows_changes_when_it_comes_to_the_front(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-t ctrl-tab");
    std::fs::write(tmp.path().join("new"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-tab");
    cx.run_until_parked();
    assert!(labels(&commander, Side::Left, cx).contains(&"new".to_string()));
}

#[gpui_kit::test]
fn the_watcher_follows_the_tab_in_front(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    // The right side shows `b`, so each watched folder is one side's.
    cx.simulate_keystrokes("tab down down enter tab");
    cx.simulate_keystrokes("ctrl-t down enter");
    let watches = |cx: &mut VisualTestContext, dir: std::path::PathBuf| {
        file_manager(cx).read_with(cx, |this, _| this.watched.contains(&Some(dir)))
    };
    assert!(watches(cx, tmp.path().join("a")));
    assert!(!watches(cx, tmp.path().to_path_buf()));
    cx.simulate_keystrokes("ctrl-tab");
    assert!(watches(cx, tmp.path().to_path_buf()));
    assert!(watches(cx, tmp.path().join("b")));
}

#[gpui_kit::test]
fn a_tab_stuck_loading_can_be_left_and_closed(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-t");
    enter_held_a(&tmp, cx);
    assert!(loading(&commander, cx));
    cx.simulate_keystrokes("ctrl-t");
    assert_eq!(
        tab_state(&commander, Side::Left, cx),
        (2, 1),
        "no copy of a loading tab"
    );
    cx.simulate_keystrokes("ctrl-tab");
    assert!(!loading(&commander, cx));
    cx.simulate_keystrokes("ctrl-tab ctrl-w");
    assert_eq!(tab_state(&commander, Side::Left, cx), (1, 0));
    assert!(!loading(&commander, cx));
    release(&tmp);
    wait_until(cx, |cx| {
        file_manager(cx).read_with(cx, |this, _| this.loads.is_empty())
    });
    assert_eq!(
        path(&commander, Side::Left, cx),
        tmp.path(),
        "the late result is dropped"
    );
}

#[gpui_kit::test]
fn enter_and_backspace_navigate(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down down enter");
    commander.read_with(cx, |c, _| {
        assert_eq!(c.panel(Side::Left).path(), tmp.path().join("b"))
    });
    cx.simulate_keystrokes("backspace");
    commander.read_with(cx, |c, _| {
        assert_eq!(c.panel(Side::Left).path(), tmp.path());
        assert_eq!(c.panel(Side::Left).cursor_entry().unwrap().label, "b");
    });
}

#[gpui_kit::test]
fn page_keys_move_by_more_than_one_row(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("pagedown");
    // The listing is shorter than a page, so the cursor lands on the last entry.
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    cx.simulate_keystrokes("pageup");
    assert_eq!(cursor(&commander, Side::Left, cx), 0);
}

#[gpui_kit::test]
fn window_title_follows_the_active_panel(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab down enter");
    let title = commander.read_with(cx, |c, _| window_title(c));
    assert_eq!(
        title,
        format!("{} - yagni-commander", tmp.path().join("a").display())
    );
    cx.simulate_keystrokes("tab");
    let title = commander.read_with(cx, |c, _| window_title(c));
    assert_eq!(title, format!("{} - yagni-commander", tmp.path().display()));
}

fn selected(commander: &Entity<Commander>, side: Side, cx: &VisualTestContext) -> Vec<String> {
    commander.read_with(cx, |c, _| {
        c.panel(side).selection().map(|e| e.label.clone()).collect()
    })
}

#[gpui_kit::test]
fn space_toggles_and_the_cursor_stays(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down space");
    assert_eq!(selected(&commander, Side::Left, cx), ["a"]);
    assert_eq!(cursor(&commander, Side::Left, cx), 1);
    cx.simulate_keystrokes("down space");
    assert_eq!(selected(&commander, Side::Left, cx), ["a", "b"]);
    cx.simulate_keystrokes("space");
    assert_eq!(selected(&commander, Side::Left, cx), ["a"], "toggled back");
    assert_eq!(cursor(&commander, Side::Left, cx), 2);
}

#[gpui_kit::test]
fn insert_selects_and_moves_down(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down insert insert");
    assert_eq!(selected(&commander, Side::Left, cx), ["a", "b"]);
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    cx.simulate_keystrokes("up insert");
    assert_eq!(selected(&commander, Side::Left, cx), ["a"]);
}

#[gpui_kit::test]
fn shift_down_toggles_the_entries_it_leaves(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down shift-down shift-down");
    assert_eq!(selected(&commander, Side::Left, cx), ["a", "b"]);
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    // Like Space: back up toggles f on, then b off.
    cx.simulate_keystrokes("shift-up shift-up");
    assert_eq!(selected(&commander, Side::Left, cx), ["a", "f"]);
}

#[gpui_kit::test]
fn shift_down_deselects_selected_entries(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-a home down shift-down shift-down");
    assert_eq!(selected(&commander, Side::Left, cx), ["f"]);
}

#[gpui_kit::test]
fn shift_end_home_and_pages_toggle_ranges(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down shift-end");
    assert_eq!(selected(&commander, Side::Left, cx), ["a", "b", "f"]);
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    cx.simulate_keystrokes("shift-home");
    assert!(selected(&commander, Side::Left, cx).is_empty());
    cx.simulate_keystrokes("shift-pagedown");
    assert_eq!(selected(&commander, Side::Left, cx), ["a", "b", "f"]);
    cx.simulate_keystrokes("shift-pageup");
    assert!(selected(&commander, Side::Left, cx).is_empty());
}

#[gpui_kit::test]
fn ctrl_a_selects_all_in_active_panel(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab ctrl-a");
    assert_eq!(selected(&commander, Side::Right, cx), ["a", "b", "f"]);
    assert!(selected(&commander, Side::Left, cx).is_empty());
}

fn path(commander: &Entity<Commander>, side: Side, cx: &VisualTestContext) -> std::path::PathBuf {
    commander.read_with(cx, |c, _| c.panel(side).path().to_path_buf())
}

#[gpui_kit::test]
fn alt_z_shows_this_directory_in_the_other_panel(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down enter alt-z");
    assert_eq!(path(&commander, Side::Right, cx), tmp.path().join("a"));
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
}

#[gpui_kit::test]
fn ctrl_u_swaps_panels(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down enter ctrl-u");
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    assert_eq!(path(&commander, Side::Right, cx), tmp.path().join("a"));
}

#[gpui_kit::test]
fn ctrl_r_reloads(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    std::fs::write(tmp.path().join("new"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    let has_new = commander.read_with(cx, |c, _| {
        c.panel(Side::Left)
            .entries()
            .iter()
            .any(|e| e.label == "new")
    });
    assert!(has_new);
}

fn search(commander: &Entity<Commander>, cx: &VisualTestContext) -> Option<String> {
    commander.read_with(cx, |c, _| c.search().map(str::to_owned))
}

#[gpui_kit::test]
fn typing_jumps_to_matching_name_and_ignores_misses(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("b");
    assert_eq!(cursor(&commander, Side::Left, cx), 2);
    cx.simulate_keystrokes("x");
    assert_eq!(
        cursor(&commander, Side::Left, cx),
        2,
        "no name starts with bx"
    );
    assert_eq!(search(&commander, cx).as_deref(), Some("b"));
    cx.simulate_keystrokes("escape f");
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    cx.simulate_keystrokes("home");
    assert_eq!(search(&commander, cx), None, "other keys end the search");
}

#[gpui_kit::test]
fn up_and_down_end_the_search_and_move_from_the_match(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    std::fs::create_dir(tmp.path().join("bb")).unwrap();
    std::fs::write(tmp.path().join("b.txt"), b"").unwrap();
    // .., a, b, bb, b.txt, f
    cx.simulate_keystrokes("ctrl-r b b");
    assert_eq!(cursor(&commander, Side::Left, cx), 3);
    cx.simulate_keystrokes("down");
    assert_eq!(search(&commander, cx), None, "Down ends the search");
    assert_eq!(cursor(&commander, Side::Left, cx), 4, "the entry after bb");
    cx.simulate_keystrokes("b down");
    assert_eq!(cursor(&commander, Side::Left, cx), 3, "the entry after b");
    cx.simulate_keystrokes("f up");
    assert_eq!(search(&commander, cx), None, "Up ends the search");
    assert_eq!(cursor(&commander, Side::Left, cx), 4, "the entry before f");
}

#[gpui_kit::test]
fn right_and_left_step_through_search_matches(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    std::fs::create_dir(tmp.path().join("bb")).unwrap();
    std::fs::write(tmp.path().join("b.txt"), b"").unwrap();
    // .., a, b, bb, b.txt, f
    cx.simulate_keystrokes("ctrl-r right left");
    assert_eq!(cursor(&commander, Side::Left, cx), 0, "no search: nothing");
    cx.simulate_keystrokes("b");
    assert_eq!(cursor(&commander, Side::Left, cx), 2);
    cx.simulate_keystrokes("right");
    assert_eq!(cursor(&commander, Side::Left, cx), 3, "the folder bb");
    cx.simulate_keystrokes("right");
    assert_eq!(cursor(&commander, Side::Left, cx), 4, "on to the file");
    cx.simulate_keystrokes("right");
    assert_eq!(cursor(&commander, Side::Left, cx), 2, "wraps");
    cx.simulate_keystrokes("left");
    assert_eq!(cursor(&commander, Side::Left, cx), 4, "wraps back");
    assert_eq!(
        search(&commander, cx).as_deref(),
        Some("b"),
        "the search stays open"
    );
    cx.simulate_keystrokes("b right");
    assert_eq!(cursor(&commander, Side::Left, cx), 3, "only bb matches bb");
    cx.simulate_keystrokes("down");
    assert_eq!(search(&commander, cx), None, "Down still ends it");
    assert_eq!(cursor(&commander, Side::Left, cx), 4);
}

#[test]
fn the_hint_shows_the_search_keys_while_searching() {
    assert!(super::hint_text(false).starts_with("Tab switch"));
    assert!(super::hint_text(true).starts_with("←→ previous/next match"));
}

#[gpui_kit::test]
fn backspace_shortens_the_search_before_going_up(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down enter");
    let inside = tmp.path().join("a");
    std::fs::write(inside.join("xy"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-r x y backspace");
    assert_eq!(search(&commander, cx).as_deref(), Some("x"));
    cx.simulate_keystrokes("backspace");
    assert_eq!(search(&commander, cx), None);
    assert_eq!(path(&commander, Side::Left, cx), inside, "still here");
    cx.simulate_keystrokes("backspace");
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
}

#[gpui_kit::test]
fn dot_starts_a_search_for_hidden_files(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-. . d");
    let label = commander.read_with(cx, |c, _| {
        c.panel(Side::Left).cursor_entry().unwrap().label.clone()
    });
    assert_eq!(label, ".dot");
}

#[gpui_kit::test]
fn f4_without_editor_does_not_crash(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down f4");
    cx.run_until_parked();
    // The error box takes the keyboard until dismissed.
    cx.simulate_keystrokes("down escape");
    cx.run_until_parked();
    assert_eq!(cursor(&commander, Side::Left, cx), 1);
    cx.simulate_keystrokes("down");
    assert_eq!(cursor(&commander, Side::Left, cx), 2);
}

#[gpui_kit::test]
fn f7_creates_directory_from_dialog(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    cx.simulate_input("made/deep");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(tmp.path().join("made/deep").is_dir());
    let under_cursor = commander.read_with(cx, |c, _| {
        c.panel(Side::Left).cursor_entry().unwrap().label.clone()
    });
    assert_eq!(under_cursor, "made");
    // Focus is back on the panels.
    cx.simulate_keystrokes("home");
    assert_eq!(cursor(&commander, Side::Left, cx), 0);
}

#[gpui_kit::test]
fn f2_replaces_preselected_name_and_escape_cancels(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    std::fs::write(tmp.path().join("notes.txt"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-r n f2");
    cx.run_until_parked();
    cx.simulate_input("ideas");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(tmp.path().join("ideas.txt").exists());

    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    cx.simulate_input("other");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(tmp.path().join("ideas.txt").exists());
    assert!(!tmp.path().join("other.txt").exists());
}

#[gpui_kit::test]
fn f2_onto_existing_name_keeps_both(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("down f2");
    cx.run_until_parked();
    cx.simulate_input("b");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(tmp.path().join("a").is_dir());
    assert!(tmp.path().join("b").is_dir());
}

#[gpui_kit::test]
fn enter_submits_a_prompt_exactly_once(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let view = file_manager(cx);
    let submits = std::rc::Rc::new(std::cell::Cell::new(0));
    view.update_in(cx, |this, window, cx| {
        let submits = submits.clone();
        this.prompt_name(
            commands::Prompt {
                title: "Test",
                error_title: "Test failed",
                initial: "value",
                selection: 0..0,
                width: super::commands::PROMPT_WIDTH,
            },
            std::rc::Rc::new(move |_, _, _, _| {
                submits.set(submits.get() + 1);
                Ok(())
            }),
            window,
            cx,
        );
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(submits.get(), 1);
}

fn dialog_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        use gpui_kit::component::WindowExt;
        window.has_active_dialog(cx)
    })
}

#[gpui_kit::test]
fn errors_stay_until_dismissed_then_prompt_can_be_corrected(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("down f2");
    cx.run_until_parked();
    cx.simulate_input("b");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    // Still there long after a toast would have faded.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(30));
    cx.run_until_parked();
    assert!(dialog_open(cx), "error box is showing");

    // Dismiss the error; the prompt is still open with focus, so the name
    // can be corrected and submitted.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(dialog_open(cx), "rename prompt is still open");
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("fixed");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let names: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(!dialog_open(cx), "dialog still open; entries: {names:?}");
    assert!(tmp.path().join("fixed").is_dir());
    assert!(tmp.path().join("b").is_dir());
}

#[gpui_kit::test]
fn escape_on_error_also_returns_to_the_prompt(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("down f2");
    cx.run_until_parked();
    cx.simulate_input("b");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(dialog_open(cx), "only the error box closed");
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("c");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert!(tmp.path().join("c").is_dir());
}

#[gpui_kit::test]
fn ctrl_dot_toggles_hidden_files_in_both_panels_and_remembers_it(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    let labels = |cx: &VisualTestContext, side| -> Vec<String> {
        commander.read_with(cx, |c, _| {
            c.panel(side)
                .entries()
                .iter()
                .map(|e| e.label.clone())
                .collect()
        })
    };
    let remembered =
        |cx: &mut VisualTestContext| cx.update(|_, cx| cx.global::<AppState>().state.show_hidden);
    assert_eq!(labels(cx, Side::Left), ["..", "a", "b", "f"]);

    cx.simulate_keystrokes("ctrl-.");
    assert_eq!(labels(cx, Side::Left), ["..", "a", "b", ".dot", "f"]);
    assert_eq!(labels(cx, Side::Right), ["..", "a", "b", ".dot", "f"]);
    assert!(remembered(cx));

    cx.simulate_keystrokes("ctrl-.");
    assert_eq!(labels(cx, Side::Right), ["..", "a", "b", "f"]);
    assert!(!remembered(cx));
}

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

#[gpui_kit::test]
fn shift_f4_creates_the_file_and_opens_the_editor(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    set_editor("true", cx); // exits at once, like a detached GUI editor
    cx.simulate_keystrokes("shift-f4");
    cx.run_until_parked();
    cx.simulate_input("todo.md");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert!(tmp.path().join("todo.md").is_file());
    let under_cursor = commander.read_with(cx, |c, _| {
        c.panel(Side::Left).cursor_entry().unwrap().label.clone()
    });
    assert_eq!(under_cursor, "todo.md");
}

#[gpui_kit::test]
fn shift_f4_without_editor_shows_an_error_instead_of_a_prompt(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("shift-f4");
    cx.run_until_parked();
    assert!(dialog_open(cx), "error box");
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert!(!tmp.path().join("x").exists());
}

fn file_manager(cx: &mut VisualTestContext) -> Entity<FileManager> {
    cx.update(|window, cx| {
        window
            .root::<gpui_kit::base::Root>()
            .flatten()
            .unwrap()
            .read(cx)
            .view()
            .clone()
            .downcast::<FileManager>()
            .unwrap()
    })
}

/// Lets the job's worker thread and the polling timer run until `done`.
fn wait_until(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) {
    for _ in 0..400 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("timed out");
}

fn job_running(cx: &mut VisualTestContext) -> bool {
    let view = file_manager(cx);
    view.read_with(cx, |this, _| this.job.is_some())
}

/// Right panel in `a`, left cursor on `f`.
fn open_with_target(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
    let (tmp, commander, cx) = open(cx);
    std::fs::write(tmp.path().join("f"), b"new").unwrap();
    cx.simulate_keystrokes("tab down enter tab end");
    (tmp, commander, cx)
}

#[gpui_kit::test]
fn f5_copies_to_the_other_panel(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open_with_target(cx);
    cx.simulate_keystrokes("space f5");
    cx.run_until_parked();
    assert!(dialog_open(cx), "destination prompt");
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert!(!dialog_open(cx));
    assert_eq!(std::fs::read(tmp.path().join("a/f")).unwrap(), b"new");
    assert!(tmp.path().join("f").exists());
    assert!(
        selected(&commander, Side::Left, cx).is_empty(),
        "copied, so deselected"
    );
    let right: Vec<_> = commander.read_with(cx, |c, _| {
        c.panel(Side::Right)
            .entries()
            .iter()
            .map(|e| e.label.clone())
            .collect()
    });
    assert_eq!(right, ["..", "f"], "reloaded");
}

#[gpui_kit::test]
fn f6_moves_the_selection_to_a_typed_directory(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    cx.simulate_keystrokes("space f6");
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx)
    });
    cx.simulate_input("b");
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert!(tmp.path().join("b/f").exists());
    assert!(!tmp.path().join("f").exists());
}

#[gpui_kit::test]
fn conflicts_are_asked_escape_cancels_and_enter_overwrites(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    std::fs::write(tmp.path().join("a/f"), b"old").unwrap();
    for (key, expected) in [("escape", "old"), ("enter", "new")] {
        cx.simulate_keystrokes("f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, dialog_open);
        assert!(job_running(cx), "waiting for the answer");
        cx.simulate_keystrokes(key);
        wait_until(cx, |cx| !job_running(cx));
        cx.run_until_parked();
        assert!(!dialog_open(cx), "progress closed after {key}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("a/f")).unwrap(),
            expected,
            "{key}"
        );
    }
}

#[gpui_kit::test]
fn f5_to_the_same_directory_is_refused_in_the_prompt(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("end f5");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(dialog_open(cx), "error box");
    assert!(!job_running(cx));
    cx.simulate_keystrokes("escape escape");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 4);
}

#[gpui_kit::test]
fn f5_on_one_file_can_rename_the_copy(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    cx.simulate_keystrokes("f5");
    cx.run_until_parked();
    // The name is preselected: typing replaces it.
    cx.simulate_input("g");
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert_eq!(std::fs::read(tmp.path().join("a/g")).unwrap(), b"new");
    assert!(!tmp.path().join("a/f").exists());
}

#[gpui_kit::test]
fn f6_on_one_file_into_new_folders(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    cx.simulate_keystrokes("f6");
    cx.run_until_parked();
    cx.simulate_input("x/y/g");
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert_eq!(std::fs::read(tmp.path().join("a/x/y/g")).unwrap(), b"new");
    assert!(!tmp.path().join("f").exists());
}

#[gpui_kit::test]
fn f5_on_one_folder_copies_it_under_a_new_name(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    std::fs::write(tmp.path().join("b/inner"), b"i").unwrap();
    // Left on b, right panel in a.
    cx.simulate_keystrokes("tab down enter tab down down f5");
    cx.run_until_parked();
    cx.simulate_input("copied");
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert_eq!(
        std::fs::read(tmp.path().join("a/copied/inner")).unwrap(),
        b"i"
    );
}

#[gpui_kit::test]
fn f5_on_many_keeps_names(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    std::fs::write(tmp.path().join("g"), b"g").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    // Select f and g (the last two entries).
    cx.simulate_keystrokes("end space up space f5");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert!(tmp.path().join("a/f").exists());
    assert!(tmp.path().join("a/g").exists());
}

#[gpui_kit::test]
fn f8_and_delete_ask_before_trashing(cx: &mut TestAppContext) {
    // Never confirm here: that would use the real trash.
    let (tmp, _commander, cx) = open(cx);
    for key in ["f8", "delete"] {
        cx.simulate_keystrokes(&format!("end {key}"));
        cx.run_until_parked();
        assert!(dialog_open(cx), "{key} asks");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(tmp.path().join("f").exists());
    }
    cx.simulate_keystrokes("home f8");
    cx.run_until_parked();
    assert!(!dialog_open(cx), "nothing to trash on ..");
}

/// F5 of `f` onto an existing `a/f`, up to the conflict dialog.
fn conflict(tmp: &tempfile::TempDir, cx: &mut VisualTestContext) {
    std::fs::write(tmp.path().join("a/f"), b"old").unwrap();
    cx.simulate_keystrokes("f5");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_until(cx, dialog_open);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn conflict_buttons_follow_arrows_tab_space_and_enter(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    let target = tmp.path().join("a/f");
    // Buttons: Overwrite (selected), Overwrite all, Skip, Skip all, Cancel.
    for (keys, expected) in [
        ("enter", "new"),
        ("left enter", "new"),
        ("right right enter", "old"),
        ("tab tab space", "old"),
        ("right right right right enter", "old"),
        (
            "right right right right right left left left left enter",
            "new",
        ),
        ("tab tab shift-tab shift-tab space", "new"),
    ] {
        conflict(&tmp, cx);
        cx.simulate_keystrokes(keys);
        wait_until(cx, |cx| !job_running(cx));
        cx.run_until_parked();
        assert!(!dialog_open(cx), "{keys}");
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            expected,
            "{keys}"
        );
    }
}

#[gpui_kit::test]
fn conflict_alt_letters_press_their_buttons(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    let target = tmp.path().join("a/f");
    for (keys, expected) in [("alt-s", "old"), ("alt-a", "new")] {
        conflict(&tmp, cx);
        cx.simulate_keystrokes(keys);
        wait_until(cx, |cx| !job_running(cx));
        cx.run_until_parked();
        assert!(!dialog_open(cx), "{keys}");
        let got = std::fs::read_to_string(&target).unwrap();
        assert_eq!(got, expected, "{keys}");
    }
}

/// Finder's keys, only in the macOS keymap: they ask first, like F8.
#[gpui_kit::test]
fn cmd_backspace_trashes_and_alt_cmd_backspace_deletes_on_macos(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    if !cfg!(target_os = "macos") {
        cx.simulate_keystrokes("end cmd-backspace alt-cmd-backspace");
        assert!(!dialog_open(cx), "not on Linux");
    }
    cx.update(|_, cx| crate::actions::bind_keys_for(cx, true));
    for (key, button) in [
        ("cmd-backspace", "button-Move to trash"),
        ("alt-cmd-backspace", "button-Delete"),
    ] {
        cx.simulate_keystrokes("end");
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert!(dialog_open(cx), "{key}");
        assert!(cx.debug_bounds(button).is_some(), "{key}: {button}");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
    }
    // Finder's Empty Trash stays unbound, and a bare Backspace goes up.
    cx.simulate_keystrokes("shift-cmd-backspace");
    assert!(!dialog_open(cx));
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    // In a prompt's text field it is the field's key.
    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    cx.simulate_input("x");
    cx.simulate_keystrokes("cmd-backspace escape");
    cx.run_until_parked();
    assert!(!dialog_open(cx), "no question behind the prompt");
    cx.simulate_keystrokes("backspace");
    assert_eq!(
        Some(path(&commander, Side::Left, cx).as_path()),
        tmp.path().parent()
    );
    assert!(tmp.path().join("f").exists());
}

#[gpui_kit::test]
fn f8_left_then_enter_cancels(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("end f8");
    cx.run_until_parked();
    cx.simulate_keystrokes("left enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert!(!job_running(cx));
    assert!(tmp.path().join("f").exists());
}

#[gpui_kit::test]
fn prompt_arrows_edit_text_and_tab_reaches_the_buttons(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    cx.simulate_input("ab");
    cx.simulate_keystrokes("left");
    cx.simulate_input("X");
    cx.simulate_keystrokes("tab left enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx), "Cancel closed it");
    assert!(!tmp.path().join("aXb").exists());

    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    cx.simulate_input("ab");
    cx.simulate_keystrokes("left");
    cx.simulate_input("X");
    cx.simulate_keystrokes("tab tab enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert!(
        tmp.path().join("aXb").is_dir(),
        "Tab lands on Cancel, then OK"
    );
    // Focus is back on the panels.
    cx.simulate_keystrokes("home");
    assert_eq!(cursor(&commander_of(cx), Side::Left, cx), 0);
}

/// Runs a freshly written script once, in `dir`, so the app's exec of it
/// can't fail: a thread of another test may fork while the script is still
/// open for writing, and its exec then fails with "text file busy" until
/// that child has exec'd.
fn warm_up(script: &std::path::Path, dir: &std::path::Path) {
    for _ in 0..200 {
        match std::process::Command::new(script)
            .arg("warm-up")
            .current_dir(dir)
            .status()
        {
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(5))
            }
            _ => break,
        }
    }
}

/// An executable script at `script` that writes its first argument to
/// `out`, for a stand-in editor or opener. The text is renamed into place,
/// so a test that sees `out` sees it whole. Warmed up (see `warm_up`), with
/// the warm-up's `out` removed again.
fn recording_script(script: &std::path::Path, out: &std::path::Path) {
    let text = format!(
        "#!/bin/sh\necho \"$1\" > '{0}.part' && mv '{0}.part' '{0}'\n",
        out.display()
    );
    std::fs::write(script, text).unwrap();
    std::fs::set_permissions(script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    warm_up(script, script.parent().unwrap());
    let _ = std::fs::remove_file(out);
}

fn commander_of(cx: &mut VisualTestContext) -> Entity<Commander> {
    let view = file_manager(cx);
    view.read_with(cx, |this, _| this.commander.clone())
}

// Mouse. Elements are found by their `debug_selector` (see panel_view.rs).

fn bounds(
    cx: &mut VisualTestContext,
    selector: String,
) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(selector.leak())
}

/// Draws the window until scroll requests have taken effect (a test
/// window draws only when asked), then whether `row` lies inside `list`.
fn shown_in(cx: &mut VisualTestContext, row: &str, list: &str) -> bool {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let row = bounds(cx, row.to_owned()).unwrap_or_else(|| panic!("{row} not drawn"));
    let list = bounds(cx, list.to_owned()).unwrap_or_else(|| panic!("{list} not drawn"));
    row.top() >= list.top() && row.bottom() <= list.bottom()
}

/// A long list: `rows` (a `scroll_area`) reaches the right edge of `frame`,
/// up to its border, and the scrollbar lies between that and `row`.
fn assert_scrollbar_at_edge(cx: &mut VisualTestContext, row: &str, rows: &str, frame: &str) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let width = cx.update(|_, cx| crate::scroll_area::scrollbar_width(cx));
    let mut right = |selector: &str| {
        bounds(cx, selector.to_owned())
            .unwrap_or_else(|| panic!("{selector} not drawn"))
            .right()
    };
    assert_eq!(right(rows), right(frame) - px(1.0), "{rows} in {frame}");
    assert_eq!(right(row), right(rows) - width, "{row} in {rows}");
}

/// Whether `selector` lies inside the window.
fn inside_window(cx: &mut VisualTestContext, selector: &str) -> bool {
    let shown = bounds(cx, selector.to_owned()).unwrap_or_else(|| panic!("{selector} not drawn"));
    let window = cx.update(|window, _| window.viewport_size());
    shown.top() >= px(0.0) && shown.bottom() <= window.height
}

fn center(cx: &mut VisualTestContext, selector: &str) -> gpui_kit::Point<gpui_kit::Pixels> {
    bounds(cx, selector.to_owned())
        .unwrap_or_else(|| panic!("{selector} not drawn"))
        .center()
}

/// Moves the mouse onto `selector`, no button pressed.
fn hover(cx: &mut VisualTestContext, selector: &str) {
    let position = center(cx, selector);
    cx.simulate_mouse_move(position, None, gpui_kit::Modifiers::none());
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, selector: &str, click_count: usize) {
    let position = center(cx, selector);
    click_at(cx, position, click_count);
}

fn click_at(
    cx: &mut VisualTestContext,
    position: gpui_kit::Point<gpui_kit::Pixels>,
    click_count: usize,
) {
    let modifiers = gpui_kit::Modifiers::default();
    let button = gpui_kit::MouseButton::Left;
    cx.simulate_event(gpui_kit::MouseDownEvent {
        position,
        modifiers,
        button,
        click_count,
        first_mouse: false,
    });
    cx.simulate_event(gpui_kit::MouseUpEvent {
        position,
        modifiers,
        button,
        click_count,
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn clicking_a_row_moves_the_cursor_and_activates_that_panel(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    click(cx, "row-right-2", 1);
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Right));
    assert_eq!(cursor(&commander, Side::Right, cx), 2);
    assert_eq!(cursor(&commander, Side::Left, cx), 0);
    // Keys now act on the clicked panel.
    cx.simulate_keystrokes("down");
    assert_eq!(cursor(&commander, Side::Right, cx), 3);
}

#[gpui_kit::test]
fn both_sides_draw_a_tab_header_even_with_one_tab(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    assert!(bounds(cx, "tab-left-0".into()).is_some());
    assert!(bounds(cx, "tab-right-0".into()).is_some());
    assert!(bounds(cx, "tab-left-1".into()).is_none());
    cx.simulate_keystrokes("ctrl-t");
    assert!(bounds(cx, "tab-left-1".into()).is_some());
}

#[gpui_kit::test]
fn the_tab_header_sits_above_the_path_header(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let tab = bounds(cx, "tab-left-0".into()).unwrap();
    let header = bounds(cx, "header-left-Name".into()).unwrap();
    assert!(tab.bottom() <= header.top());
}

#[gpui_kit::test]
fn the_first_tab_lines_up_with_the_panels_left_edge(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    for side in ["left", "right"] {
        let tab = bounds(cx, format!("tab-{side}-0")).unwrap();
        // Rows sit inside the panel's 1 px border.
        let row = bounds(cx, format!("row-{side}-0")).unwrap();
        let gap = f32::from(row.left()) - f32::from(tab.left());
        assert!((0.0..=1.0).contains(&gap), "{side}: {gap}");
    }
}

#[gpui_kit::test]
fn the_path_header_starts_with_a_folder_glyph_while_icons_are_on(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    assert!(bounds(cx, "pwd-left".into()).is_some());
    assert!(bounds(cx, "pwd-right".into()).is_some());
    let pwd = bounds(cx, "pwd-left".into()).unwrap();
    let tab = bounds(cx, "tab-left-0".into()).unwrap();
    let names = bounds(cx, "header-left-Name".into()).unwrap();
    assert!(
        pwd.top() >= tab.bottom() && pwd.bottom() <= names.top(),
        "in the path header"
    );
    commander.update(cx, |c, cx| {
        c.set_icons(false);
        cx.notify();
    });
    assert!(bounds(cx, "pwd-left".into()).is_none());
}

#[gpui_kit::test]
fn clicking_a_tab_brings_it_and_its_side_to_the_front(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-t down enter tab"); // left: [root, a]; right active
    click(cx, "tab-left-0", 1);
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
    assert_eq!(tab_state(&commander, Side::Left, cx), (2, 0));
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
}

#[gpui_kit::test]
fn tabs_shrink_evenly_to_fit(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let one = bounds(cx, "tab-left-0".into()).unwrap();
    // Twelve tabs: more than fit at full width in a test window, few enough
    // that each still has room for its padding.
    for _ in 0..11 {
        cx.simulate_keystrokes("ctrl-t");
    }
    let first = bounds(cx, "tab-left-0".into()).unwrap();
    let last = bounds(cx, "tab-left-11".into()).unwrap();
    let rows = bounds(cx, "row-left-0".into()).unwrap();
    assert!(
        last.right() <= rows.right() + gpui_kit::px(1.0),
        "nothing overflows"
    );
    assert!(first.size.width < one.size.width, "they shrank");
    let (a, b) = (f32::from(first.size.width), f32::from(last.size.width));
    assert!((a - b).abs() < 1.0, "evenly");
}

#[gpui_kit::test]
fn double_click_opens_a_directory_and_goes_up_on_parent(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    click(cx, "row-left-1", 2);
    assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    click(cx, "row-left-0", 2);
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
}

#[gpui_kit::test]
fn clicking_a_header_sorts_and_clicking_again_reverses(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    let sort = |cx: &VisualTestContext| commander.read_with(cx, |c, _| c.panel(Side::Right).sort());
    click(cx, "header-right-Size", 1);
    let first = sort(cx);
    assert_eq!(first.key, yagni_commander_core::SortKey::Size);
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Right));
    click(cx, "header-right-Size", 1);
    assert_eq!(sort(cx).descending, !first.descending);
    click(cx, "header-right-Name", 1);
    assert_eq!(sort(cx).key, yagni_commander_core::SortKey::Name);
}

#[gpui_kit::test]
fn wheel_scrolls_the_list_without_moving_the_cursor(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    for i in 0..200 {
        std::fs::write(tmp.path().join(format!("file{i:03}")), b"").unwrap();
    }
    cx.simulate_keystrokes("ctrl-r");
    assert!(bounds(cx, "row-left-0".into()).is_some());
    let position = center(cx, "row-left-3");
    cx.simulate_event(gpui_kit::ScrollEvent {
        position,
        delta: gpui_kit::ScrollDelta::Lines(gpui_kit::point(0.0, -60.0)),
        ..Default::default()
    });
    assert!(
        bounds(cx, "row-left-0".into()).is_none(),
        "first rows scrolled away"
    );
    assert_eq!(cursor(&commander, Side::Left, cx), 0);
}

#[gpui_kit::test]
fn a_reload_shifting_the_cursor_keeps_a_wheel_scrolled_view(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    for i in 0..200 {
        std::fs::write(tmp.path().join(format!("file{i:03}")), b"").unwrap();
    }
    cx.simulate_keystrokes("ctrl-r end");
    assert!(
        bounds(cx, "row-left-0".into()).is_none(),
        "the cursor at the end"
    );
    let position = center(cx, "row-left-190");
    cx.simulate_event(gpui_kit::ScrollEvent {
        position,
        delta: gpui_kit::ScrollDelta::Lines(gpui_kit::point(0.0, 400.0)),
        ..Default::default()
    });
    assert!(
        bounds(cx, "row-left-0".into()).is_some(),
        "scrolled to the top"
    );
    // Entries before the cursor's: its index changes, its entry doesn't.
    std::fs::write(tmp.path().join("aaa"), b"").unwrap();
    changed(cx, Side::Left);
    assert_eq!(
        commander.read_with(cx, |c, _| c
            .panel(Side::Left)
            .cursor_entry()
            .unwrap()
            .label
            .clone()),
        "file199"
    );
    assert!(bounds(cx, "row-left-0".into()).is_some(), "the view stays");
    // A cursor in view is followed.
    cx.simulate_keystrokes("home");
    std::fs::write(tmp.path().join("aab"), b"").unwrap();
    changed(cx, Side::Left);
    assert!(bounds(cx, "row-left-0".into()).is_some());
}

/// Many folders, the view at the end and the cursor on its top row: where
/// `Nearest` from another folder's view would put it at the bottom edge.
fn cursor_at_the_top_of_a_scrolled_view(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Commander>,
    &mut VisualTestContext,
    gpui_kit::Pixels,
) {
    let (tmp, commander, cx) = open(cx);
    for i in 0..200 {
        std::fs::create_dir(tmp.path().join(format!("dir{i:03}"))).unwrap();
    }
    cx.simulate_keystrokes("ctrl-r end");
    let rows = file_manager(cx)
        .read_with(cx, |fm, cx| fm.left.read(cx).visible_rows(cx))
        .unwrap();
    for _ in 1..rows {
        cx.simulate_keystrokes("up");
    }
    let at = cursor(&commander, Side::Left, cx);
    let top = bounds(cx, format!("row-left-{at}")).unwrap().top();
    let list = bounds(cx, "list-left".into()).unwrap().top();
    assert!(top - list < gpui_kit::px(22.0), "on the top row");
    (tmp, commander, cx, top)
}

#[gpui_kit::test]
fn going_up_shows_the_parent_as_it_was(cx: &mut TestAppContext) {
    let (_tmp, commander, cx, top) = cursor_at_the_top_of_a_scrolled_view(cx);
    let at = cursor(&commander, Side::Left, cx);
    cx.simulate_keystrokes("enter");
    assert!(
        bounds(cx, "row-left-0".into()).is_some(),
        "the child at its top"
    );
    cx.simulate_keystrokes("backspace");
    assert_eq!(cursor(&commander, Side::Left, cx), at);
    assert_eq!(bounds(cx, format!("row-left-{at}")).unwrap().top(), top);
}

#[gpui_kit::test]
fn a_restored_view_scrolls_normally_afterwards(cx: &mut TestAppContext) {
    let (_tmp, commander, cx, _top) = cursor_at_the_top_of_a_scrolled_view(cx);
    let at = cursor(&commander, Side::Left, cx);
    cx.simulate_keystrokes("enter backspace");
    // Scroll up past the restored view, then come back down into it: the
    // view must not snap back to where it was restored.
    for _ in 0..5 {
        cx.simulate_keystrokes("up");
    }
    let first = bounds(cx, format!("row-left-{}", at - 5)).unwrap().top();
    for _ in 0..6 {
        cx.simulate_keystrokes("down");
    }
    assert_eq!(cursor(&commander, Side::Left, cx), at + 1);
    assert_eq!(
        bounds(cx, format!("row-left-{}", at - 5)).map(|b| b.top()),
        Some(first)
    );
}

#[gpui_kit::test]
fn switching_tabs_shows_each_as_it_was(cx: &mut TestAppContext) {
    let (_tmp, commander, cx, top) = cursor_at_the_top_of_a_scrolled_view(cx);
    let at = cursor(&commander, Side::Left, cx);
    cx.simulate_keystrokes("ctrl-t home");
    assert!(bounds(cx, "row-left-0".into()).is_some());
    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(cursor(&commander, Side::Left, cx), at);
    assert_eq!(bounds(cx, format!("row-left-{at}")).unwrap().top(), top);
}

#[gpui_kit::test]
fn dragging_the_divider_resizes_the_panels(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let before = bounds(cx, "row-left-0".into()).unwrap().size.width;
    let start = center(cx, "divider");
    let target = gpui_kit::point(start.x / 2.0, start.y);
    let modifiers = gpui_kit::Modifiers::default();
    let left = gpui_kit::MouseButton::Left;
    cx.simulate_mouse_down(start, left, modifiers);
    cx.simulate_mouse_move(target, left, modifiers);
    cx.simulate_mouse_up(target, left, modifiers);
    let after = bounds(cx, "row-left-0".into()).unwrap().size.width;
    assert!(after < before * 0.7, "{before:?} -> {after:?}");
    // Released: further moves change nothing.
    cx.simulate_mouse_move(start, None, modifiers);
    assert_eq!(bounds(cx, "row-left-0".into()).unwrap().size.width, after);
}

fn drag_divider_to(cx: &mut VisualTestContext, x: f32) {
    let start = center(cx, "divider");
    let target = gpui_kit::point(gpui_kit::px(x), start.y);
    let modifiers = gpui_kit::Modifiers::default();
    let left = gpui_kit::MouseButton::Left;
    cx.simulate_mouse_down(start, left, modifiers);
    cx.simulate_mouse_move(target, left, modifiers);
    cx.simulate_mouse_up(target, left, modifiers);
}

#[gpui_kit::test]
fn a_narrow_panel_drops_optional_columns_before_name(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let shown = |cx: &mut VisualTestContext, side: &str| {
        ["Modified", "Owner", "Permissions"]
            .into_iter()
            .filter(|key| bounds(cx, format!("header-{side}-{key}")).is_some())
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(cx, "left"), ["Modified", "Owner", "Permissions"]);
    let start = center(cx, "divider").x;

    // About 370 px: Name, Size and Modified fit, Owner and Permissions don't.
    drag_divider_to(cx, 380.0);
    assert_eq!(shown(cx, "left"), ["Modified"]);
    let name = bounds(cx, "header-left-Name".into()).unwrap().size.width;
    assert!(
        name >= gpui_kit::px(crate::columns::NAME_MIN_WIDTH),
        "{name:?}"
    );
    // The rows follow the header.
    assert!(bounds(cx, "row-left-0".into()).is_some());
    assert_eq!(shown(cx, "right"), ["Modified", "Owner", "Permissions"]);

    // Far left: Name and Size only.
    drag_divider_to(cx, 60.0);
    assert!(shown(cx, "left").is_empty());
    assert!(bounds(cx, "header-left-Size".into()).is_some());

    // Back: they all return.
    drag_divider_to(cx, f32::from(start));
    assert_eq!(shown(cx, "left"), ["Modified", "Owner", "Permissions"]);
}

#[gpui_kit::test]
fn the_right_panel_drops_columns_too(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let panels = bounds(cx, "list-right".into()).unwrap();
    drag_divider_to(cx, f32::from(panels.right()) - 380.0);
    assert!(bounds(cx, "header-right-Modified".into()).is_some());
    assert!(bounds(cx, "header-right-Owner".into()).is_none());
    assert!(bounds(cx, "header-left-Permissions".into()).is_some());
}

// Jobs with a fake trash: deletes, but first waits while a file named `hold`
// exists next to the entry, so a test can keep a job running.

fn held_trash(path: &std::path::Path) -> Result<(), String> {
    let hold = path.parent().unwrap().join("hold");
    let start = std::time::Instant::now();
    while hold.exists() && start.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    std::fs::remove_dir_all(path)
        .or_else(|_| std::fs::remove_file(path))
        .map_err(|e| e.to_string())
}

fn use_fake_trash(cx: &mut VisualTestContext) {
    let view = file_manager(cx);
    view.update(cx, |this, _| this.trash = held_trash);
}

fn progress_open(cx: &mut VisualTestContext) -> bool {
    let view = file_manager(cx);
    view.read_with(cx, |this, _| {
        this.job.as_ref().is_some_and(|j| j.progress_open())
    })
}

#[gpui_kit::test]
fn f8_confirmed_trashes_the_selection(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    use_fake_trash(cx);
    cx.simulate_keystrokes("down insert insert f8");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert!(!dialog_open(cx));
    assert!(!tmp.path().join("a").exists() && !tmp.path().join("b").exists());
    assert!(tmp.path().join("f").exists());
    let labels: Vec<_> = commander.read_with(cx, |c, _| {
        c.panel(Side::Left)
            .entries()
            .iter()
            .map(|e| e.label.clone())
            .collect()
    });
    assert_eq!(labels, ["..", "f"], "reloaded");
}

#[gpui_kit::test]
fn slow_job_shows_progress_and_cancel_stops_it(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    use_fake_trash(cx);
    std::fs::write(tmp.path().join("hold"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-a f8");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_until(cx, progress_open);
    assert!(dialog_open(cx) && job_running(cx));
    // The progress dialog's only button, Cancel, is selected.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let cancelling =
        file_manager(cx).read_with(cx, |this, cx| this.job.as_ref().unwrap().cancelling(cx));
    assert!(cancelling);
    assert!(job_running(cx), "waits for the worker to stop");
    std::fs::remove_file(tmp.path().join("hold")).unwrap();
    wait_until(cx, |cx| !job_running(cx));
    assert!(!dialog_open(cx), "progress closed");
    // The first entry was being trashed when Cancel came; the rest were left.
    let left = ["a", "b", "f"]
        .iter()
        .filter(|n| tmp.path().join(n).exists())
        .count();
    assert_eq!(left, 2);
}

#[gpui_kit::test]
fn escape_on_the_progress_dialog_cancels_too(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    use_fake_trash(cx);
    std::fs::write(tmp.path().join("hold"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-a f8");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_until(cx, progress_open);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(dialog_open(cx), "stays until the worker stops");
    std::fs::remove_file(tmp.path().join("hold")).unwrap();
    wait_until(cx, |cx| !job_running(cx));
    assert!(!dialog_open(cx));
    assert!(tmp.path().join("f").exists());
}

#[gpui_kit::test]
fn a_second_job_is_refused_while_one_runs(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    use_fake_trash(cx);
    std::fs::write(tmp.path().join("hold"), b"").unwrap();
    cx.simulate_keystrokes("down f8");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    // Before the progress dialog opens, the panels still take keys.
    cx.simulate_keystrokes("down f8");
    cx.run_until_parked();
    assert!(dialog_open(cx), "error box");
    cx.simulate_keystrokes("enter");
    std::fs::remove_file(tmp.path().join("hold")).unwrap();
    wait_until(cx, |cx| !job_running(cx));
    cx.run_until_parked();
    assert!(!tmp.path().join("a").exists());
    assert!(tmp.path().join("b").exists(), "the refused job never ran");
}

#[cfg(unix)]
#[gpui_kit::test]
fn failures_are_summarised_after_the_job(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open_with_target(cx);
    // A socket can't be copied.
    let _socket = std::os::unix::net::UnixListener::bind(tmp.path().join("sock")).unwrap();
    cx.simulate_keystrokes("ctrl-r ctrl-a f5");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    cx.run_until_parked();
    assert!(dialog_open(cx), "error summary");
    assert!(tmp.path().join("a/f").exists(), "the rest was copied");
    let selected = selected(
        &file_manager(cx).read_with(cx, |this, _| this.commander.clone()),
        Side::Left,
        cx,
    );
    assert!(!selected.is_empty(), "selection kept after a failed copy");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
}

// Startup and odds and ends.

#[gpui_kit::test]
fn a_startup_notice_shows_until_the_next_command(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let view = file_manager(cx);
    view.update(cx, |this, _| {
        this.notice = Some("Config ignored: bad".into())
    });
    cx.simulate_keystrokes("down");
    assert!(view.read_with(cx, |this, _| this.notice.is_none()));
}

#[gpui_kit::test]
fn window_geometry_is_recorded_for_the_state_file(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let window = cx.update(|_, cx| cx.global::<AppState>().state.window);
    assert!(window.is_some());
}

#[gpui_kit::test]
fn f4_with_an_editor_shows_no_error(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    set_editor("true", cx);
    cx.simulate_keystrokes("end f4");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
}

#[gpui_kit::test]
fn reload_of_a_vanished_directory_shows_the_error(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down enter");
    std::fs::remove_dir(tmp.path().join("a")).unwrap();
    cx.simulate_keystrokes("ctrl-r");
    assert!(commander.read_with(cx, |c, _| c.error().is_some()));
}

#[gpui_kit::test]
fn the_search_box_is_drawn_only_in_the_active_panel_while_searching(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    assert!(bounds(cx, "search-left".into()).is_none());
    cx.simulate_keystrokes("b");
    assert!(bounds(cx, "search-left".into()).is_some());
    assert!(bounds(cx, "search-right".into()).is_none());
    cx.simulate_keystrokes("escape");
    assert!(bounds(cx, "search-left".into()).is_none());
}

#[gpui_kit::test]
fn commands_that_open_a_dialog_close_the_search_box(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    set_editor("true", cx);
    for key in ["f2", "f4", "f5", "f6", "f7", "f8", "shift-f8", "shift-f4"] {
        cx.simulate_keystrokes("f");
        assert_eq!(search(&commander, cx).as_deref(), Some("f"), "{key}");
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert_eq!(search(&commander, cx), None, "{key} ends the search");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx), "{key}");
    }
}

#[gpui_kit::test]
fn shift_f8_deletes_permanently_after_confirmation(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    std::fs::write(tmp.path().join("a/inside"), b"").unwrap();
    // If this went to the trash, the fake would block on `hold` and time out.
    use_fake_trash(cx);
    std::fs::write(tmp.path().join("hold"), b"").unwrap();
    cx.simulate_keystrokes("down shift-f8");
    cx.run_until_parked();
    assert!(dialog_open(cx));
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    assert!(!dialog_open(cx));
    assert!(!tmp.path().join("a").exists());
    assert_eq!(cursor(&commander, Side::Left, cx), 1, "stays on the row");
}

#[gpui_kit::test]
fn shift_delete_asks_and_left_enter_cancels(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("end shift-delete");
    cx.run_until_parked();
    assert!(dialog_open(cx));
    cx.simulate_keystrokes("left enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx) && !job_running(cx));
    assert!(tmp.path().join("f").exists());
}

#[gpui_kit::test]
fn background_jobs_write_to_the_operation_log(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open_with_target(cx);
    let logs = tempfile::tempdir().unwrap();
    let log = yagni_commander_core::oplog::OperationLog::open(logs.path()).unwrap();
    commander.update(cx, |c, _| c.set_log(Some(std::sync::Arc::new(log))));
    cx.simulate_keystrokes("f5");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_until(cx, |cx| !job_running(cx));
    let file = std::fs::read_dir(logs.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let text = std::fs::read_to_string(file.path()).unwrap();
    let copied = format!(
        "copy copied {} -> {}",
        tmp.path().join("f").display(),
        tmp.path().join("a/f").display()
    );
    assert!(text.contains(&copied), "{text}");
    assert!(text.contains("copy finished: 0 failed, 0 skipped"));
}

#[gpui_kit::test]
fn shift_f4_creates_missing_folders_and_selects_the_first(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    set_editor("true", cx);
    cx.simulate_keystrokes("shift-f4");
    cx.run_until_parked();
    cx.simulate_input("notes/2026/todo.md");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert!(tmp.path().join("notes/2026/todo.md").is_file());
    let under_cursor = commander.read_with(cx, |c, _| {
        c.panel(Side::Left).cursor_entry().unwrap().label.clone()
    });
    assert_eq!(under_cursor, "notes");
}

fn viewers(cx: &mut VisualTestContext) -> usize {
    let windows = cx.windows();
    windows
        .into_iter()
        .filter(|w| crate::viewer_view::tests::viewer_in(*w, cx).is_some())
        .count()
}

#[gpui_kit::test]
fn f3_opens_a_viewer_window_per_file(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("end f3"); // "f"
    cx.run_until_parked();
    assert_eq!(viewers(cx), 1);
    cx.simulate_keystrokes("f3");
    cx.run_until_parked();
    assert_eq!(viewers(cx), 2);
}

#[gpui_kit::test]
fn a_viewer_flips_through_the_panels_pictures(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    let picture = image::RgbaImage::new(3, 2);
    for name in ["g.png", "h.png", "i.png"] {
        picture.save(tmp.path().join(name)).unwrap();
    }
    std::fs::write(tmp.path().join("ha.txt"), b"between").unwrap();
    cx.simulate_keystrokes("ctrl-r end f3"); // "i.png"
    cx.run_until_parked();
    let window = cx
        .windows()
        .into_iter()
        .find(|w| crate::viewer_view::tests::viewer_in(*w, cx).is_some())
        .unwrap();
    let viewer = crate::viewer_view::tests::viewer_in(window, cx).unwrap();
    let cursor_before = cursor(&commander, Side::Left, cx);
    let mut vcx = VisualTestContext::from_window(window, cx);
    let mut path_after = |key: &str| {
        vcx.simulate_keystrokes(key);
        vcx.run_until_parked();
        viewer.read_with(&vcx, |v, _| v.path().to_path_buf())
    };
    assert_eq!(path_after("pageup"), tmp.path().join("h.png"));
    assert_eq!(path_after("home"), tmp.path().join("g.png"));
    assert_eq!(path_after("end"), tmp.path().join("i.png"));
    assert_eq!(cursor(&commander, Side::Left, cx), cursor_before);
}

#[gpui_kit::test]
fn f3_on_a_directory_or_parent_does_nothing(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("f3 down f3"); // ".." then "a"
    cx.run_until_parked();
    assert_eq!(viewers(cx), 0);
    assert!(!dialog_open(cx));
}

#[gpui_kit::test]
fn f3_on_a_fifo_shows_an_error(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    std::process::Command::new("mkfifo")
        .arg(tmp.path().join("pipe"))
        .status()
        .unwrap();
    cx.simulate_keystrokes("ctrl-r end f3"); // "pipe" sorts after "f"
    cx.run_until_parked();
    assert_eq!(viewers(cx), 0);
    assert!(dialog_open(cx));
    let _ = commander;
}

#[gpui_kit::test]
fn panel_tabs_and_active_side_are_remembered(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    let state = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let s = &cx.global::<AppState>().state;
            (
                s.left_tabs.clone(),
                s.left_tab,
                s.right_tabs.clone(),
                s.active,
            )
        })
    };
    let root = tmp.path().to_path_buf();
    assert_eq!(
        state(cx),
        (vec![root.clone()], 0, vec![root.clone()], Some(Side::Left))
    );
    cx.simulate_keystrokes("ctrl-t down enter tab");
    cx.run_until_parked();
    assert_eq!(
        state(cx),
        (
            vec![root.clone(), root.join("a")],
            1,
            vec![root],
            Some(Side::Right)
        )
    );
}

// Loads that wait while a file named `hold` exists in the folder being read,
// so a test can keep a panel loading.

fn held_load(
    request: yagni_commander_core::LoadRequest,
) -> std::sync::mpsc::Receiver<std::io::Result<yagni_commander_core::Listing>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let hold = request.path.join("hold");
        let start = std::time::Instant::now();
        while hold.exists() && start.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let _ = tx.send(yagni_commander_core::read_listing(&request));
    });
    rx
}

fn use_held_loads(cx: &mut VisualTestContext) {
    file_manager(cx).update(cx, |this, _| this.load = Some(held_load));
}

/// Enters "a" while `a/hold` keeps the load pending.
fn enter_held_a(tmp: &tempfile::TempDir, cx: &mut VisualTestContext) {
    use_held_loads(cx);
    std::fs::write(tmp.path().join("a/hold"), b"").unwrap();
    cx.simulate_keystrokes("down enter");
}

fn release(tmp: &tempfile::TempDir) {
    let _ = std::fs::remove_file(tmp.path().join("a/hold"));
}

fn loading(commander: &Entity<Commander>, cx: &VisualTestContext) -> bool {
    commander.read_with(cx, |c, _| c.panel(Side::Left).loading().is_some())
}

/// The watcher reports a change in `side`'s folder.
fn changed(cx: &mut VisualTestContext, side: Side) {
    let dir = commander_of(cx).read_with(cx, |c, _| c.panel(side).real_dir().to_path_buf());
    report(cx, Report::Changed(dir));
}

fn report(cx: &mut VisualTestContext, report: Report) {
    file_manager(cx).update(cx, |this, _| this.changes.unbounded_send(report).unwrap());
    cx.run_until_parked();
}

fn labels(commander: &Entity<Commander>, side: Side, cx: &VisualTestContext) -> Vec<String> {
    commander.read_with(cx, |c, _| {
        c.panel(side)
            .entries()
            .iter()
            .map(|e| e.label.clone())
            .collect()
    })
}

fn refreshing(commander: &Entity<Commander>, cx: &VisualTestContext) -> bool {
    commander.read_with(cx, |c, _| c.panel(Side::Left).is_refreshing())
}

#[gpui_kit::test]
fn a_change_outside_reloads_the_panel(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab down enter tab"); // right in `a`
    std::fs::write(tmp.path().join("new"), b"").unwrap();
    changed(cx, Side::Left);
    assert!(labels(&commander, Side::Left, cx).contains(&"new".to_owned()));
    assert!(
        !labels(&commander, Side::Right, cx).contains(&"new".to_owned()),
        "only that side"
    );
    assert!(!loading(&commander, cx));
}

#[gpui_kit::test]
fn keys_and_dialogs_work_during_a_quiet_reload(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    use_held_loads(cx);
    std::fs::write(tmp.path().join("hold"), b"").unwrap();
    changed(cx, Side::Left);
    assert!(refreshing(&commander, cx));
    // Long enough for the "Loading..." indicator of a normal read.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
    assert!(!loading(&commander, cx), "no indicator, nothing blocked");
    cx.simulate_keystrokes("down");
    assert_eq!(cursor(&commander, Side::Left, cx), 1);
    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    assert!(dialog_open(cx), "F7 is not blocked");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    std::fs::remove_file(tmp.path().join("hold")).unwrap();
    wait_until(cx, |cx| !refreshing(&commander, cx));
    let label = commander.read_with(cx, |c, _| {
        c.panel(Side::Left).cursor_entry().unwrap().label.clone()
    });
    assert_eq!(label, "a", "the cursor stayed where it was moved");
}

#[gpui_kit::test]
fn a_watch_start_rereads_a_folder_changed_since_its_listing(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab down enter tab"); // right in `a`
    let a = tmp.path().join("a");
    std::fs::write(a.join("new"), b"").unwrap();
    let modified = yagni_commander_core::dir_modified(&a);
    report(cx, Report::Started(a, modified));
    assert!(labels(&commander, Side::Right, cx).contains(&"new".to_owned()));
}

#[gpui_kit::test]
fn escape_stops_a_hung_quiet_read(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab down enter tab"); // right in `a`
    use_held_loads(cx);
    std::fs::write(tmp.path().join("hold"), b"").unwrap();
    changed(cx, Side::Left);
    assert!(refreshing(&commander, cx));
    cx.simulate_keystrokes("escape");
    assert!(!refreshing(&commander, cx));
    wait_until(cx, |cx| {
        file_manager(cx).read_with(cx, |this, _| this.loads.is_empty())
    });
    std::fs::remove_file(tmp.path().join("hold")).unwrap();
}

#[gpui_kit::test]
fn after_a_slow_quiet_read_the_next_one_waits(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab down enter tab"); // right in `a`
    use_held_loads(cx);
    let hold = tmp.path().join("hold");
    std::fs::write(&hold, b"").unwrap();
    changed(cx, Side::Left);
    for _ in 0..10 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
    }
    std::fs::remove_file(&hold).unwrap();
    wait_until(cx, |cx| !refreshing(&commander, cx));
    // The next one is held back about as long (500 ms on the test clock).
    std::fs::write(tmp.path().join("new"), b"").unwrap();
    changed(cx, Side::Left);
    for _ in 0..4 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(refreshing(&commander, cx), "still waiting");
    assert!(!labels(&commander, Side::Left, cx).contains(&"new".to_owned()));
    wait_until(cx, |cx| !refreshing(&commander, cx));
    assert!(labels(&commander, Side::Left, cx).contains(&"new".to_owned()));
}

#[gpui_kit::test]
fn a_restored_tab_is_watched_only_once_read(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    std::fs::create_dir(&a).unwrap();
    setup(cx);
    let commander = Commander::start_tabs(
        yagni_commander_core::StartTabs {
            dirs: vec![tmp.path().to_path_buf(), a.clone()],
            active: 0,
        },
        yagni_commander_core::StartTabs::one(tmp.path().to_path_buf()),
        false,
        tmp.path().to_path_buf(),
    );
    let commander = cx.new(|_| commander);
    let cx = window_on(commander.clone(), cx);
    use_held_loads(cx);
    let loads_done = |cx: &mut VisualTestContext| {
        file_manager(cx).read_with(cx, |this, _| this.loads.is_empty())
    };
    wait_until(cx, loads_done);
    let watches = |cx: &mut VisualTestContext| {
        file_manager(cx).read_with(cx, |this, _| this.watched.contains(&Some(a.clone())))
    };
    std::fs::write(a.join("hold"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-tab"); // its first read, held
    assert!(loading(&commander, cx));
    assert!(!watches(cx), "not before its read");
    std::fs::remove_file(a.join("hold")).unwrap();
    wait_until(cx, loads_done);
    assert!(watches(cx));
}

#[gpui_kit::test]
fn the_watchers_follow_the_panels(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    let watched =
        |cx: &mut VisualTestContext| file_manager(cx).read_with(cx, |this, _| this.watched.clone());
    let root = Some(tmp.path().to_path_buf());
    let a = Some(tmp.path().join("a"));
    // One folder on both sides is watched once.
    assert_eq!(watched(cx), [root.clone(), None]);
    cx.simulate_keystrokes("down enter");
    assert_eq!(watched(cx), [root.clone(), a.clone()]);
    // Ctrl-U moves no watch, so a change seen just before isn't lost.
    cx.simulate_keystrokes("ctrl-u");
    assert_eq!(watched(cx), [root.clone(), a.clone()]);
    // Ctrl-R watches both again (a symlinked folder may point elsewhere):
    // crossed watchers are assigned afresh, in side order.
    let crossed = [a.clone(), root.clone()];
    file_manager(cx).update(cx, |this, _| this.watched = crossed);
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert_eq!(watched(cx), [root, a]);
}

#[gpui_kit::test]
fn a_prompt_does_not_act_in_the_folder_a_vanished_one_left_for(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    set_editor("true", cx);
    let a = tmp.path().join("a");
    cx.simulate_keystrokes("down enter"); // into a
    std::fs::write(a.join("b"), b"").unwrap(); // what a misdirected F2 would hit
    for key in ["f7", "shift-f4", "f2"] {
        std::fs::create_dir(a.join("sub")).unwrap();
        std::fs::write(a.join("sub/b"), b"").unwrap();
        changed(cx, Side::Left);
        cx.simulate_keystrokes("home down enter end"); // into a/sub, onto b
        assert_eq!(path(&commander, Side::Left, cx), a.join("sub"), "{key}");
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert!(dialog_open(cx), "{key}");
        std::fs::remove_dir_all(a.join("sub")).unwrap();
        changed(cx, Side::Left);
        assert_eq!(path(&commander, Side::Left, cx), a, "{key}: moved up");
        cx.simulate_input(if key == "f2" { "y" } else { "x" });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!a.join("x").exists(), "{key} acted in the parent");
        assert!(!a.join("y").exists(), "{key} acted in the parent");
        assert!(dialog_open(cx), "{key}: the error shows");
        cx.simulate_keystrokes("enter escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx), "{key}");
    }
}

#[gpui_kit::test]
fn the_quick_search_survives_a_quiet_reload(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("b");
    std::fs::write(tmp.path().join("new"), b"").unwrap();
    changed(cx, Side::Left);
    commander.read_with(cx, |c, _| assert_eq!(c.search(), Some("b")));
}

#[gpui_kit::test]
fn a_slow_folder_keeps_the_old_listing_until_it_is_read(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    enter_held_a(&tmp, cx);
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    assert!(loading(&commander, cx));
    cx.simulate_keystrokes("down");
    assert_eq!(
        cursor(&commander, Side::Left, cx),
        1,
        "keys for the loading panel wait"
    );
    release(&tmp);
    wait_until(cx, |cx| {
        path(&commander, Side::Left, cx) == tmp.path().join("a")
    });
    assert!(!loading(&commander, cx));
}

#[gpui_kit::test]
fn escape_cancels_a_load(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    enter_held_a(&tmp, cx);
    cx.simulate_keystrokes("escape");
    assert!(!loading(&commander, cx));
    release(&tmp);
    for _ in 0..5 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        path(&commander, Side::Left, cx),
        tmp.path(),
        "the late result is dropped"
    );
}

#[gpui_kit::test]
fn tab_and_the_other_panel_work_while_one_loads(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    enter_held_a(&tmp, cx);
    cx.simulate_keystrokes("tab down");
    commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Right));
    assert_eq!(cursor(&commander, Side::Right, cx), 1);
    release(&tmp);
    wait_until(cx, |cx| {
        path(&commander, Side::Left, cx) == tmp.path().join("a")
    });
}

#[gpui_kit::test]
fn dialogs_wait_while_the_panel_loads(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    enter_held_a(&tmp, cx);
    for key in ["f2", "f5", "f6", "f7", "f8", "shift-f8", "f3"] {
        cx.simulate_keystrokes(key);
        assert!(!dialog_open(cx), "{key}");
    }
    assert_eq!(viewers(cx), 0);
    release(&tmp);
}

fn dead_load(
    request: yagni_commander_core::LoadRequest,
) -> std::sync::mpsc::Receiver<std::io::Result<yagni_commander_core::Listing>> {
    drop(request);
    std::sync::mpsc::channel().1 // sender dropped: like a thread that never started
}

#[gpui_kit::test]
fn a_loader_that_dies_reports_an_error(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    file_manager(cx).update(cx, |this, _| this.load = Some(dead_load));
    cx.simulate_keystrokes("down enter");
    wait_until(cx, |cx| !loading(&commander, cx));
    assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    assert!(commander.read_with(cx, |c, _| c.error().is_some()));
}

#[gpui_kit::test]
fn the_loading_indicator_shows_after_a_moment(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    enter_held_a(&tmp, cx);
    assert!(
        bounds(cx, "loading-left".into()).is_none(),
        "not right away"
    );
    wait_until(cx, |cx| bounds(cx, "loading-left".into()).is_some());
    release(&tmp);
    wait_until(cx, |cx| {
        path(&commander, Side::Left, cx) == tmp.path().join("a")
    });
    assert!(bounds(cx, "loading-left".into()).is_none());
}

#[test]
fn loading_text_names_the_folder_and_the_count() {
    assert_eq!(
        crate::panel_view::loading_text(std::path::Path::new("/mnt/nas"), 12),
        "Loading /mnt/nas... 12 entries"
    );
}

#[gpui_kit::test]
fn startup_reads_both_panels_in_the_background(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("kept")).unwrap();
    setup(cx);
    let commander = Commander::start(
        tmp.path().join("kept"),
        tmp.path().join("gone"),
        false,
        tmp.path().to_path_buf(),
    );
    let commander = cx.new(|_| commander);
    let cx = window_on(commander.clone(), cx);
    wait_until(cx, |cx| {
        commander.read_with(cx, |c, _| {
            c.panel(Side::Left).is_loaded() && c.panel(Side::Right).is_loaded()
        })
    });
    assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("kept"));
    assert_eq!(
        path(&commander, Side::Right, cx),
        tmp.path(),
        "fell back to the parent"
    );
}

#[gpui_kit::test]
fn a_long_load_does_not_redraw_without_news(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    enter_held_a(&tmp, cx);
    wait_until(cx, |cx| bounds(cx, "loading-left".into()).is_some());
    let notified = std::rc::Rc::new(std::cell::Cell::new(0));
    let _watch = cx.update(|_, cx| {
        let notified = notified.clone();
        cx.observe(&commander, move |_, _| notified.set(notified.get() + 1))
    });
    // Half a second with no new entries (the read waits on `hold`).
    for _ in 0..50 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert!(notified.get() <= 1, "{} redraws", notified.get());
    release(&tmp);
    wait_until(cx, |cx| {
        path(&commander, Side::Left, cx) == tmp.path().join("a")
    });
}

#[gpui_kit::test]
fn copy_and_move_wait_while_the_other_panel_loads(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    use_held_loads(cx);
    std::fs::write(tmp.path().join("a/hold"), b"").unwrap();
    cx.simulate_keystrokes("tab down enter tab"); // right loads "a"; left active
    assert!(commander.read_with(cx, |c, _| c.panel(Side::Right).loading().is_some()));
    for key in ["f5", "f6"] {
        cx.simulate_keystrokes(key);
        assert!(!dialog_open(cx), "{key}");
    }
    release(&tmp);
}

// Menu commands.

fn sort_of(
    commander: &Entity<Commander>,
    side: Side,
    cx: &VisualTestContext,
) -> yagni_commander_core::Sort {
    commander.read_with(cx, |c, _| c.panel(side).sort())
}

#[gpui_kit::test]
fn sort_actions_sort_the_active_panel_and_repeat_reverses(cx: &mut TestAppContext) {
    use yagni_commander_core::SortKey;
    let (_tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("tab");
    cx.dispatch_action(crate::actions::SortBySize);
    let sort = sort_of(&commander, Side::Right, cx);
    assert_eq!(sort.key, SortKey::Size);
    assert!(sort.descending);
    assert_eq!(sort_of(&commander, Side::Left, cx).key, SortKey::Name);
    cx.dispatch_action(crate::actions::SortBySize);
    assert!(!sort_of(&commander, Side::Right, cx).descending);
    let actions: [(Box<dyn gpui_kit::Action>, SortKey); 4] = [
        (Box::new(crate::actions::SortByModified), SortKey::Modified),
        (Box::new(crate::actions::SortByOwner), SortKey::Owner),
        (
            Box::new(crate::actions::SortByPermissions),
            SortKey::Permissions,
        ),
        (Box::new(crate::actions::SortByName), SortKey::Name),
    ];
    for (action, key) in actions {
        cx.update(|window, cx| window.dispatch_action(action, cx));
        assert_eq!(sort_of(&commander, Side::Right, cx).key, key);
    }
}

/// The About box shows its picture across the top, above the text.
#[gpui_kit::test]
fn the_about_box_shows_its_picture_above_the_text(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    cx.dispatch_action(crate::actions::About);
    cx.run_until_parked();
    let picture = cx
        .debug_bounds("about-picture")
        .expect("the picture is drawn");
    let link = cx.debug_bounds("about-link").unwrap();
    let ratio = picture.size.width / picture.size.height;
    assert!((ratio - 4.0).abs() < 0.01, "4:1, not {ratio}");
    assert!(picture.bottom() <= link.top(), "above the text");
}

#[test]
fn the_about_picture_is_a_1024_by_256_jpeg() {
    let picture = ::image::load_from_memory_with_format(
        super::commands::ABOUT_PICTURE,
        ::image::ImageFormat::Jpeg,
    )
    .unwrap();
    assert_eq!((picture.width(), picture.height()), (1024, 256));
}

#[gpui_kit::test]
fn about_shows_a_dialog_and_ok_returns_to_the_panels(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    cx.dispatch_action(crate::actions::About);
    cx.run_until_parked();
    assert!(dialog_open(cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    cx.simulate_keystrokes("down");
    assert_eq!(cursor(&commander, Side::Left, cx), 1);
}

mod go_to_app_files {
    use super::*;

    fn cursor_name(commander: &Entity<Commander>, cx: &VisualTestContext) -> String {
        commander.read_with(cx, |c, _| {
            let entry = c.panel(c.active()).cursor_entry().unwrap();
            entry.name.to_string_lossy().into_owned()
        })
    }

    #[gpui_kit::test]
    fn go_to_config_puts_the_cursor_on_the_config_file(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.toml"), "").unwrap();
        // Also while the file is broken: that's when it needs editing.
        use_config(dir.path(), "not toml [", cx);
        cx.simulate_keystrokes("tab");
        cx.dispatch_action(crate::actions::GoToConfig);
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Right, cx), dir.path());
        assert_eq!(cursor_name(&commander, cx), "config.toml");
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn go_to_config_without_a_config_folder_says_so(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        cx.update(|_, cx| cx.set_global(crate::config_state::CurrentConfig::load(None)));
        cx.dispatch_action(crate::actions::GoToConfig);
        cx.run_until_parked();
        assert!(dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    }

    #[gpui_kit::test]
    fn go_to_log_picks_the_newest_log_file(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "operations-2026-10-01.log",
            "operations-2026-10-03.log",
            "z.txt",
        ] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        use_log_dir(dir.path(), cx);
        cx.dispatch_action(crate::actions::GoToLog);
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), dir.path());
        assert_eq!(cursor_name(&commander, cx), "operations-2026-10-03.log");
    }

    #[gpui_kit::test]
    fn go_to_log_without_a_log_file_shows_the_state_file(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.toml"), "").unwrap();
        std::fs::write(dir.path().join("state.toml"), "").unwrap();
        use_log_dir(&dir.path().join("logs"), cx);
        let state = dir.path().join("state.toml");
        let view = file_manager(cx);
        view.update(cx, |this, _| this.state_file = Some(state));
        cx.dispatch_action(crate::actions::GoToLog);
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), dir.path());
        assert_eq!(cursor_name(&commander, cx), "state.toml");
    }

    #[gpui_kit::test]
    fn go_to_log_without_a_state_folder_says_so(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let view = file_manager(cx);
        view.update(cx, |this, _| this.log_dir = None);
        cx.dispatch_action(crate::actions::GoToLog);
        cx.run_until_parked();
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        // Focus is back on the panels.
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 1);
    }
}

#[gpui_kit::test]
fn the_about_link_opens_the_repository_in_the_browser(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    cx.dispatch_action(crate::actions::About);
    cx.run_until_parked();
    assert_eq!(cx.opened_url(), None);
    click(cx, "about-link", 1);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/sebbarg/yagni-commander")
    );
    // The box stays open.
    assert!(dialog_open(cx));
}

mod check_for_updates {
    use super::*;
    use std::io::{Read, Write};

    /// Points the check at a local server that redirects one request to
    /// the release tag `tag`, as GitHub does.
    pub(super) fn release(tag: &str, cx: &mut VisualTestContext) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/releases/latest", listener.local_addr().unwrap());
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: https://github.com/sebbarg/yagni-commander/releases/tag/{tag}\r\nContent-Length: 0\r\n\r\n"
        );
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0; 4096];
            let _ = stream.read(&mut buf);
            stream.write_all(response.as_bytes()).unwrap();
        });
        file_manager(cx).update(cx, |this, _| this.update_url = url);
    }

    /// Clicks the update button and waits for the box the check's answer
    /// opens. Without a `release`, the check fails (port 1).
    pub(super) fn click_button(cx: &mut VisualTestContext) {
        click(cx, "update-button", 1);
        wait_until(cx, answered);
    }

    /// The checking box has given way to the answer's.
    fn answered(cx: &mut VisualTestContext) -> bool {
        dialog_open(cx) && !checking_shown(cx)
    }

    fn checking_shown(cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds("update-checking").is_some()
    }

    fn button_shown(cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds("update-button").is_some()
    }

    fn available(cx: &mut VisualTestContext) -> bool {
        file_manager(cx).read_with(cx, |this, _| this.updates.available.is_some())
    }

    /// Settings' switch turned on, with `tag` the latest release.
    fn turn_on(tag: &str, cx: &mut VisualTestContext) -> tempfile::TempDir {
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "check_updates = false\n", cx);
        release(tag, cx);
        change_setting(Setting::CheckUpdates(true), cx);
        cfg
    }

    /// With the button up: this copy is installed at a made-up place,
    /// releases come from a folder holding `script` as 999.0.0's install.sh,
    /// and restarting records the app it was given. The check a click runs
    /// finds 999.0.0 too.
    fn ready_to_update(
        script: &str,
        cx: &mut VisualTestContext,
    ) -> (
        tempfile::TempDir,
        std::rc::Rc<std::cell::RefCell<Vec<PathBuf>>>,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("v999.0.0")).unwrap();
        std::fs::write(tmp.path().join("v999.0.0/install.sh"), script).unwrap();
        let started = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let record = started.clone();
        let releases = format!("file://{}", tmp.path().display());
        file_manager(cx).update(cx, |this, cx| {
            this.updates.available = yagni_commander_core::update::Version::parse("999.0.0");
            this.updates.app = Some("/installed/app".into());
            this.updates.releases = releases;
            this.updates.relaunch = std::rc::Rc::new(move |app| {
                record.borrow_mut().push(app.to_owned());
                Ok(())
            });
            cx.notify();
        });
        cx.run_until_parked();
        release("v999.0.0", cx);
        (tmp, started)
    }

    #[gpui_kit::test]
    fn no_button_until_the_setting_finds_a_release(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        assert!(!button_shown(cx));
        let _cfg = turn_on("v999.0.0", cx);
        wait_until(cx, available);
        assert!(button_shown(cx));
        assert!(!dialog_open(cx), "a quiet check opens nothing");
    }

    #[gpui_kit::test]
    fn the_latest_version_shows_no_button(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let _cfg = turn_on("v0.0.1", cx);
        wait_until(cx, |cx| {
            !file_manager(cx).read_with(cx, |this, _| this.updates.is_checking())
        });
        assert!(!button_shown(cx));
    }

    #[gpui_kit::test]
    fn a_failed_quiet_check_says_nothing(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "check_updates = false\n", cx);
        change_setting(Setting::CheckUpdates(true), cx);
        wait_until(cx, |cx| {
            !file_manager(cx).read_with(cx, |this, _| this.updates.is_checking())
        });
        assert!(!button_shown(cx));
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn startup_checks_only_with_the_setting_on(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "check_updates = false\n", cx);
        let at_start = |cx: &mut VisualTestContext| {
            file_manager(cx).update(cx, |this, cx| this.check_at_start(cx));
        };
        at_start(cx);
        assert!(!file_manager(cx).read_with(cx, |this, _| this.updates.is_checking()));
        use_config(cfg.path(), "check_updates = true\n", cx);
        release("v999.0.0", cx);
        at_start(cx);
        wait_until(cx, available);
    }

    #[gpui_kit::test]
    fn it_checks_again_every_hour_while_the_setting_is_on(cx: &mut TestAppContext) {
        use crate::file_manager::self_update::CHECK_EVERY;
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "check_updates = true\n", cx);
        release("v0.0.1", cx);
        file_manager(cx).update(cx, |this, cx| this.check_at_start(cx));
        let checking = |cx: &mut VisualTestContext| {
            file_manager(cx).read_with(cx, |this, _| this.updates.is_checking())
        };
        wait_until(cx, |cx| !checking(cx));
        assert!(!available(cx));

        // Off at the hour: no check.
        use_config(cfg.path(), "check_updates = false\n", cx);
        cx.executor().advance_clock(CHECK_EVERY);
        cx.run_until_parked();
        assert!(!checking(cx));

        // On again by the next one, with a newer release out.
        use_config(cfg.path(), "check_updates = true\n", cx);
        release("v999.0.0", cx);
        cx.executor().advance_clock(CHECK_EVERY);
        wait_until(cx, available);
        assert!(button_shown(cx));
    }

    #[gpui_kit::test]
    fn turning_it_off_hides_the_button(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let _cfg = turn_on("v999.0.0", cx);
        wait_until(cx, available);
        change_setting(Setting::CheckUpdates(false), cx);
        assert!(!button_shown(cx));
    }

    #[gpui_kit::test]
    fn yes_installs_and_restarts(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (releases, started) = ready_to_update("", cx);
        let mark = releases.path().join("ran");
        let script = format!("echo ran > '{}'\n", mark.display());
        std::fs::write(releases.path().join("v999.0.0/install.sh"), script).unwrap();
        check_for_updates::click_button(cx);
        assert!(cx.debug_bounds("update-question").is_some());
        assert!(!mark.exists(), "nothing before the answer");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |_| !started.borrow().is_empty());
        assert!(mark.exists());
        assert_eq!(*started.borrow(), [PathBuf::from("/installed/app")]);
    }

    #[gpui_kit::test]
    fn the_button_offers_a_release_newer_than_the_one_it_found(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (releases, started) = ready_to_update("exit 1\n", cx);
        let newer = releases.path().join("v1000.0.0");
        std::fs::create_dir(&newer).unwrap();
        let mark = releases.path().join("ran");
        let script = format!("echo ran > '{}'\n", mark.display());
        std::fs::write(newer.join("install.sh"), script).unwrap();
        release("v1000.0.0", cx);
        click_button(cx);
        assert!(cx.debug_bounds("update-question").is_some());
        let latest = file_manager(cx).read_with(cx, |this, _| this.updates.available);
        assert_eq!(
            latest,
            yagni_commander_core::update::Version::parse("1000.0.0")
        );
        cx.simulate_keystrokes("enter");
        wait_until(cx, |_| !started.borrow().is_empty());
        assert!(mark.exists(), "1000.0.0's script ran, not 999.0.0's");
    }

    #[gpui_kit::test]
    fn the_button_says_so_when_its_release_is_gone(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        ready_to_update("", cx);
        release("v0.0.1", cx);
        click_button(cx);
        assert!(box_text(cx).ends_with("You're on the latest version."));
        assert!(!button_shown(cx));
    }

    #[gpui_kit::test]
    fn a_failed_check_from_the_button_says_why_and_keeps_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        ready_to_update("", cx);
        // Port 1: the check fails.
        file_manager(cx).update(cx, |this, _| this.update_url = "http://127.0.0.1:1/".into());
        click_button(cx);
        assert!(cx.debug_bounds("update-question").is_none());
        assert_eq!(
            box_text(cx),
            "Cannot check for updates\nCannot reach GitHub. Check the connection and try again."
        );
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(button_shown(cx));
    }

    #[gpui_kit::test]
    fn the_button_opens_a_checking_box_that_gives_way_to_the_offer(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        ready_to_update("", cx);
        click(cx, "update-button", 1);
        // The answer is read on the poll, which the test clock holds back.
        cx.run_until_parked();
        assert!(checking_shown(cx));
        assert_eq!(box_text(cx), "", "Ctrl-C copies nothing from it");
        wait_until(cx, answered);
        assert!(cx.debug_bounds("update-question").is_some());
    }

    #[gpui_kit::test]
    fn help_opens_the_checking_box_too(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        release("v0.0.1", cx);
        cx.dispatch_action(crate::actions::CheckForUpdates);
        cx.run_until_parked();
        assert!(checking_shown(cx));
        wait_until(cx, answered);
        assert!(box_text(cx).ends_with("You're on the latest version."));
    }

    /// Cancelled by `keys`: the box closes, the answer is never shown, the
    /// panel has focus and a new check runs.
    fn cancel_checking_with(keys: &str, cx: &mut VisualTestContext) {
        ready_to_update("", cx);
        activate(cx);
        click(cx, "update-button", 1);
        cx.run_until_parked();
        assert!(checking_shown(cx));
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        for _ in 0..10 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(100));
            cx.run_until_parked();
        }
        assert!(!dialog_open(cx), "the answer is dropped");
        assert!(button_shown(cx));
        let file_manager_focused =
            file_manager(cx).update_in(cx, |this, window, _| this.focus.is_focused(window));
        assert!(file_manager_focused);
        release("v999.0.0", cx);
        click_button(cx);
        assert!(cx.debug_bounds("update-question").is_some());
    }

    #[gpui_kit::test]
    fn cancel_drops_the_check(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cancel_checking_with("enter", cx);
    }

    #[gpui_kit::test]
    fn escape_drops_the_check(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cancel_checking_with("escape", cx);
    }

    #[gpui_kit::test]
    fn the_install_box_keeps_moving(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (_releases, started) = ready_to_update("sleep 1\n", cx);
        check_for_updates::click_button(cx);
        cx.simulate_keystrokes("enter");
        let bar = "update-progress-bar";
        wait_until(cx, |cx| cx.debug_bounds(bar).is_some());
        let first = cx.debug_bounds(bar).unwrap().origin.x;
        wait_until(cx, |cx| cx.debug_bounds(bar).unwrap().origin.x != first);
        wait_until(cx, |_| !started.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn the_status_text_and_buttons_share_a_center_line(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        ready_to_update("", cx);
        let middle = |cx: &mut VisualTestContext, id: &'static str| {
            let bounds = cx.debug_bounds(id).unwrap();
            bounds.top() + bounds.size.height / 2.0
        };
        let text = middle(cx, "status-hint");
        // Within layout's rounding of each element to whole pixels.
        let off = f32::from(text - middle(cx, "update-button")).abs();
        assert!(off < 1.0, "{off}");
    }

    /// Logging on, in a folder of its own; `update` runs, then the log's text.
    fn logged_update(script: &str, cx: &mut VisualTestContext) -> String {
        let cfg = tempfile::tempdir().unwrap();
        let logs = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        use_log_dir(logs.path(), cx);
        change_setting(Setting::Log(true), cx);
        let (_releases, started) = ready_to_update(script, cx);
        check_for_updates::click_button(cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| {
            !started.borrow().is_empty()
                || (cx.debug_bounds("update-installing").is_none() && dialog_open(cx))
        });
        let file = std::fs::read_dir(logs.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        std::fs::read_to_string(file.path()).unwrap()
    }

    /// The log's lines without their times.
    fn messages(text: &str) -> Vec<String> {
        text.lines()
            .map(|l| l.split_once(" update ").map_or(l, |(_, m)| m).to_owned())
            .collect()
    }

    #[gpui_kit::test]
    fn an_installed_update_is_logged(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let text = logged_update("echo 'downloading app.zip'; echo 'copying /apps'\n", cx);
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(
            messages(&text),
            [
                format!("started {version} -> 999.0.0"),
                "downloading install.sh".to_owned(),
                "downloading app.zip".to_owned(),
                "copying to /apps".to_owned(),
                format!("installed {version} -> 999.0.0"),
            ],
            "{text}"
        );
    }

    /// Logging on and the install box up with `script` running; the log's
    /// folder and the restarts.
    fn installing(
        script: &str,
        cx: &mut VisualTestContext,
    ) -> (
        Vec<tempfile::TempDir>,
        std::rc::Rc<std::cell::RefCell<Vec<PathBuf>>>,
    ) {
        let cfg = tempfile::tempdir().unwrap();
        let logs = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        use_log_dir(logs.path(), cx);
        change_setting(Setting::Log(true), cx);
        let (releases, started) = ready_to_update(script, cx);
        activate(cx);
        click_button(cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| cx.debug_bounds("update-installing").is_some());
        (vec![cfg, logs, releases], started)
    }

    fn log_text(dirs: &[tempfile::TempDir]) -> String {
        std::fs::read_dir(dirs[1].path())
            .unwrap()
            .flatten()
            .map(|f| std::fs::read_to_string(f.path()).unwrap())
            .collect()
    }

    fn wait_for_line(dirs: &[tempfile::TempDir], line: &str, cx: &mut VisualTestContext) {
        wait_until(cx, |_| messages(&log_text(dirs)).iter().any(|m| m == line));
    }

    #[gpui_kit::test]
    fn cancel_stops_the_download(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (dirs, started) = installing("echo 'downloading app.zip'; sleep 30\n", cx);
        wait_for_line(&dirs, "downloading app.zip", cx);
        assert!(cx.debug_bounds("button-Cancel").is_some());
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !dialog_open(cx));
        assert!(started.borrow().is_empty());
        let version = env!("CARGO_PKG_VERSION");
        let lines = messages(&log_text(&dirs));
        assert_eq!(
            lines.last().unwrap(),
            &format!("cancelled {version} -> 999.0.0")
        );
        assert!(button_shown(cx), "it can be tried again");
    }

    #[gpui_kit::test]
    fn escape_cancels_too(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (dirs, started) = installing("echo 'downloading app.zip'; sleep 30\n", cx);
        wait_for_line(&dirs, "downloading app.zip", cx);
        cx.simulate_keystrokes("escape");
        wait_until(cx, |cx| !dialog_open(cx));
        assert!(started.borrow().is_empty());
        let version = env!("CARGO_PKG_VERSION");
        wait_for_line(&dirs, &format!("cancelled {version} -> 999.0.0"), cx);
    }

    #[gpui_kit::test]
    fn the_copying_cannot_be_cancelled(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (dirs, started) = installing("trap '' TERM; echo 'copying /apps'; sleep 0.5\n", cx);
        wait_for_line(&dirs, "copying to /apps", cx);
        cx.run_until_parked();
        cx.simulate_keystrokes("enter escape");
        wait_until(cx, |_| !started.borrow().is_empty());
        let version = env!("CARGO_PKG_VERSION");
        let lines = messages(&log_text(&dirs));
        assert_eq!(
            lines.last().unwrap(),
            &format!("installed {version} -> 999.0.0")
        );
    }

    #[gpui_kit::test]
    fn a_failed_update_is_logged_on_one_line(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let text = logged_update("echo first >&2; echo second >&2; exit 1\n", cx);
        let version = env!("CARGO_PKG_VERSION");
        let wanted =
            format!(" update failed {version} -> 999.0.0: The installer failed: first second");
        assert!(text.lines().any(|l| l.ends_with(&wanted)), "{text}");
    }

    #[gpui_kit::test]
    fn not_now_leaves_everything_alone(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        let (_releases, started) = ready_to_update("", cx);
        check_for_updates::click_button(cx);
        cx.simulate_keystrokes("right enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(started.borrow().is_empty());
        assert!(button_shown(cx));
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 1);
    }

    #[gpui_kit::test]
    fn a_failed_install_says_why_and_does_not_restart(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (_releases, started) = ready_to_update("echo 'install.sh: broken' >&2; exit 1\n", cx);
        check_for_updates::click_button(cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| {
            cx.debug_bounds("update-installing").is_none() && dialog_open(cx)
        });
        assert_eq!(
            box_text(cx),
            "Update failed\nThe installer failed: install.sh: broken"
        );
        assert!(started.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn a_copy_elsewhere_gets_the_install_instructions(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (_releases, started) = ready_to_update("", cx);
        file_manager(cx).update(cx, |this, _| this.updates.app = None);
        check_for_updates::click_button(cx);
        assert!(box_text(cx).contains("999.0.0 is available"));
        assert!(started.borrow().is_empty());
    }

    fn check(cx: &mut VisualTestContext) {
        cx.dispatch_action(crate::actions::CheckForUpdates);
        wait_until(cx, answered);
    }

    #[gpui_kit::test]
    fn the_latest_version_says_so(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        release("v0.0.1", cx);
        check(cx);
        assert_eq!(
            box_text(cx),
            "Check for updates\nYou're on the latest version."
        );
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 1);
    }

    #[gpui_kit::test]
    fn a_newer_version_links_to_the_install_instructions(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        // Not where the install script puts it.
        file_manager(cx).update(cx, |this, _| this.updates.app = None);
        release("v999.0.0", cx);
        check(cx);
        let text = box_text(cx);
        let version = env!("CARGO_PKG_VERSION");
        assert!(
            text.contains(&format!("999.0.0 is available (you have {version})")),
            "{text}"
        );
        assert!(text.ends_with("\nhttps://github.com/sebbarg/yagni-commander#installing"));
        click(cx, "install-link", 1);
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/sebbarg/yagni-commander#installing")
        );
        assert!(dialog_open(cx), "the box stays open");
    }

    #[gpui_kit::test]
    fn a_newer_version_is_offered_like_the_button_does(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (_releases, started) = ready_to_update("", cx);
        file_manager(cx).update(cx, |this, cx| {
            this.updates.available = None;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(!button_shown(cx));
        release("v999.0.0", cx);
        check(cx);
        assert!(cx.debug_bounds("update-question").is_some());
        assert!(button_shown(cx), "the button stays for later");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |_| !started.borrow().is_empty());
        assert_eq!(*started.borrow(), [PathBuf::from("/installed/app")]);
    }

    #[gpui_kit::test]
    fn not_now_after_a_check_keeps_the_button(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (_releases, started) = ready_to_update("", cx);
        release("v999.0.0", cx);
        check(cx);
        cx.simulate_keystrokes("right enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(started.borrow().is_empty());
        assert!(button_shown(cx));
    }

    #[gpui_kit::test]
    fn finding_the_latest_version_hides_the_button(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        ready_to_update("", cx);
        release("v0.0.1", cx);
        check(cx);
        assert!(box_text(cx).contains("You're on the latest version"));
        assert!(!button_shown(cx));
    }

    #[gpui_kit::test]
    fn no_answer_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        check(cx);
        let text = box_text(cx);
        assert_eq!(
            text,
            "Cannot check for updates\nCannot reach GitHub. Check the connection and try again."
        );
    }

    #[gpui_kit::test]
    fn a_second_press_while_checking_does_nothing(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        release("v0.0.1", cx);
        // One server, one answer: a second request would get no answer and
        // show an error after the first box.
        cx.dispatch_action(crate::actions::CheckForUpdates);
        cx.dispatch_action(crate::actions::CheckForUpdates);
        wait_until(cx, answered);
        assert!(box_text(cx).contains("You're on the latest version"));
        cx.simulate_keystrokes("enter");
        for _ in 0..10 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(100));
            cx.run_until_parked();
        }
        assert!(!dialog_open(cx));
    }
}

#[test]
fn about_text_has_name_version_and_repository() {
    let text = super::commands::about_text();
    assert!(text.contains("yagni-commander"));
    assert!(text.contains(env!("CARGO_PKG_VERSION")));
    assert!(text.ends_with("\nhttps://github.com/sebbarg/yagni-commander"));
}

#[gpui_kit::test]
fn menu_labels_show_the_primary_keys(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let view = file_manager(cx);
    let focus = view.read_with(cx, |this, _| this.focus.clone());
    let key = |action: &dyn gpui_kit::Action, cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            window
                .highest_precedence_binding_for_action_in(action, &focus)
                .map(|b| {
                    b.keystrokes()[0]
                        .inner()
                        .unparse(gpui_kit::OperatingSystem::Mac)
                })
        })
    };
    assert_eq!(key(&crate::actions::Trash, cx).as_deref(), Some("f8"));
    assert_eq!(
        key(&crate::actions::Delete, cx).as_deref(),
        Some("shift-f8")
    );
    let quit = if cfg!(target_os = "macos") {
        "cmd-q"
    } else {
        "alt-f4"
    };
    assert_eq!(key(&crate::actions::Quit, cx).as_deref(), Some(quit));
    assert_eq!(key(&crate::actions::ZoomIn, cx).as_deref(), Some("ctrl-="));
    assert_eq!(key(&crate::actions::ZoomOut, cx).as_deref(), Some("ctrl--"));
    // The native macOS menu shows an action's first binding instead
    // (gpui_platform_macos `platform.rs`, zed issue 23621).
    let first = |action: &dyn gpui_kit::Action, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            cx.key_bindings()
                .borrow()
                .bindings_for_action(action)
                .next()
                .map(|b| {
                    b.keystrokes()[0]
                        .inner()
                        .unparse(gpui_kit::OperatingSystem::Mac)
                })
        })
    };
    // On macOS a Ctrl key's Cmd twin is registered just before it
    // (`actions::with_cmd_twins`): first for the native menu, while the
    // Ctrl key stays the last, gpui-component's.
    let native = |keys: &'static str| -> String {
        let mut keystroke = gpui_kit::Keystroke::parse(keys).unwrap();
        let modifiers = &mut keystroke.modifiers;
        if cfg!(target_os = "macos") && modifiers.control && keystroke.key != "tab" {
            modifiers.control = false;
            modifiers.platform = true;
        }
        keystroke.unparse(gpui_kit::OperatingSystem::Mac)
    };
    // Finder's keys there (`actions::bind_finder_keys`).
    let (trash, delete) = if cfg!(target_os = "macos") {
        ("cmd-backspace", "alt-cmd-backspace")
    } else {
        ("f8", "shift-f8")
    };
    assert_eq!(first(&crate::actions::Trash, cx).as_deref(), Some(trash));
    assert_eq!(first(&crate::actions::Delete, cx), Some(native(delete)));
    assert_eq!(first(&crate::actions::Quit, cx).as_deref(), Some(quit));
    for (action, keys) in [
        (&crate::actions::ZoomIn as &dyn gpui_kit::Action, "ctrl-="),
        (&crate::actions::ZoomOut, "ctrl--"),
    ] {
        assert_eq!(first(action, cx), Some(native(keys)));
    }
    for (action, keys) in [
        (&crate::actions::Pack as &dyn gpui_kit::Action, "alt-f5"),
        (&crate::actions::Extract, "alt-f6"),
    ] {
        assert_eq!(key(action, cx).as_deref(), Some(keys));
        assert_eq!(first(action, cx).as_deref(), Some(keys));
    }
    for (action, keys) in [
        (
            &crate::actions::CopyFiles as &dyn gpui_kit::Action,
            "ctrl-c",
        ),
        (&crate::actions::CutFiles, "ctrl-x"),
        (&crate::actions::PasteFiles, "ctrl-v"),
        (&crate::actions::CopyName, "ctrl-shift-c"),
        (&crate::actions::CopyFolderPath, "ctrl-alt-c"),
    ] {
        assert_eq!(key(action, cx).as_deref(), Some(keys));
        assert_eq!(first(action, cx), Some(native(keys)));
    }
    for (action, keys) in [
        (
            &crate::actions::DirectoryHotlist as &dyn gpui_kit::Action,
            "ctrl-d",
        ),
        (&crate::actions::MountsLeft, "alt-f1"),
        (&crate::actions::MountsRight, "alt-f2"),
        (&crate::actions::NewTab as &dyn gpui_kit::Action, "ctrl-t"),
        (&crate::actions::CloseTab, "ctrl-w"),
    ] {
        assert_eq!(key(action, cx).as_deref(), Some(keys));
        assert_eq!(first(action, cx), Some(native(keys)));
    }
    // macOS's native menu shows no key for these: it can't show Enter or
    // Tab (`actions::hide_native_menu_keys`).
    for (action, keys) in [
        (
            &crate::actions::OpenWith as &dyn gpui_kit::Action,
            "shift-enter",
        ),
        (&crate::actions::ShowProperties, "alt-enter"),
        (&crate::actions::NextTab, "ctrl-tab"),
        (&crate::actions::PrevTab, "ctrl-shift-tab"),
    ] {
        assert_eq!(key(action, cx).as_deref(), Some(keys));
        if cfg!(not(target_os = "macos")) {
            assert_eq!(first(action, cx).as_deref(), Some(keys));
        }
    }
}

fn native_check(cx: &mut VisualTestContext, label: &str) -> bool {
    cx.update(|_, cx| {
        cx.get_menus()
            .unwrap()
            .iter()
            .flat_map(|m| m.items.clone())
            .any(|item| {
                matches!(item, gpui_kit::OwnedMenuItem::Action { name, checked: true, .. }
                    if name.as_str() == label)
            })
    })
}

#[gpui_kit::test]
fn menu_checks_follow_ctrl_dot_sorting_and_the_active_panel(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    assert!(!native_check(cx, "Hidden files"));
    assert!(native_check(cx, "Sort by name"));
    cx.simulate_keystrokes("ctrl-.");
    assert!(native_check(cx, "Hidden files"));
    cx.dispatch_action(crate::actions::SortBySize);
    assert!(native_check(cx, "Sort by size"));
    assert!(!native_check(cx, "Sort by name"));
    // The right panel still sorts by name.
    cx.simulate_keystrokes("tab");
    assert!(native_check(cx, "Sort by name"));
}

/// A zip at `path`: names ending in "/" are folders, the rest files with
/// the given contents.
fn make_zip(path: &std::path::Path, entries: &[(&str, &str)]) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, contents) in entries {
        if name.ends_with('/') {
            zip.add_directory(*name, options).unwrap();
        } else {
            zip.start_file(*name, options).unwrap();
            zip.write_all(contents.as_bytes()).unwrap();
        }
    }
    zip.finish().unwrap();
}

/// The open message box's title and text (copied with Ctrl-C).
fn box_text(cx: &mut VisualTestContext) -> String {
    cx.simulate_keystrokes("ctrl-c");
    clipboard_text(cx).unwrap_or_default()
}

fn clipboard_text(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .map(|text| text.to_string())
}

#[gpui_kit::test]
fn ctrl_shift_c_copies_the_name_and_ctrl_alt_c_the_folder(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    let own = tmp
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    // On "..": the panel folder's name, and the folder ".." is listed in,
    // the panel's own (owner, 2026-11-30; its parent before).
    cx.simulate_keystrokes("ctrl-shift-c");
    assert_eq!(clipboard_text(cx), Some(own));
    cx.simulate_keystrokes("ctrl-alt-c");
    assert_eq!(clipboard_text(cx), Some(tmp.path().display().to_string()));
    // A folder: its name, and the folder holding it.
    cx.simulate_keystrokes("down ctrl-shift-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("a"));
    cx.simulate_keystrokes("ctrl-alt-c");
    assert_eq!(clipboard_text(cx), Some(tmp.path().display().to_string()));
    // A file, ignoring the selection.
    cx.simulate_keystrokes("space end ctrl-shift-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("f"));
    cx.simulate_keystrokes("ctrl-alt-c");
    assert_eq!(clipboard_text(cx), Some(tmp.path().display().to_string()));
    if cfg!(target_os = "macos") {
        cx.simulate_keystrokes("home down cmd-shift-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("a"));
        cx.simulate_keystrokes("end cmd-alt-c");
        assert_eq!(clipboard_text(cx), Some(tmp.path().display().to_string()));
    }
}

#[gpui_kit::test]
fn ctrl_alt_c_on_an_entry_in_the_root_copies_the_root(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    commander.update(cx, |c, cx| {
        c.go_to(std::path::PathBuf::from("/"));
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(path(&commander, Side::Left, cx), std::path::Path::new("/"));
    // The root has no "..", so the cursor is on an entry.
    cx.simulate_keystrokes("home ctrl-alt-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("/"));
}

#[gpui_kit::test]
fn ctrl_alt_c_on_the_parent_row_of_an_empty_folder_copies_that_folder(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("down enter");
    let a = tmp.path().join("a");
    assert_eq!(path(&commander, Side::Left, cx), a.as_path());
    cx.simulate_keystrokes("home ctrl-alt-c");
    assert_eq!(clipboard_text(cx), Some(a.display().to_string()));
}

#[gpui_kit::test]
fn copy_name_and_folder_end_the_quick_search(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("f ctrl-shift-c");
    assert_eq!(search(&commander, cx), None);
    assert_eq!(clipboard_text(cx).as_deref(), Some("f"));
    cx.simulate_keystrokes("b ctrl-alt-c");
    assert_eq!(search(&commander, cx), None);
    assert_eq!(clipboard_text(cx), Some(tmp.path().display().to_string()));
}

#[gpui_kit::test]
fn ctrl_c_ends_the_quick_search_and_copies_its_match(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.simulate_keystrokes("f ctrl-c");
    assert_eq!(search(&commander, cx), None);
    assert_eq!(
        clipboard_text(cx),
        Some(tmp.path().join("f").display().to_string())
    );
}

#[gpui_kit::test]
fn ctrl_c_in_a_text_field_copies_its_text_not_the_name(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("down f2");
    cx.run_until_parked();
    // F2 preselects the name.
    cx.simulate_keystrokes(FIELD_COPY);
    assert_eq!(clipboard_text(cx).as_deref(), Some("a"));
    cx.simulate_keystrokes(&format!("end {FIELD_ALL} ctrl-insert"));
    assert_eq!(clipboard_text(cx).as_deref(), Some("a"));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert!(tmp.path().join("a").is_dir());
}

#[gpui_kit::test]
fn ctrl_c_does_nothing_while_the_panel_loads(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".into()));
    enter_held_a(&tmp, cx);
    assert!(loading(&commander, cx));
    cx.simulate_keystrokes("ctrl-c ctrl-shift-c ctrl-alt-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"));
    release(&tmp);
}

#[gpui_kit::test]
fn text_fields_take_the_classic_clipboard_keys(cx: &mut TestAppContext) {
    let (tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    cx.simulate_input("abc");
    // Shift-Del cuts, Shift-Ins pastes.
    cx.simulate_keystrokes(&format!("{FIELD_ALL} shift-delete"));
    let clipboard = |cx: &mut VisualTestContext| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .map(|text| text.to_string())
    };
    assert_eq!(clipboard(cx).as_deref(), Some("abc"));
    cx.simulate_keystrokes("shift-insert shift-insert");
    // Ctrl-Ins copies.
    cx.simulate_keystrokes(&format!("{FIELD_ALL} ctrl-insert end"));
    assert_eq!(clipboard(cx).as_deref(), Some("abcabc"));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(tmp.path().join("abcabc").is_dir());
}

// Settings.

use yagni_commander_core::Setting;

/// Points the app at a config file in `dir` holding `text`, loaded as at startup.
fn use_config(dir: &std::path::Path, text: &str, cx: &mut VisualTestContext) -> std::path::PathBuf {
    let path = dir.join("config.toml");
    std::fs::write(&path, text).unwrap();
    let state = crate::config_state::CurrentConfig::load(Some(path.clone()));
    cx.update(|_, cx| cx.set_global(state));
    path
}

fn config(cx: &mut VisualTestContext) -> yagni_commander_core::Config {
    cx.update(|_, cx| {
        cx.global::<crate::config_state::CurrentConfig>()
            .config
            .clone()
    })
}

fn config_problem(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        cx.global::<crate::config_state::CurrentConfig>()
            .problem
            .clone()
    })
}

fn use_log_dir(dir: &std::path::Path, cx: &mut VisualTestContext) {
    let view = file_manager(cx);
    view.update(cx, |this, _| this.log_dir = Some(dir.to_owned()));
}

fn change_setting(setting: Setting, cx: &mut VisualTestContext) {
    let view = file_manager(cx);
    cx.update(|window, cx| view.update(cx, |this, cx| this.change_setting(setting, window, cx)));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn changing_a_setting_applies_it_and_saves_only_that_key(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    std::fs::write(tmp.path().join("Zed"), b"").unwrap();
    std::fs::write(tmp.path().join("apple"), b"").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "# mine\ncase_sensitive_sort = false\n", cx);
    let names = |cx: &mut VisualTestContext| {
        commander.read_with(cx, |c, _| {
            c.panel(Side::Left)
                .entries()
                .iter()
                .map(|e| e.label.clone())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(names(cx), ["..", "a", "b", "apple", "f", "Zed"]);
    change_setting(Setting::CaseSensitiveSort(true), cx);
    assert_eq!(names(cx), ["..", "a", "b", "Zed", "apple", "f"]);
    assert!(config(cx).case_sensitive_sort);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# mine\ncase_sensitive_sort = true\n"
    );
}

#[gpui_kit::test]
fn turning_logging_on_and_off_takes_effect_at_once(cx: &mut TestAppContext) {
    let (tmp, commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    use_log_dir(logs.path(), cx);
    change_setting(Setting::Log(true), cx);
    assert!(commander.read_with(cx, |c, _| c.log().is_some()));
    cx.simulate_keystrokes("f7");
    cx.simulate_input("logged");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(tmp.path().join("logged").is_dir());
    assert_eq!(std::fs::read_dir(logs.path()).unwrap().count(), 1);
    change_setting(Setting::Log(false), cx);
    assert!(commander.read_with(cx, |c, _| c.log().is_none()));
}

#[gpui_kit::test]
fn ctrl_r_retries_a_log_that_failed_to_start(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let not_a_folder = logs.path().join("file");
    std::fs::write(&not_a_folder, b"").unwrap();
    use_config(cfg.path(), "", cx);
    use_log_dir(&not_a_folder, cx);
    change_setting(Setting::Log(true), cx);
    assert!(commander.read_with(cx, |c, _| c.log().is_none()));
    use_log_dir(logs.path(), cx);
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert!(commander.read_with(cx, |c, _| c.log().is_some()));
}

#[gpui_kit::test]
fn the_editor_setting_is_used_by_f4_at_once(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    change_setting(Setting::editor("true"), cx);
    // Without an editor F4 shows an error box (f4_without_editor_does_not_crash).
    cx.simulate_keystrokes("down f4");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
}

#[gpui_kit::test]
fn a_broken_config_is_never_written(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "log = maybe\n", cx);
    assert!(config_problem(cx).is_some());
    change_setting(Setting::Log(true), cx);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "log = maybe\n");
    assert!(!config(cx).log);
}

#[gpui_kit::test]
fn ctrl_r_rereads_the_config(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    use_log_dir(logs.path(), cx);
    std::fs::write(
        &path,
        "editor = \"zed\"\ncase_sensitive_sort = true\nlog = true\n",
    )
    .unwrap();
    cx.simulate_keystrokes("ctrl-r");
    let now = config(cx);
    assert_eq!(now.editor.as_deref(), Some("zed"));
    assert!(now.case_sensitive_sort);
    assert!(commander.read_with(cx, |c, _| c.panel(Side::Left).sort().case_sensitive));
    assert!(commander.read_with(cx, |c, _| c.log().is_some()));
}

#[gpui_kit::test]
fn ctrl_r_on_a_broken_config_keeps_the_settings_and_says_why(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "editor = \"zed\"\n", cx);
    std::fs::write(&path, "editor = \n").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    assert_eq!(config(cx).editor.as_deref(), Some("zed"));
    let view = file_manager(cx);
    let notice = view.read_with(cx, |this, _| this.notice.clone());
    assert!(notice.unwrap().starts_with("Config ignored: "));
    assert!(config_problem(cx).is_some());
    // Fixed and re-read: the problem is gone.
    std::fs::write(&path, "editor = \"vim\"\n").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    assert_eq!(config(cx).editor.as_deref(), Some("vim"));
    assert!(config_problem(cx).is_none());
}

// The settings dialog.

/// Test windows start inactive; a real one is active when the user types.
/// gpui reports focus changes (blur, focus-out) for the active window only.
fn activate(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

/// A full key press, down and up. `simulate_keystrokes` sends only key-down,
/// and gpui turns Space or Enter on a focused button or switch into a click
/// on key-up.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = gpui_kit::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn settings_open(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds("settings-editor").is_some()
}

#[gpui_kit::test]
fn settings_show_where_the_logs_are(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let logs = tempfile::tempdir().unwrap();
    use_log_dir(logs.path(), cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    assert!(settings_open(cx));
    assert!(cx.debug_bounds("settings-log-dir").is_some());
    let view = file_manager(cx);
    let shown = view.read_with(cx, |this, cx| {
        this.settings.as_ref().unwrap().read(cx).log_dir_text()
    });
    let path = logs.path().display().to_string();
    assert_eq!(
        shown.as_deref(),
        Some(format!("Log files are stored in {path} (click to copy)").as_str())
    );
    // A click copies the path alone and says so.
    click(cx, "settings-log-dir", 1);
    cx.run_until_parked();
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied, Some(path.clone()));
    let shown = view.read_with(cx, |this, cx| {
        this.settings.as_ref().unwrap().read(cx).log_dir_text()
    });
    assert_eq!(
        shown.as_deref(),
        Some(format!("Log files are stored in {path} (copied)").as_str())
    );
    // The dialog stays open.
    assert!(settings_open(cx));
}

#[gpui_kit::test]
fn ctrl_comma_opens_settings_with_the_current_values(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "editor = \"vim\"\nlog_keep_days = 30\n", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    assert!(settings_open(cx));
    let view = file_manager(cx);
    let (editor, days) = view.read_with(cx, |this, cx| {
        let s = this.settings.as_ref().unwrap().read(cx);
        (s.editor_text(cx), s.days_text(cx))
    });
    assert_eq!((editor.as_str(), days.as_str()), ("vim", "30"));
    cx.simulate_keystrokes("escape");
    assert!(!settings_open(cx));
}

/// Ctrl-, then Tab twice from Close (focused on opening): Theme, Editor.
fn open_settings_at_editor(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    cx.simulate_keystrokes("tab tab");
    cx.run_until_parked();
}

#[gpui_kit::test]
fn settings_open_with_close_focused(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    assert!(
        bounds(cx, "focus-ring-button".into()).is_some(),
        "Close has focus"
    );
    cx.simulate_keystrokes("enter");
    assert!(!settings_open(cx), "Enter on Close closes");
}

#[gpui_kit::test]
fn typing_an_editor_saves_it_on_close(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "# keep me\n", cx);
    activate(cx);
    open_settings_at_editor(cx);
    cx.simulate_input("code --wait");
    cx.simulate_keystrokes("enter");
    assert!(!settings_open(cx));
    assert_eq!(config(cx).editor.as_deref(), Some("code --wait"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("# keep me\n"), "{text}");
    assert!(text.contains("editor = \"code --wait\""), "{text}");
}

#[gpui_kit::test]
fn escape_drops_what_was_typed(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    activate(cx);
    open_settings_at_editor(cx);
    cx.simulate_input("zed");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!settings_open(cx));
    assert_eq!(config(cx).editor, None);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
}

#[gpui_kit::test]
fn cancel_puts_back_the_file_and_the_settings(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let original = "# mine\neditor = \"vim\"  # keep this\n";
    let path = use_config(cfg.path(), original, cx);
    activate(cx);
    for leave in ["button-Cancel", "escape"] {
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        // Each applies and saves at once, so it shows while choosing.
        cx.simulate_keystrokes("alt-i alt-s alt-e");
        cx.simulate_input("zed");
        cx.simulate_keystrokes("tab"); // the field saves on leaving it
        cx.run_until_parked();
        assert!(cx.debug_bounds("icon-left-1").is_none(), "{leave}");
        assert!(config(cx).case_sensitive_sort, "{leave}");
        assert_ne!(std::fs::read_to_string(&path).unwrap(), original);
        if leave == "escape" {
            cx.simulate_keystrokes("escape");
        } else {
            click(cx, leave, 1);
        }
        cx.run_until_parked();
        assert!(!settings_open(cx), "{leave}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original, "{leave}");
        assert!(cx.debug_bounds("icon-left-1").is_some(), "{leave}");
        assert!(!config(cx).case_sensitive_sort, "{leave}");
        assert_eq!(config(cx).editor.as_deref(), Some("vim"), "{leave}");
    }
}

#[gpui_kit::test]
fn cancel_keeps_a_change_saved_elsewhere_meanwhile(cx: &mut TestAppContext) {
    use yagni_commander_core::config::{Setting, save_hotlist, save_setting};
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let original = "# mine\neditor = \"vim\"  # keep this\nicons = true\n";
    let path = use_config(cfg.path(), original, cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    cx.simulate_keystrokes("alt-i alt-s"); // icons off, case-sensitive sort on
    cx.run_until_parked();
    // Another instance, while the dialog is open.
    save_setting(&path, &Setting::Log(true)).unwrap();
    save_setting(&path, &Setting::Icons(true)).unwrap();
    let entry = yagni_commander_core::config::HotlistEntry {
        name: "&Elsewhere".into(),
        path: "/".into(),
    };
    save_hotlist(&path, std::slice::from_ref(&entry)).unwrap();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!settings_open(cx));
    let on_disk = yagni_commander_core::Config::load_or_create(&path).unwrap();
    assert!(!on_disk.case_sensitive_sort, "this dialog's change undone");
    assert!(on_disk.icons, "as it was when the dialog opened");
    assert!(on_disk.log, "the other change kept");
    assert_eq!(on_disk.hotlist, [entry]);
    assert_eq!(config(cx), on_disk, "applied");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with(original), "{text}");
}

#[gpui_kit::test]
fn cancel_without_a_change_writes_nothing(cx: &mut TestAppContext) {
    use yagni_commander_core::config::{Setting, save_setting};
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "icons = true\n", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    save_setting(&path, &Setting::Icons(false)).unwrap();
    file_manager(cx).update(cx, |fm, cx| fm.config_changed(cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "icons = false\n");
    assert!(!config(cx).icons);
}

mod config_changed {
    use super::*;

    fn changed(cx: &mut VisualTestContext) {
        file_manager(cx).update(cx, |fm, cx| fm.config_changed(cx));
        cx.run_until_parked();
    }

    fn notice(cx: &mut VisualTestContext) -> Option<String> {
        file_manager(cx).read_with(cx, |fm, _| fm.notice.as_ref().map(|n| n.to_string()))
    }

    #[gpui_kit::test]
    fn a_change_saved_elsewhere_applies(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "icons = true\n", cx);
        assert!(cx.debug_bounds("icon-left-1").is_some());
        std::fs::write(&path, "icons = false\ntheme = \"classic\"\n").unwrap();
        changed(cx);
        assert!(!config(cx).icons);
        assert!(cx.debug_bounds("icon-left-1").is_none());
        let theme = cx.update(|_, cx| crate::theme::Theme::get(cx).name.clone());
        assert_eq!(theme, "Classic");
        assert_eq!(notice(cx), None);
    }

    #[gpui_kit::test]
    fn a_broken_file_keeps_the_settings_until_it_is_fixed(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "icons = false\n", cx);
        std::fs::write(&path, "icons = maybe\n").unwrap();
        changed(cx);
        assert!(!config(cx).icons, "kept");
        assert!(config_problem(cx).unwrap().starts_with("Config ignored: "));
        assert!(notice(cx).unwrap().starts_with("Config ignored: "));
        std::fs::write(&path, "icons = true\n").unwrap();
        changed(cx);
        assert_eq!(config_problem(cx), None);
        assert!(config(cx).icons);
    }

    #[gpui_kit::test]
    fn the_settings_in_use_change_nothing(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "zed = 1\n", cx);
        // This instance's own save, as the watcher would then report it.
        let icons_off = yagni_commander_core::config::Setting::Icons(false);
        file_manager(cx).update(cx, |fm, cx| fm.save_setting(&icons_off, cx).unwrap());
        changed(cx);
        assert_eq!(notice(cx), None, "the unknown key was there before");
        std::fs::write(&path, "zed = 1\nwhat = 2\nicons = false\n").unwrap();
        changed(cx);
        assert_eq!(
            notice(cx).as_deref(),
            Some("Ignored unknown settings: what, zed")
        );
    }

    /// A log for the commander; read back with `logged`.
    fn use_log(cx: &mut VisualTestContext) -> tempfile::TempDir {
        let logs = tempfile::tempdir().unwrap();
        let log = yagni_commander_core::oplog::OperationLog::open(logs.path()).unwrap();
        commander_of(cx).update(cx, |c, _| c.set_log(Some(std::sync::Arc::new(log))));
        logs
    }

    /// The log's lines without their timestamps.
    fn logged(logs: &tempfile::TempDir) -> Vec<String> {
        std::fs::read_dir(logs.path())
            .unwrap()
            .flatten()
            .flat_map(|f| {
                let text = std::fs::read_to_string(f.path()).unwrap();
                text.lines().map(|l| l[20..].to_owned()).collect::<Vec<_>>()
            })
            .collect()
    }

    #[gpui_kit::test]
    fn the_log_names_the_keys_that_changed(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "icons = true\neditor = \"vim\"\n", cx);
        let logs = use_log(cx);
        let text = "icons = false\neditor = \"secret --token x\"\nzed = 1\n\n\
                    [[hotlist]]\nname = \"a\"\npath = \"/\"\n";
        std::fs::write(&path, text).unwrap();
        changed(cx);
        assert_eq!(
            logged(&logs),
            ["config changed elsewhere: editor, icons, hotlist"],
            "keys, never values; unknown keys don't count"
        );
        // This instance's own save, and the same file reported again.
        let theme = yagni_commander_core::config::Setting::Theme("classic".into());
        file_manager(cx).update(cx, |fm, cx| fm.save_setting(&theme, cx).unwrap());
        changed(cx);
        changed(cx);
        assert_eq!(logged(&logs).len(), 1);
    }

    #[gpui_kit::test]
    fn the_log_says_once_why_a_file_is_ignored_and_when_it_is_used_again(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "icons = true\n", cx);
        let logs = use_log(cx);
        std::fs::write(&path, "icons = maybe\n").unwrap();
        changed(cx);
        changed(cx);
        std::fs::write(&path, "icons = true\n").unwrap();
        changed(cx);
        let lines = logged(&logs);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with("config ignored: "), "{lines:?}");
        assert!(lines[0].contains(&path.display().to_string()), "{lines:?}");
        assert_eq!(lines[1], "config in use again");
    }

    #[gpui_kit::test]
    fn turning_the_log_on_or_off_elsewhere_is_logged(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "log = false\n", cx);
        let logs = tempfile::tempdir().unwrap();
        file_manager(cx).update(cx, |fm, _| fm.log_dir = Some(logs.path().to_owned()));
        std::fs::write(&path, "log = true\n").unwrap();
        changed(cx);
        std::fs::write(&path, "log = false\n").unwrap();
        changed(cx);
        assert_eq!(
            logged(&logs),
            [
                "config changed elsewhere: log",
                "config changed elsewhere: log"
            ]
        );
    }

    #[gpui_kit::test]
    fn a_deleted_file_is_not_written_again(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "icons = false\n", cx);
        std::fs::remove_file(&path).unwrap();
        changed(cx);
        assert!(!path.exists());
        assert!(!config(cx).icons);
    }
}

#[gpui_kit::test]
fn ok_keeps_the_changes(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    cx.simulate_keystrokes("alt-s alt-e");
    cx.simulate_input("zed");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!settings_open(cx));
    assert!(config(cx).case_sensitive_sort);
    assert_eq!(config(cx).editor.as_deref(), Some("zed"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("editor = \"zed\""), "{text}");
}

#[gpui_kit::test]
fn typing_a_terminal_saves_it_and_emptying_it_removes_it(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    cx.simulate_keystrokes("alt-r");
    cx.simulate_input("wezterm start --cwd {active_dir}");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!settings_open(cx));
    let command = "wezterm start --cwd {active_dir}";
    assert_eq!(config(cx).terminal.as_deref(), Some(command));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains(&format!("terminal = \"{command}\"")),
        "{text}"
    );
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    let view = file_manager(cx).read_with(cx, |this, _| this.settings.clone().unwrap());
    assert_eq!(view.read_with(cx, |v, cx| v.terminal_text(cx)), command);
    cx.simulate_keystrokes("alt-r backspace enter");
    cx.run_until_parked();
    assert_eq!(config(cx).terminal, None);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("terminal ="), "{text}");
}

#[gpui_kit::test]
fn the_shared_clipboard_host_is_saved(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    cx.simulate_keystrokes("alt-h");
    cx.simulate_input(" box ");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!settings_open(cx));
    assert_eq!(config(cx).shared_clipboard.as_deref(), Some("box"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.lines().any(|l| l == "shared_clipboard = \"box\""),
        "{text}"
    );
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    cx.simulate_keystrokes("alt-h backspace enter");
    cx.run_until_parked();
    assert_eq!(config(cx).shared_clipboard, None);
}

#[gpui_kit::test]
fn keys_reach_the_panels_after_settings_close(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-, escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    assert_eq!(cursor(&commander, Side::Left, cx), 1);
}

#[gpui_kit::test]
fn tab_reaches_the_switches_and_space_toggles_them(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    use_log_dir(logs.path(), cx);
    activate(cx);
    open_settings_at_editor(cx);
    cx.simulate_keystrokes("tab tab"); // past Terminal to the sort switch
    press(cx, "space");
    assert!(config(cx).case_sensitive_sort);
    cx.simulate_keystrokes("tab tab"); // past Check for updates to the log switch
    press(cx, "space");
    assert!(config(cx).log);
    assert!(commander.read_with(cx, |c, _| c.log().is_some()));
    assert!(settings_open(cx));
}

#[gpui_kit::test]
fn enter_on_a_switch_closes_without_toggling(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    open_settings_at_editor(cx);
    cx.simulate_keystrokes("tab");
    press(cx, "enter");
    assert!(!settings_open(cx));
    assert!(!config(cx).case_sensitive_sort);
}

#[gpui_kit::test]
fn clicking_a_switch_toggles_it(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    click(cx, "settings-sort", 1);
    assert!(config(cx).case_sensitive_sort);
}

fn name_width(cx: &mut VisualTestContext) -> f32 {
    f32::from(cx.debug_bounds("header-left-Name").unwrap().size.width)
}

#[gpui_kit::test]
fn switches_hide_and_show_the_optional_columns(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    for (switch, column, key) in [
        ("settings-modified", "Modified", "show_modified"),
        ("settings-owner", "Owner", "show_owner"),
        ("settings-permissions", "Permissions", "show_permissions"),
    ] {
        let before = name_width(cx);
        click(cx, switch, 1);
        cx.run_until_parked();
        for side in ["left", "right"] {
            let header: &'static str = format!("header-{side}-{column}").leak();
            assert!(cx.debug_bounds(header).is_none(), "{header} hidden");
        }
        assert!(name_width(cx) > before, "Name takes the {column} width");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("{key} = false")), "{text}");
    }
    assert!(cx.debug_bounds("header-left-Size").is_some(), "Size stays");
    click(cx, "settings-owner", 1);
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("header-left-Owner").is_some(),
        "shown again"
    );
}

#[gpui_kit::test]
fn hiding_the_sort_column_sorts_by_name(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    click(cx, "header-left-Owner", 1);
    let key =
        |cx: &VisualTestContext| commander.read_with(cx, |c, _| c.panel(Side::Left).sort().key);
    assert_eq!(key(cx), yagni_commander_core::SortKey::Owner);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    click(cx, "settings-owner", 1);
    cx.run_until_parked();
    assert_eq!(key(cx), yagni_commander_core::SortKey::Name);
    cx.dispatch_action(crate::actions::SortByOwner);
    assert_eq!(
        key(cx),
        yagni_commander_core::SortKey::Name,
        "its action does nothing"
    );
}

#[gpui_kit::test]
fn ctrl_r_applies_hand_edited_columns(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    std::fs::write(&path, "show_permissions = false\n").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert!(cx.debug_bounds("header-left-Permissions").is_none());
    assert!(cx.debug_bounds("header-left-Owner").is_some());
}

#[gpui_kit::test]
fn invalid_days_show_an_error_and_are_not_saved(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "log_keep_days = 30\n", cx);
    activate(cx);
    open_settings_at_editor(cx);
    cx.simulate_keystrokes("tab tab tab tab tab"); // editor -> terminal -> sort -> updates -> log -> days
    cx.simulate_keystrokes(FIELD_ALL);
    cx.simulate_input("0");
    cx.simulate_keystrokes("tab"); // leaving the field checks it
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-days-error").is_some());
    assert_eq!(config(cx).log_keep_days, 30);
    cx.simulate_keystrokes(&format!("shift-tab {FIELD_ALL}"));
    cx.simulate_input("14");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-days-error").is_none());
    assert_eq!(config(cx).log_keep_days, 14);
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("log_keep_days = 14")
    );
}

#[gpui_kit::test]
fn the_close_button_closes(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    // Close has focus on opening.
    press(cx, "space");
    assert!(!settings_open(cx));
}

#[gpui_kit::test]
fn a_broken_config_disables_the_dialog_and_says_why(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "log = maybe\n", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-problem").is_some());
    click(cx, "settings-sort", 1);
    assert!(!config(cx).case_sensitive_sort);
}

#[gpui_kit::test]
fn a_failed_save_shows_an_error_and_still_applies(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    std::fs::write(&path, "log = maybe\n").unwrap(); // broken since startup
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    click(cx, "settings-sort", 1);
    cx.run_until_parked();
    assert!(config(cx).case_sensitive_sort);
    // The error box is on top of the settings dialog; dismiss it.
    cx.simulate_keystrokes("enter");
    assert!(settings_open(cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "log = maybe\n");
}

#[gpui_kit::test]
fn the_menu_opens_settings(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    cx.dispatch_action(crate::actions::OpenSettings);
    assert!(settings_open(cx));
}

#[gpui_kit::test]
fn a_save_failing_on_close_shows_its_error_after_closing(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    std::fs::write(&path, "log = maybe\n").unwrap(); // broken since startup
    activate(cx);
    open_settings_at_editor(cx);
    cx.simulate_input("zed");
    cx.simulate_keystrokes("enter"); // OK
    cx.run_until_parked();
    assert!(!settings_open(cx));
    assert!(dialog_open(cx), "the error box shows");
    assert_eq!(config(cx).editor.as_deref(), Some("zed"));
}

#[gpui_kit::test]
fn closing_settings_does_not_undo_a_hand_edit(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "editor = \"vim\"\nlog_keep_days = 30\n", cx);
    std::fs::write(&path, "editor = \"helix\"\nlog_keep_days = 9\n").unwrap();
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    click(cx, "settings-sort", 1); // saves, and reads the file's other keys
    cx.simulate_keystrokes("enter"); // OK
    cx.run_until_parked();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("editor = \"helix\""), "{text}");
    assert!(text.contains("log_keep_days = 9"), "{text}");
    assert_eq!(config(cx).editor.as_deref(), Some("helix"));
}

#[gpui_kit::test]
fn enter_with_invalid_days_keeps_the_dialog_open(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    open_settings_at_editor(cx);
    cx.simulate_keystrokes(&format!("tab tab tab tab tab {FIELD_ALL}"));
    cx.simulate_input("0");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(settings_open(cx));
    assert!(cx.debug_bounds("settings-days-error").is_some());
    // Escape still closes, dropping the invalid value.
    cx.simulate_keystrokes("escape");
    assert!(!settings_open(cx));
    assert_eq!(config(cx).log_keep_days, 7);
}

// The menu bar: Linux only (macOS has the native one, no F10 or lone Alt).
#[gpui_kit::test]
fn a_button_row_rings_its_button_only_while_it_has_focus(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    assert!(dialog_open(cx));
    assert!(
        bounds(cx, "focus-ring-button".into()).is_none(),
        "the field has focus"
    );
    cx.simulate_keystrokes("tab");
    assert!(bounds(cx, "focus-ring-button".into()).is_some());
    cx.simulate_keystrokes("escape");
}

#[cfg(not(target_os = "macos"))]
mod menu_bar {
    use super::*;

    fn menu_open(cx: &mut VisualTestContext) -> Option<usize> {
        let view = file_manager(cx);
        // Draw a frame, as the app would: focus changes are reported then.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        view.read_with(cx, |this, cx| {
            this.menu_bar.as_ref().unwrap().read(cx).open_index()
        })
    }

    #[gpui_kit::test]
    fn f10_opens_the_first_menu_and_enter_runs_an_item(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("down"); // left cursor on row 1, right on row 0
        cx.simulate_keystrokes("f10");
        assert_eq!(menu_open(cx), Some(0));
        cx.simulate_keystrokes("right right");
        assert_eq!(menu_open(cx), Some(2));
        // Commands > Swap panels: Down selects the first item, the third
        // after two more.
        cx.simulate_keystrokes("down down down enter");
        assert_eq!(menu_open(cx), None);
        // Both panels show the same folder, so the swap shows in the cursors.
        assert_eq!(cursor(&commander, Side::Right, cx), 1);
        assert_eq!(cursor(&commander, Side::Left, cx), 0);
    }

    #[gpui_kit::test]
    fn alt_f_opens_the_files_menu(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("b alt-f");
        assert_eq!(menu_open(cx), Some(0));
        assert_eq!(search(&commander, cx), None, "Alt-F ends the quick search");
        // Again: Files stays open (no toggle).
        cx.simulate_keystrokes("alt-f");
        assert_eq!(menu_open(cx), Some(0));
        // From another menu: back to Files.
        cx.simulate_keystrokes("right alt-f");
        assert_eq!(menu_open(cx), Some(0));
        cx.simulate_keystrokes("escape");
        assert_eq!(menu_open(cx), None);
        // Keys reach the panel again: from "b" (the search's match) to "f".
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 3);
    }

    #[gpui_kit::test]
    fn alt_m_c_s_h_open_mark_commands_show_and_help(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("b alt-h");
        assert_eq!(menu_open(cx), Some(4));
        assert_eq!(search(&commander, cx), None, "Alt-H ends the quick search");
        // From one open menu straight to another.
        cx.simulate_keystrokes("alt-c");
        assert_eq!(menu_open(cx), Some(2));
        cx.simulate_keystrokes("alt-m");
        assert_eq!(menu_open(cx), Some(1));
        cx.simulate_keystrokes("alt-s");
        assert_eq!(menu_open(cx), Some(3));
        cx.simulate_keystrokes("alt-s");
        assert_eq!(menu_open(cx), Some(3), "no toggle");
        // Other Alt letters are still ignored while a menu is open.
        cx.simulate_keystrokes("alt-x");
        assert_eq!(menu_open(cx), Some(3));
        cx.simulate_keystrokes("escape");
        assert_eq!(menu_open(cx), None);
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 3);
    }

    #[gpui_kit::test]
    fn the_mark_menu_names_the_keypad_keys_like_tc(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("alt-m");
        assert_eq!(menu_open(cx), Some(1));
        for keys in ["Num +", "Num -", "Num *", "Alt+Num +", "Alt+Num -"] {
            assert!(bounds(cx, format!("menu-key-{keys}")).is_some(), "{keys}");
        }
        // Not gpui's names for them; other items keep gpui-component's key.
        assert!(bounds(cx, "kbd:ctrl-a".into()).is_some());
        assert!(bounds(cx, "kbd:add".into()).is_none());
        // The items still run their actions.
        cx.simulate_keystrokes("down down down down down enter");
        assert_eq!(menu_open(cx), None);
    }

    /// The longest menu shows whole where it fits (gpui-component's own cap
    /// is half the window), else it scrolls inside the window.
    #[gpui_kit::test]
    fn the_files_menu_uses_the_room_below_the_bar(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (first, last) = ("kbd:f3", "kbd:alt-f4"); // View and Quit
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(800.0)));
        cx.simulate_keystrokes("alt-f");
        assert!(shown_in(cx, first, "menu-popup"));
        assert!(shown_in(cx, last, "menu-popup"));
        assert!(inside_window(cx, "menu-popup"));
        cx.simulate_keystrokes("escape");

        cx.simulate_resize(gpui_kit::size(px(1000.0), px(400.0)));
        cx.simulate_keystrokes("alt-f");
        assert!(shown_in(cx, first, "menu-popup"));
        assert!(!shown_in(cx, last, "menu-popup"));
        assert!(inside_window(cx, "menu-popup"));
        let menu = bounds(cx, "menu-popup".into()).unwrap();
        let title = bounds(cx, "menu-Files".into()).unwrap();
        assert!(menu.top() >= title.bottom(), "{menu:?} covers {title:?}");
        // Up from nothing selected goes to the last item.
        cx.simulate_keystrokes("up");
        assert!(shown_in(cx, last, "menu-popup"));
    }

    /// gpui-component's own scrollbar covered the keys (owner, 2026-12-14).
    #[gpui_kit::test]
    fn a_scrolling_menus_scrollbar_leaves_the_keys_free(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(400.0)));
        cx.simulate_keystrokes("alt-f up");
        assert!(shown_in(cx, "kbd:alt-f4", "menu-popup"));
        let menu = bounds(cx, "menu-popup".into()).unwrap();
        let key = bounds(cx, "kbd:alt-f4".into()).unwrap();
        let bar = cx.update(|_, cx| crate::scroll_area::scrollbar_width(cx));
        assert!(key.right() <= menu.right() - bar, "{key:?} in {menu:?}");
    }

    #[gpui_kit::test]
    fn the_commands_menu_shows_the_shared_clipboards_whole_chords(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("alt-c");
        assert_eq!(menu_open(cx), Some(2));
        for keys in ["Ctrl+K Ctrl+C", "Ctrl+K Ctrl+V"] {
            assert!(bounds(cx, format!("menu-key-{keys}")).is_some(), "{keys}");
        }
    }

    #[gpui_kit::test]
    fn mark_deselect_all_clears_the_selection(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("ctrl-a");
        assert_eq!(selected(&commander, Side::Left, cx), ["a", "b", "f"]);
        // Mark > Deselect all, the second item.
        cx.simulate_keystrokes("alt-m down down enter");
        assert_eq!(menu_open(cx), None);
        assert!(selected(&commander, Side::Left, cx).is_empty());
    }

    #[gpui_kit::test]
    fn left_and_right_wrap_between_menus(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("f10 left");
        assert_eq!(menu_open(cx), Some(4));
        cx.simulate_keystrokes("right");
        assert_eq!(menu_open(cx), Some(0));
    }

    #[gpui_kit::test]
    fn escape_closes_the_menu_and_keys_reach_the_panel_again(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("f10 down escape");
        assert_eq!(menu_open(cx), None);
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 1);
        cx.simulate_keystrokes("f10 f10");
        assert_eq!(menu_open(cx), None);
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 2);
    }

    #[gpui_kit::test]
    fn menu_rename_opens_the_prompt_with_focus_in_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("down"); // on "a"
        // Files > Rename is the 8th item.
        cx.simulate_keystrokes("f10 down down down down down down down down enter");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        cx.simulate_input("z");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(tmp.path().join("z").is_dir());
    }

    #[gpui_kit::test]
    fn menu_hidden_files_toggles_like_ctrl_dot(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        // Show is the 4th menu, Hidden files its first item.
        cx.simulate_keystrokes("f10 right right right down enter");
        assert!(commander.read_with(cx, |c, _| c.shows_hidden()));
    }

    #[gpui_kit::test]
    fn clicking_a_title_opens_and_closes_its_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        click(cx, "menu-Commands", 1);
        assert_eq!(menu_open(cx), Some(2));
        click(cx, "menu-Commands", 1);
        assert_eq!(menu_open(cx), None);
    }

    #[gpui_kit::test]
    fn clicking_a_title_ends_the_quick_search(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("b");
        assert!(search(&commander, cx).is_some());
        click(cx, "menu-Files", 1);
        assert_eq!(menu_open(cx), Some(0));
        assert_eq!(search(&commander, cx), None);
    }

    #[gpui_kit::test]
    fn alt_f4_quits_while_a_menu_is_open(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let quit = std::rc::Rc::new(std::cell::Cell::new(false));
        cx.update(|_, cx| {
            let quit = quit.clone();
            cx.on_action(move |_: &crate::actions::Quit, _| quit.set(true));
        });
        cx.simulate_keystrokes("f10");
        assert_eq!(menu_open(cx), Some(0));
        cx.simulate_keystrokes("alt-f4");
        assert!(quit.get());
    }

    #[gpui_kit::test]
    fn hovering_another_title_switches_an_open_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        click(cx, "menu-Files", 1);
        let position = center(cx, "menu-Show");
        cx.simulate_mouse_move(position, None, gpui_kit::Modifiers::default());
        assert_eq!(menu_open(cx), Some(3));
    }

    #[gpui_kit::test]
    fn clicking_an_item_runs_it(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        click(cx, "menu-Show", 1);
        // The first item (Hidden files) sits at the top of the popup.
        let popup = bounds(cx, "menu-popup".into()).expect("popup drawn");
        let at = gpui_kit::point(popup.center().x, popup.top() + gpui_kit::px(16.0));
        click_at(cx, at, 1);
        assert!(commander.read_with(cx, |c, _| c.shows_hidden()));
        assert_eq!(menu_open(cx), None);
    }

    #[gpui_kit::test]
    fn clicking_the_panels_closes_the_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("f10");
        click(cx, "row-left-1", 1);
        assert_eq!(menu_open(cx), None);
    }

    // Lone Alt and keys while a menu is open.

    fn alt_tap(cx: &mut VisualTestContext) {
        cx.simulate_modifiers_change(gpui_kit::Modifiers::alt());
        cx.simulate_modifiers_change(gpui_kit::Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_lone_alt_opens_and_closes_the_menu(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        alt_tap(cx);
        assert_eq!(menu_open(cx), Some(0));
        alt_tap(cx);
        assert_eq!(menu_open(cx), None);
        cx.simulate_keystrokes("down");
        assert_eq!(cursor(&commander, Side::Left, cx), 1);
    }

    #[gpui_kit::test]
    fn alt_z_does_not_open_the_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_modifiers_change(gpui_kit::Modifiers::alt());
        cx.simulate_keystrokes("alt-z");
        cx.simulate_modifiers_change(gpui_kit::Modifiers::none());
        assert_eq!(menu_open(cx), None);
    }

    #[gpui_kit::test]
    fn alt_click_does_not_open_the_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_modifiers_change(gpui_kit::Modifiers::alt());
        click(cx, "row-left-1", 1);
        cx.simulate_modifiers_change(gpui_kit::Modifiers::none());
        assert_eq!(menu_open(cx), None);
    }

    #[gpui_kit::test]
    fn alt_released_after_a_window_switch_does_not_open_the_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_modifiers_change(gpui_kit::Modifiers::alt());
        cx.deactivate_window();
        activate(cx);
        cx.simulate_modifiers_change(gpui_kit::Modifiers::none());
        assert_eq!(menu_open(cx), None);
        // The next lone Alt works again.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        alt_tap(cx);
        assert_eq!(menu_open(cx), Some(0));
    }

    #[gpui_kit::test]
    fn deactivating_the_window_closes_the_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("f10");
        cx.deactivate_window();
        assert_eq!(menu_open(cx), None);
    }

    #[gpui_kit::test]
    fn keys_other_than_navigation_are_ignored_while_the_menu_is_open(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("f10");
        cx.simulate_keystrokes("f7");
        cx.simulate_input("x");
        cx.simulate_keystrokes("tab ctrl-a space");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(menu_open(cx), Some(0));
        assert_eq!(search(&commander, cx), None);
        assert!(selected(&commander, Side::Left, cx).is_empty());
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
        assert!(!tmp.path().join("x").exists());
        cx.simulate_keystrokes("escape down");
        assert_eq!(cursor(&commander, Side::Left, cx), 1);
    }

    #[gpui_kit::test]
    fn a_lone_alt_in_a_dialog_does_nothing(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("f7");
        cx.run_until_parked();
        alt_tap(cx);
        assert_eq!(menu_open(cx), None);
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn alt_held_while_switching_into_the_window_does_not_open_the_menu(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.deactivate_window();
        // Wayland reports the held Alt right after the window gets focus.
        activate(cx);
        alt_tap(cx);
        assert_eq!(menu_open(cx), None);
        // A lone Alt a moment later works.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        alt_tap(cx);
        assert_eq!(menu_open(cx), Some(0));
    }

    #[gpui_kit::test]
    fn a_dialog_opening_closes_the_menu(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        activate(cx); // gpui reports focus changes for the active window only
        cx.simulate_keystrokes("f10");
        // E.g. a file operation's error summary arriving while the menu is open.
        cx.dispatch_action(crate::actions::About);
        cx.run_until_parked();
        assert!(dialog_open(cx));
        assert_eq!(menu_open(cx), None);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        // Typing reaches the panels again.
        cx.simulate_input("f");
        assert_eq!(search(&commander, cx).as_deref(), Some("f"));
    }
}

#[gpui_kit::test]
fn rows_show_icons_unless_turned_off(cx: &mut TestAppContext) {
    let (_tmp, commander, cx) = open(cx);
    // Rows: "..", a, b, f.
    for ix in 0..4 {
        let selector: &'static str = format!("icon-left-{ix}").leak();
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    commander.update(cx, |c, cx| {
        c.set_icons(false);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("icon-left-1").is_none());
    assert!(cx.debug_bounds("row-left-1").is_some());
}

#[gpui_kit::test]
fn ctrl_r_applies_a_hand_edited_icons_key(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "", cx);
    assert!(cx.debug_bounds("icon-left-1").is_some());
    std::fs::write(&path, "icons = false\n").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert!(cx.debug_bounds("icon-left-1").is_none());
}

#[gpui_kit::test]
fn the_update_switch_sits_right_above_the_log_switch(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    let y = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).unwrap().top();
    assert!(y(cx, "settings-sort") < y(cx, "settings-updates"));
    assert!(y(cx, "settings-updates") < y(cx, "settings-log"));
}

#[gpui_kit::test]
fn the_settings_use_two_columns_while_the_window_has_room(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    let x = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).unwrap().origin.x;
    // 640 px of dialog and 32 of margin fit in 1000 at 100% (and 150%).
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1000.0), gpui_kit::px(800.0)));
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    assert!(
        x(cx, "settings-icons") > x(cx, "settings-editor"),
        "side by side"
    );
    // A narrow window: one column, checked while the dialog is open.
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(600.0), gpui_kit::px(800.0)));
    cx.run_until_parked();
    assert_eq!(
        x(cx, "settings-icons"),
        x(cx, "settings-editor"),
        "one column"
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1000.0), gpui_kit::px(800.0)));
    // 26 px: 1040 px of dialog no longer fit.
    for _ in 0..10 {
        cx.simulate_keystrokes("ctrl-=");
    }
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    assert_eq!(
        x(cx, "settings-icons"),
        x(cx, "settings-editor"),
        "zoomed in"
    );
}

#[gpui_kit::test]
fn the_icons_switch_turns_icons_off_at_once_and_saves(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    let path = use_config(cfg.path(), "# mine\nlog = false\n", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    click(cx, "settings-icons", 1);
    cx.run_until_parked();
    assert!(cx.debug_bounds("icon-left-1").is_none());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# mine"), "{text}");
    assert!(text.lines().any(|l| l == "icons = false"), "{text}");
    click(cx, "settings-icons", 1);
    cx.run_until_parked();
    assert!(cx.debug_bounds("icon-left-1").is_some());
}

mod mounts {
    use super::*;
    use yagni_commander_core::mounts::Place;

    /// Entries Root -> the test folder, Home -> a, bee -> b, box -> b/c.
    pub(super) fn use_places(tmp: &tempfile::TempDir, cx: &mut VisualTestContext) {
        std::fs::create_dir(tmp.path().join("b/c")).unwrap();
        let places =
            [("Root", ""), ("Home", "a"), ("bee", "b"), ("box", "b/c")].map(|(label, path)| {
                Place {
                    label: label.into(),
                    path: if path.is_empty() {
                        tmp.path().to_path_buf()
                    } else {
                        tmp.path().join(path)
                    },
                }
            });
        file_manager(cx).update(cx, |this, _| this.places = Some(places.to_vec()));
    }

    fn open_side(cx: &mut VisualTestContext) -> Option<Side> {
        cx.run_until_parked();
        file_manager(cx).read_with(cx, |this, _| this.mounts.as_ref().map(|open| open.side))
    }

    fn highlight(cx: &mut VisualTestContext) -> usize {
        file_manager(cx).read_with(cx, |this, cx| {
            this.mounts.as_ref().unwrap().popup.read(cx).highlight()
        })
    }

    #[gpui_kit::test]
    fn settings_alt_letters_toggle_switches_and_reach_the_fields(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-i");
        cx.run_until_parked();
        assert!(cx.debug_bounds("icon-left-1").is_none());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.lines().any(|l| l == "icons = false"), "{text}");
        // Alt-E: Editor, its text selected; Alt-G from there toggles Git.
        cx.simulate_keystrokes("alt-e");
        cx.simulate_input("vi");
        cx.simulate_keystrokes("alt-g");
        cx.run_until_parked();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.lines().any(|l| l == "git = false"), "{text}");
        let view = file_manager(cx).read_with(cx, |this, _| this.settings.clone().unwrap());
        assert_eq!(view.read_with(cx, |v, cx| v.editor_text(cx)), "vi");
        // Alt-R: Terminal.
        cx.simulate_keystrokes("alt-r");
        cx.simulate_input("foot");
        assert_eq!(view.read_with(cx, |v, cx| v.terminal_text(cx)), "foot");
        // Alt-H: Shared clipboard.
        cx.simulate_keystrokes("alt-h");
        cx.simulate_input("box");
        assert_eq!(view.read_with(cx, |v, cx| v.shared_text(cx)), "box");
        cx.simulate_keystrokes("alt-t");
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, cx| v.theme_open(cx)));
    }

    #[gpui_kit::test]
    fn the_mouse_moves_the_highlight(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f1");
        hover(cx, "mounts-row-3");
        assert_eq!(highlight(cx), 3);
        hover(cx, "mounts-row-1");
        assert_eq!(highlight(cx), 1);
        cx.simulate_keystrokes("enter");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    }

    #[gpui_kit::test]
    fn alt_f1_opens_the_left_dropdown_and_escape_closes_it(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f1");
        assert_eq!(open_side(cx), Some(Side::Left));
        assert!(bounds(cx, "mounts-row-3".into()).is_some());
        assert_eq!(highlight(cx), 0, "on the entry holding the folder");
        cx.simulate_keystrokes("down up up");
        assert_eq!(highlight(cx), 3, "wraps");
        cx.simulate_keystrokes("escape");
        assert_eq!(open_side(cx), None);
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        cx.simulate_keystrokes("down");
        assert_eq!(
            cursor(&commander, Side::Left, cx),
            1,
            "keys reach the panel"
        );
    }

    #[gpui_kit::test]
    fn a_long_dropdown_scrolls_to_the_highlight(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let places: Vec<_> = (0..60)
            .map(|i| Place {
                label: format!("m{i}"),
                path: tmp.path().join(format!("m{i}")),
            })
            .collect();
        file_manager(cx).update(cx, |this, _| this.places = Some(places));
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(600.0)));
        cx.simulate_keystrokes("alt-f1");
        assert!(inside_window(cx, "mounts-popup"));
        assert!(!shown_in(cx, "mounts-row-59", "mounts-list"));
        cx.simulate_keystrokes("up");
        assert_eq!(highlight(cx), 59);
        assert!(shown_in(cx, "mounts-row-59", "mounts-list"));
        // The scrollbar covers no row: they end where it starts.
        let row = bounds(cx, "mounts-row-59".into()).unwrap();
        let list = bounds(cx, "mounts-list".into()).unwrap();
        let width = cx.update(|_, cx| crate::scroll_area::scrollbar_width(cx));
        assert_eq!(width, px(8.0));
        assert_eq!(row.right(), list.right() - width);
    }

    #[gpui_kit::test]
    fn a_short_dropdown_leaves_no_room_for_a_scrollbar(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f1");
        assert!(shown_in(cx, "mounts-row-3", "mounts-list"));
        let row = bounds(cx, "mounts-row-3".into()).unwrap();
        let list = bounds(cx, "mounts-list".into()).unwrap();
        assert_eq!(row.right(), list.right());
    }

    #[gpui_kit::test]
    fn alt_f2_navigates_the_right_panel_and_makes_it_active(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f2");
        assert_eq!(open_side(cx), Some(Side::Right));
        cx.simulate_keystrokes("down down enter");
        assert_eq!(open_side(cx), None);
        assert_eq!(path(&commander, Side::Right, cx), tmp.path().join("b"));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Right));
        // Reopened, it starts on the entry holding the folder.
        cx.simulate_keystrokes("alt-f2");
        assert_eq!(highlight(cx), 2);
    }

    #[gpui_kit::test]
    fn escape_leaves_the_active_side_as_it_was(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f2 escape");
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
    }

    #[gpui_kit::test]
    fn a_letter_moves_or_goes_at_once_when_unique(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f1 b");
        assert_eq!(highlight(cx), 2);
        cx.simulate_keystrokes("shift-b");
        assert_eq!(highlight(cx), 3);
        cx.simulate_keystrokes("b");
        assert_eq!(highlight(cx), 2, "wraps");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path(), "not yet");
        cx.simulate_keystrokes("h");
        assert_eq!(open_side(cx), None);
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    }

    #[gpui_kit::test]
    fn other_keys_are_ignored_while_it_is_open(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f1 f7 tab space ctrl-a x alt-f2");
        assert_eq!(open_side(cx), Some(Side::Left));
        assert!(!dialog_open(cx), "F7 did nothing");
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
        assert!(selected(&commander, Side::Left, cx).is_empty());
        assert_eq!(search(&commander, cx), None, "x started no search");
    }

    #[gpui_kit::test]
    fn the_button_opens_and_closes_it_and_a_click_picks(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        click(cx, "mounts-right", 1);
        assert_eq!(open_side(cx), Some(Side::Right));
        click(cx, "mounts-right", 1);
        assert_eq!(open_side(cx), None, "a second click closes it");
        click(cx, "mounts-right", 1);
        click(cx, "mounts-left", 1);
        assert_eq!(open_side(cx), Some(Side::Left), "the other side's opens");
        click(cx, "mounts-row-1", 1);
        assert_eq!(open_side(cx), None);
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    }

    #[gpui_kit::test]
    fn a_click_elsewhere_closes_it(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f1");
        click(cx, "row-right-1", 1);
        assert_eq!(open_side(cx), None);
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    }

    #[gpui_kit::test]
    fn it_opens_where_the_hotlist_popup_opens(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_places(&tmp, cx);
        for keys in ["alt-f1", "tab alt-f2"] {
            cx.simulate_keystrokes(keys);
            let mounts = bounds(cx, "mounts-popup".into()).unwrap();
            cx.simulate_keystrokes("escape ctrl-d");
            let hotlist = bounds(cx, "hotlist-popup".into()).unwrap();
            cx.simulate_keystrokes("escape");
            assert_eq!(mounts.origin, hotlist.origin, "{keys}");
        }
    }

    #[gpui_kit::test]
    fn it_has_a_title_at_the_top(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_places(&tmp, cx);
        cx.simulate_keystrokes("alt-f1");
        let popup = bounds(cx, "mounts-popup".into()).unwrap();
        let title = bounds(cx, "mounts-title".into()).unwrap();
        assert_eq!(
            title.top(),
            popup.top() + px(1.0),
            "nothing above the title"
        );
    }

    #[gpui_kit::test]
    fn the_button_holds_the_folder_glyph_at_the_left_of_the_path(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        let button = bounds(cx, "mounts-left".into()).unwrap();
        let pwd = bounds(cx, "pwd-left".into()).unwrap();
        let tab = bounds(cx, "tab-left-0".into()).unwrap();
        assert!(button.contains(&pwd.center()));
        assert!(button.origin.x - tab.origin.x < px(8.0), "at the left");
        // The glyph stays where it was before the button: past the 1 px
        // border, 10 px in.
        assert_eq!(pwd.origin.x - tab.origin.x, px(11.0));
        // Without icons the chevron alone stays clickable.
        commander.update(cx, |c, cx| {
            c.set_icons(false);
            cx.notify();
        });
        click(cx, "mounts-left", 1);
        assert_eq!(open_side(cx), Some(Side::Left));
    }

    #[gpui_kit::test]
    fn the_hotlist_and_the_dropdown_replace_each_other(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_places(&tmp, cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        // The hotlist popup opens over the left path header, so the right
        // side's button.
        cx.simulate_keystrokes("ctrl-d");
        click(cx, "mounts-right", 1);
        assert_eq!(open_side(cx), Some(Side::Right));
        assert!(!super::hotlist::hotlist_open(cx));
    }
}

mod cursor_focus {
    use super::*;

    /// Whether each side's cursor bar is bright, (left, right).
    fn bright(cx: &mut VisualTestContext) -> (bool, bool) {
        cx.run_until_parked();
        let (left, right) =
            file_manager(cx).read_with(cx, |this, _| (this.left.clone(), this.right.clone()));
        cx.update(|window, cx| {
            (
                left.read(cx).cursor_bright(window, cx),
                right.read(cx).cursor_bright(window, cx),
            )
        })
    }

    #[gpui_kit::test]
    fn only_the_active_panel_is_bright_while_it_has_focus(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        assert_eq!(bright(cx), (true, false));
        cx.simulate_keystrokes("tab");
        assert_eq!(bright(cx), (false, true));
    }

    #[gpui_kit::test]
    fn popups_mute_the_cursor(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        activate(cx);
        super::mounts::use_places(&tmp, cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        for keys in ["alt-f1", "alt-f2", "ctrl-d"] {
            cx.simulate_keystrokes(keys);
            assert_eq!(bright(cx), (false, false), "{keys}");
            cx.simulate_keystrokes("escape");
            assert_eq!(bright(cx), (true, false), "{keys} closed");
        }
    }

    #[gpui_kit::test]
    fn a_dialog_mutes_the_cursor(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("f7");
        assert!(dialog_open(cx));
        assert_eq!(bright(cx), (false, false));
        cx.simulate_keystrokes("escape");
        assert!(!dialog_open(cx));
        assert_eq!(bright(cx), (true, false));
    }

    #[gpui_kit::test]
    fn another_window_in_front_mutes_the_cursor(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.deactivate_window();
        assert_eq!(bright(cx), (false, false));
        activate(cx);
        assert_eq!(bright(cx), (true, false));
    }
}

mod hotlist {
    use super::*;

    /// A config with entries &Alpha -> a and &Beta -> b (in the test
    /// folder), plus `extra` entries as (name, path).
    pub(super) fn use_hotlist(
        tmp: &tempfile::TempDir,
        cfg: &tempfile::TempDir,
        extra: &[(&str, &str)],
        cx: &mut VisualTestContext,
    ) -> std::path::PathBuf {
        let mut text = String::new();
        let a = tmp.path().join("a").display().to_string();
        let b = tmp.path().join("b").display().to_string();
        for (name, path) in [("&Alpha", a.as_str()), ("&Beta", b.as_str())]
            .into_iter()
            .chain(extra.iter().copied())
        {
            text += &format!("[[hotlist]]\nname = \"{name}\"\npath = \"{path}\"\n\n");
        }
        use_config(cfg.path(), &text, cx)
    }

    pub(super) fn hotlist_open(cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        file_manager(cx).read_with(cx, |this, _| this.hotlist.is_some())
    }

    fn highlight(cx: &mut VisualTestContext) -> usize {
        file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist.as_ref().unwrap().popup.read(cx).highlight()
        })
    }

    #[gpui_kit::test]
    fn ctrl_d_and_a_letter_go_to_that_folder(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d");
        assert!(hotlist_open(cx));
        assert!(bounds(cx, "hotlist-row-0".into()).is_some());
        cx.simulate_keystrokes("b");
        assert!(!hotlist_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
        // Upper case works too, and keys reach the panel again.
        cx.simulate_keystrokes("backspace ctrl-d shift-a");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    }

    #[gpui_kit::test]
    fn typing_searches_the_names_once_no_mark_takes_the_letter(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a").display().to_string();
        let b = tmp.path().join("b").display().to_string();
        use_hotlist(&tmp, &cfg, &[("Foo", &a), ("Folder", &b)], cx);
        // Rows: Alpha, Beta, Foo, Folder, Add current folder, Configure...
        cx.simulate_keystrokes("ctrl-d f");
        assert!(hotlist_open(cx), "no entry marks f: a search");
        assert_eq!(highlight(cx), 2);
        cx.simulate_keystrokes("o l");
        assert_eq!(highlight(cx), 3, "fol");
        cx.simulate_keystrokes("x a");
        assert!(hotlist_open(cx), "a extends the search, no mark");
        assert_eq!(highlight(cx), 3, "no name starts with folx or fola");
        // Up and Down end the search: the next letter is a mark again.
        cx.simulate_keystrokes("up");
        assert_eq!(highlight(cx), 2);
        cx.simulate_keystrokes("a");
        assert!(!hotlist_open(cx), "a picks Alpha");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
        cx.simulate_keystrokes("backspace ctrl-d f o l enter");
        assert!(!hotlist_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    #[gpui_kit::test]
    fn arrows_wrap_enter_picks_and_escape_closes(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d");
        assert_eq!(highlight(cx), 0);
        // Rows: Alpha, Beta, Add current folder, Configure...
        cx.simulate_keystrokes("up");
        assert_eq!(highlight(cx), 3);
        cx.simulate_keystrokes("down down");
        assert_eq!(highlight(cx), 1);
        cx.simulate_keystrokes("escape");
        assert!(!hotlist_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        cx.simulate_keystrokes("down");
        assert_eq!(
            cursor(&commander, Side::Left, cx),
            1,
            "keys reach the panel"
        );
        cx.simulate_keystrokes("ctrl-d down enter");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    #[gpui_kit::test]
    fn a_click_picks_a_row(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d");
        click(cx, "hotlist-row-1", 1);
        assert!(!hotlist_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    #[gpui_kit::test]
    fn the_mouse_moves_the_highlight(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d");
        // Also the rows below the list: Configure...
        for row in [3, 2, 1] {
            hover(cx, &format!("hotlist-row-{row}"));
            assert_eq!(highlight(cx), row);
        }
        // Off the rows it stays, and the keys go on from it.
        hover(cx, "hotlist-title");
        assert_eq!(highlight(cx), 1);
        cx.simulate_keystrokes("up down enter");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    #[gpui_kit::test]
    fn a_still_mouse_leaves_the_highlight_to_the_keys(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d");
        let at = center(cx, "hotlist-row-2");
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        // Opens under the mouse.
        cx.simulate_keystrokes("ctrl-d");
        cx.run_until_parked();
        assert_eq!(highlight(cx), 0);
        cx.simulate_keystrokes("down");
        assert_eq!(highlight(cx), 1);
        hover(cx, "hotlist-row-2");
        assert_eq!(highlight(cx), 2);
    }

    #[gpui_kit::test]
    fn other_keys_are_ignored_while_it_is_open(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d f7 tab space ctrl-a x");
        assert!(hotlist_open(cx));
        assert!(!dialog_open(cx), "F7 did nothing");
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
        assert!(selected(&commander, Side::Left, cx).is_empty());
        assert_eq!(search(&commander, cx), None, "x started no search");
    }

    #[gpui_kit::test]
    fn the_first_of_two_entries_with_a_letter_wins(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let f = tmp.path().display().to_string();
        use_hotlist(&tmp, &cfg, &[("&alpha too", f.as_str())], cx);
        cx.simulate_keystrokes("ctrl-d a");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    }

    #[gpui_kit::test]
    fn the_popup_opens_right_under_the_path_header(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        let under_header = |tab: &str, cx: &mut VisualTestContext| {
            let tab = bounds(cx, tab.into()).unwrap();
            let level = cx.update(|_, cx| Zoom::get(cx).ui);
            tab.bottom()
                + px(crate::zoom::scaled(
                    crate::panel_view::HEADER_HEIGHT + POPUP_INSET,
                    level,
                ))
        };
        for (keys, tab) in [
            ("ctrl-d", "tab-left-0"),
            ("escape tab ctrl-d", "tab-right-0"),
        ] {
            cx.simulate_keystrokes(keys);
            let popup = bounds(cx, "hotlist-popup".into()).unwrap();
            assert_eq!(popup.origin.y, under_header(tab, cx), "{keys}");
        }
        cx.simulate_keystrokes("escape");
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cx.simulate_keystrokes("tab ctrl-d");
        let popup = bounds(cx, "hotlist-popup".into()).unwrap();
        assert_eq!(popup.origin.y, under_header("tab-left-0", cx), "zoomed");
    }

    #[gpui_kit::test]
    fn the_popup_shows_names_not_paths(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let long = format!("/{}", "deep/".repeat(60));
        use_hotlist(&tmp, &cfg, &[("Far", &long)], cx);
        cx.simulate_keystrokes("ctrl-d");
        // A path would widen the popup past its minimum width.
        let popup = bounds(cx, "hotlist-popup".into()).unwrap();
        assert_eq!(popup.size.width, px(260.0));
    }

    #[gpui_kit::test]
    fn a_long_list_scrolls_inside_the_window_and_follows_the_highlight(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let names: Vec<_> = (0..60).map(|i| format!("Folder {i}")).collect();
        let extra: Vec<_> = names.iter().map(|n| (n.as_str(), "/nowhere")).collect();
        use_hotlist(&tmp, &cfg, &extra, cx);
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(600.0)));
        cx.simulate_keystrokes("ctrl-d");
        assert!(shown_in(cx, "hotlist-row-0", "hotlist-list"));
        assert!(!shown_in(cx, "hotlist-row-61", "hotlist-list"));
        assert!(inside_window(cx, "hotlist-popup"));
        assert!(inside_window(cx, "hotlist-row-63"), "Configure stays shown");
        // Up from the first goes round to Configure, then Add, then the
        // last entry.
        cx.simulate_keystrokes("up up up");
        assert_eq!(highlight(cx), 61);
        assert!(shown_in(cx, "hotlist-row-61", "hotlist-list"));
        cx.simulate_keystrokes("down down down");
        assert_eq!(highlight(cx), 0, "round to the first");
        assert!(shown_in(cx, "hotlist-row-0", "hotlist-list"));
    }

    #[gpui_kit::test]
    fn configure_scrolls_its_list_to_the_cursor(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let names: Vec<_> = (0..60).map(|i| format!("Folder {i}")).collect();
        let extra: Vec<_> = names.iter().map(|n| (n.as_str(), "/nowhere")).collect();
        use_hotlist(&tmp, &cfg, &extra, cx);
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(600.0)));
        cx.simulate_keystrokes("ctrl-d up enter");
        assert!(file_manager(cx).read_with(cx, |this, _| this.hotlist_dialog.is_some()));
        assert!(!shown_in(cx, "hotlist-entry-61", "hotlist-entries"));
        cx.simulate_keystrokes("up");
        assert!(shown_in(cx, "hotlist-entry-61", "hotlist-entries"));
        assert!(inside_window(cx, "button-OK"));
    }

    #[gpui_kit::test]
    fn rows_are_as_tall_as_menu_items(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d");
        // gpui-component's menu items are 26 px (`PopupMenu`, Size::Medium).
        for ix in 0..4 {
            let row = bounds(cx, format!("hotlist-row-{ix}")).unwrap();
            assert_eq!(row.size.height, px(26.0), "row {ix}");
        }
    }

    #[gpui_kit::test]
    fn the_right_panel_gets_its_own_popup_and_navigation(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("tab ctrl-d");
        let side = file_manager(cx).read_with(cx, |this, _| this.hotlist.as_ref().unwrap().side);
        assert_eq!(side, Side::Right);
        let row = bounds(cx, "hotlist-row-0".into()).unwrap();
        let divider = bounds(cx, "divider".into()).unwrap();
        assert!(
            row.origin.x > divider.origin.x,
            "drawn over the right panel"
        );
        cx.simulate_keystrokes("a");
        assert_eq!(path(&commander, Side::Right, cx), tmp.path().join("a"));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    }

    #[gpui_kit::test]
    fn a_missing_folder_shows_its_error_and_the_panel_stays(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let gone = tmp.path().join("gone").display().to_string();
        use_hotlist(&tmp, &cfg, &[("&Gone", gone.as_str())], cx);
        cx.simulate_keystrokes("ctrl-d g");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        assert!(commander.read_with(cx, |c, _| c.error().is_some()));
    }

    #[gpui_kit::test]
    fn ctrl_d_ends_the_quick_search(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("f ctrl-d");
        assert_eq!(search(&commander, cx), None);
        assert!(hotlist_open(cx));
    }

    #[gpui_kit::test]
    fn ctrl_d_does_nothing_while_the_panel_loads(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        enter_held_a(&tmp, cx);
        assert!(loading(&commander, cx));
        cx.simulate_keystrokes("ctrl-d");
        assert!(!hotlist_open(cx));
        release(&tmp);
    }

    #[gpui_kit::test]
    fn focus_leaving_closes_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-d");
        assert!(hotlist_open(cx));
        click(cx, "row-right-1", 1);
        assert!(!hotlist_open(cx));
    }

    #[gpui_kit::test]
    fn deactivating_the_window_closes_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-d");
        assert!(hotlist_open(cx));
        cx.deactivate_window();
        assert!(!hotlist_open(cx));
    }

    #[gpui_kit::test]
    fn the_quit_key_still_quits_while_it_is_open(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        let quit = std::rc::Rc::new(std::cell::Cell::new(false));
        cx.update(|_, cx| {
            let quit = quit.clone();
            cx.on_action(move |_: &crate::actions::Quit, _| quit.set(true));
        });
        cx.simulate_keystrokes("ctrl-d");
        assert!(hotlist_open(cx));
        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-q"
        } else {
            "alt-f4"
        });
        assert!(quit.get());
    }

    #[cfg(target_os = "linux")]
    #[gpui_kit::test]
    fn the_menu_bar_opens_it_from_the_keyboard(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        activate(cx);
        // Commands > Directory hotlist, the fifth item.
        cx.simulate_keystrokes("f10 right right down down down down down enter");
        assert!(hotlist_open(cx), "the closing menu leaves it open");
        cx.simulate_keystrokes("b");
        assert!(!hotlist_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    #[gpui_kit::test]
    fn a_failed_save_shows_why_and_keeps_the_entry_for_the_session(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        let before = std::fs::read_to_string(&file).unwrap();
        // The atomic write puts a temporary file next to the config.
        std::fs::set_permissions(cfg.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
        cx.simulate_keystrokes("ctrl-d up up enter");
        cx.simulate_input("&Here");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        std::fs::set_permissions(cfg.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            box_text(cx).starts_with("Hotlist not saved\n"),
            "{}",
            box_text(cx)
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        assert_eq!(config(cx).hotlist.len(), 3, "used until the app quits");
    }

    #[gpui_kit::test]
    fn the_commands_menu_opens_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        cx.dispatch_action(crate::actions::DirectoryHotlist);
        assert!(hotlist_open(cx));
    }

    pub(super) fn saved_hotlist(
        cfg: &std::path::Path,
    ) -> Vec<yagni_commander_core::config::HotlistEntry> {
        let text = std::fs::read_to_string(cfg).unwrap();
        toml::from_str::<yagni_commander_core::Config>(&text)
            .unwrap()
            .hotlist
    }

    #[gpui_kit::test]
    fn add_current_folder_is_refused_inside_an_archive(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = super::archive_browsing::inside_zip(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        cx.simulate_keystrokes("ctrl-d up up enter");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            format!(
                "Inside an archive\n{}",
                yagni_commander_core::archive::IN_ARCHIVE
            )
        );
        assert_eq!(saved_hotlist(&file).len(), 2, "nothing added");
    }

    #[gpui_kit::test]
    fn add_current_folder_asks_for_a_name_and_saves(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        // Rows: Alpha, Beta, Add, Configure. Up twice from Alpha is Add.
        cx.simulate_keystrokes("ctrl-d up up enter");
        assert!(dialog_open(cx), "name prompt");
        // The folder's name is preselected: typing replaces it.
        cx.simulate_input("&Here");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        let saved = saved_hotlist(&file);
        assert_eq!(saved.len(), 3);
        assert_eq!(saved[2].name, "&Here");
        assert_eq!(saved[2].path, tmp.path().display().to_string());
        assert_eq!(config(cx).hotlist, saved, "applied at once");
        // The new entry works right away.
        cx.simulate_keystrokes("down enter ctrl-d h");
        assert_eq!(
            path(&commander_of(cx), Side::Left, cx),
            tmp.path(),
            "back via its letter"
        );
    }

    #[gpui_kit::test]
    fn the_name_prompt_starts_with_the_folder_name(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_config(cfg.path(), "", cx);
        // Empty hotlist: rows are Add, Configure; Enter on Add, Enter again
        // accepts the suggested name.
        cx.simulate_keystrokes("ctrl-d enter");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let saved = saved_hotlist(&file);
        let name = tmp
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(saved[0].name, name);
    }

    #[gpui_kit::test]
    fn escape_in_the_name_prompt_adds_nothing(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        let before = std::fs::read_to_string(&file).unwrap();
        cx.simulate_keystrokes("ctrl-d up up enter");
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }

    #[gpui_kit::test]
    fn a_broken_config_refuses_add_but_entries_still_work(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_config(cfg.path(), "log = maybe\n", cx);
        // The app keeps entries it had before the file broke.
        cx.update(|_, cx| {
            let current = cx.global_mut::<crate::config_state::CurrentConfig>();
            current.config.hotlist = vec![yagni_commander_core::config::HotlistEntry {
                name: "&Alpha".into(),
                path: tmp.path().join("a").display().to_string(),
            }];
        });
        cx.simulate_keystrokes("ctrl-d down enter"); // Add
        cx.run_until_parked();
        assert!(dialog_open(cx), "error box, not the prompt");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "log = maybe\n");
        cx.simulate_keystrokes("ctrl-d a");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
    }

    #[gpui_kit::test]
    fn ctrl_r_picks_up_a_hotlist_edited_on_disk(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_config(cfg.path(), "", cx);
        let b = tmp.path().join("b").display().to_string();
        std::fs::write(
            &file,
            format!("[[hotlist]]\nname = \"&Beta\"\npath = \"{b}\"\n"),
        )
        .unwrap();
        cx.simulate_keystrokes("ctrl-r ctrl-d b");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    fn dialog_entries(cx: &mut VisualTestContext) -> Vec<(String, String)> {
        file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist_dialog
                .as_ref()
                .unwrap()
                .read(cx)
                .entries()
                .iter()
                .map(|e| (e.name.clone(), e.path.clone()))
                .collect()
        })
    }

    fn dialog_cursor(cx: &mut VisualTestContext) -> usize {
        file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist_dialog
                .as_ref()
                .unwrap()
                .read(cx)
                .cursor()
                .expect("a row is picked")
        })
    }

    fn names(cx: &mut VisualTestContext) -> Vec<String> {
        dialog_entries(cx)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    /// Opens Configure from the popup (Up from the first row wraps to it).
    fn configure(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("ctrl-d up enter");
        cx.run_until_parked();
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn configure_opens_with_no_row_picked_and_the_fields_closed(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        assert_eq!(names(cx), ["&Alpha", "&Beta"]);
        assert!(bounds(cx, "hotlist-entry-1".into()).is_some());
        activate(cx);
        let picked = |cx: &mut VisualTestContext| {
            file_manager(cx).read_with(cx, |this, cx| {
                this.hotlist_dialog.as_ref().unwrap().read(cx).cursor()
            })
        };
        let path_text = |cx: &mut VisualTestContext| {
            file_manager(cx).read_with(cx, |this, cx| {
                this.hotlist_dialog
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .field_texts(cx)
                    .1
            })
        };
        assert_eq!(picked(cx), None);
        click(cx, "prompt-field", 1);
        cx.simulate_input("lost");
        assert_eq!(names(cx), ["&Alpha", "&Beta"]);
        assert_eq!(path_text(cx), "");
        click(cx, "hotlist-entry-1", 1);
        assert_eq!(picked(cx), Some(1));
        click(cx, "prompt-field", 1);
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input("~/b");
        assert_eq!(path_text(cx), "~/b");
    }

    #[gpui_kit::test]
    fn list_keys_move_reorder_and_remove(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let c = tmp.path().display().to_string();
        use_hotlist(&tmp, &cfg, &[("&Gamma", c.as_str())], cx);
        configure(cx);
        cx.simulate_keystrokes("down");
        assert_eq!(dialog_cursor(cx), 0, "Down picks the first row");
        cx.simulate_keystrokes("down");
        assert_eq!(dialog_cursor(cx), 1);
        cx.simulate_keystrokes("alt-up");
        assert_eq!(names(cx), ["&Beta", "&Alpha", "&Gamma"]);
        assert_eq!(dialog_cursor(cx), 0, "the cursor follows the entry");
        cx.simulate_keystrokes("alt-up"); // already first: nothing
        assert_eq!(names(cx), ["&Beta", "&Alpha", "&Gamma"]);
        cx.simulate_keystrokes("alt-down alt-down");
        assert_eq!(names(cx), ["&Alpha", "&Gamma", "&Beta"]);
        assert_eq!(dialog_cursor(cx), 2);
        cx.simulate_keystrokes("delete");
        assert_eq!(names(cx), ["&Alpha", "&Gamma"]);
        assert_eq!(dialog_cursor(cx), 1, "the cursor stays on the last row");
        click(cx, "hotlist-entry-0", 1);
        assert_eq!(dialog_cursor(cx), 0);
    }

    #[gpui_kit::test]
    fn ok_saves_and_cancel_does_not(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        let before = std::fs::read_to_string(&file).unwrap();
        configure(cx);
        cx.simulate_keystrokes("down delete escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            before,
            "Escape cancels"
        );
        configure(cx);
        cx.simulate_keystrokes("down delete enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        let saved: Vec<_> = saved_hotlist(&file).into_iter().map(|e| e.name).collect();
        assert_eq!(saved, ["&Beta"]);
        assert_eq!(config(cx).hotlist.len(), 1);
    }

    /// Another instance saves the hotlist `names` (paths under `tmp`).
    fn saved_elsewhere(file: &std::path::Path, tmp: &tempfile::TempDir, names: &[&str]) {
        let list: Vec<_> = names
            .iter()
            .map(|name| yagni_commander_core::config::HotlistEntry {
                name: (*name).into(),
                path: tmp.path().display().to_string(),
            })
            .collect();
        yagni_commander_core::config::save_hotlist(file, &list).unwrap();
    }

    #[gpui_kit::test]
    fn ok_asks_before_replacing_a_list_changed_elsewhere(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        cx.simulate_keystrokes("down delete");
        saved_elsewhere(&file, &tmp, &["&Alpha", "&Beta", "&Gamma"]);
        let theirs = std::fs::read_to_string(&file).unwrap();
        file_manager(cx).update(cx, |fm, cx| fm.config_changed(cx));
        assert_eq!(config(cx).hotlist.len(), 3, "applied at once");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(bounds(cx, "button-Replace".into()).is_some(), "asks");
        // Cancel, the default: back in the dialog, the edit kept, nothing saved.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(bounds(cx, "button-Replace".into()).is_none());
        assert!(dialog_open(cx));
        assert_eq!(names(cx), ["&Beta"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
        // OK again, then Replace.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        click(cx, "button-Replace", 1);
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        let saved: Vec<_> = saved_hotlist(&file).into_iter().map(|e| e.name).collect();
        assert_eq!(saved, ["&Beta"]);
        assert_eq!(config(cx).hotlist.len(), 1);
    }

    #[gpui_kit::test]
    fn ok_does_not_ask_when_only_other_settings_changed(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        cx.simulate_keystrokes("down delete");
        let icons_off = yagni_commander_core::config::Setting::Icons(false);
        yagni_commander_core::config::save_setting(&file, &icons_off).unwrap();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        let saved: Vec<_> = saved_hotlist(&file).into_iter().map(|e| e.name).collect();
        assert_eq!(saved, ["&Beta"]);
        assert!(!config(cx).icons, "the other change survives");
    }

    #[gpui_kit::test]
    fn typing_edits_the_entry_under_the_cursor(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        // List -> Name: select all, type.
        cx.simulate_keystrokes(&format!("down down tab {FIELD_ALL}"));
        cx.simulate_input("&Bin");
        assert_eq!(names(cx), ["&Alpha", "&Bin"], "the list follows the typing");
        // Name -> Path.
        cx.simulate_keystrokes(&format!("tab {FIELD_ALL}"));
        cx.simulate_input("~/bin");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let saved = saved_hotlist(&file);
        assert_eq!(saved[1].name, "&Bin");
        assert_eq!(saved[1].path, "~/bin");
    }

    #[gpui_kit::test]
    fn moving_the_cursor_shows_that_entry_in_the_fields(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        cx.simulate_keystrokes("down down");
        let fields = file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist_dialog
                .as_ref()
                .unwrap()
                .read(cx)
                .field_texts(cx)
        });
        assert_eq!(fields.0, "&Beta");
        assert_eq!(fields.1, tmp.path().join("b").display().to_string());
    }

    #[gpui_kit::test]
    fn a_bad_path_keeps_the_dialog_open_on_that_entry(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        let before = std::fs::read_to_string(&file).unwrap();
        configure(cx);
        cx.simulate_keystrokes(&format!("down down tab tab {FIELD_ALL}"));
        cx.simulate_input("relative/path");
        cx.simulate_keystrokes("up"); // in the field: no effect on the list
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        // The error box is on top of the still-open Configure dialog.
        assert!(file_manager(cx).read_with(cx, |this, _| this.hotlist_dialog.is_some()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        cx.simulate_keystrokes("enter"); // dismiss the error
        cx.run_until_parked();
        assert!(dialog_open(cx), "Configure stays");
        assert_eq!(dialog_cursor(cx), 1);
    }

    #[gpui_kit::test]
    fn the_buttons_add_remove_and_move(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        // Buttons: Add(0) Remove(1) Move up(2) Move down(3) Cancel(4) OK(5).
        // The row remembers the last button pressed, so go to the first
        // one, then right `ix` times. The row is reached with Shift-Tab
        // from the list (focus cycles backwards past the dialog's start).
        let button = |cx: &mut VisualTestContext, ix: usize| {
            cx.simulate_keystrokes("shift-tab");
            for _ in 0..5 {
                cx.simulate_keystrokes("left");
            }
            for _ in 0..ix {
                cx.simulate_keystrokes("right");
            }
            press(cx, "enter");
        };
        button(cx, 0); // Add current folder
        assert_eq!(names(cx).len(), 3);
        assert_eq!(dialog_cursor(cx), 2);
        let folder = tmp
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            dialog_entries(cx)[2],
            (folder.clone(), tmp.path().display().to_string())
        );
        // Add put focus in Name; a click on the list puts it back there.
        click(cx, "hotlist-entry-2", 1);
        button(cx, 2); // Move up: [Alpha, folder, Beta]
        assert_eq!(dialog_cursor(cx), 1);
        click(cx, "hotlist-entry-1", 1);
        button(cx, 3); // Move down: [Alpha, Beta, folder]
        assert_eq!(dialog_cursor(cx), 2);
        click(cx, "hotlist-entry-0", 1);
        button(cx, 1); // Remove Alpha
        assert_eq!(names(cx), ["&Beta".to_owned(), folder]);
        click(cx, "hotlist-entry-0", 1);
        button(cx, 5); // OK
        assert!(!dialog_open(cx));
        assert_eq!(saved_hotlist(&file).len(), 2);
    }

    #[gpui_kit::test]
    fn alt_letters_reach_the_fields_and_the_buttons(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        let fields = |cx: &mut VisualTestContext| {
            file_manager(cx).read_with(cx, |this, cx| {
                this.hotlist_dialog
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .field_texts(cx)
            })
        };
        // No row picked: the fields stay closed.
        cx.simulate_keystrokes("alt-n");
        cx.simulate_input("lost");
        assert_eq!(fields(cx).0, "");
        cx.simulate_keystrokes("alt-a"); // Add current folder: [Alpha, Beta, folder]
        assert_eq!(dialog_cursor(cx), 2);
        cx.simulate_keystrokes("alt-u"); // Move up
        assert_eq!(dialog_cursor(cx), 1);
        cx.simulate_keystrokes("alt-d"); // Move down
        assert_eq!(dialog_cursor(cx), 2);
        cx.simulate_keystrokes("alt-n");
        cx.simulate_input("Here");
        cx.simulate_keystrokes("alt-p");
        cx.simulate_input("/x");
        assert_eq!(fields(cx), ("Here".to_owned(), "/x".to_owned()));
        cx.simulate_keystrokes("alt-r"); // Remove it
        assert_eq!(names(cx), ["&Alpha", "&Beta"]);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(saved_hotlist(&file).len(), 2);
    }

    #[gpui_kit::test]
    fn an_empty_list_says_so_and_add_fills_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        cx.simulate_keystrokes("ctrl-d down enter"); // rows: Add, Configure
        cx.run_until_parked();
        assert!(bounds(cx, "hotlist-empty".into()).is_some());
        cx.simulate_keystrokes("delete alt-up"); // nothing to act on: no panic
        assert!(names(cx).is_empty());
    }

    #[gpui_kit::test]
    fn a_broken_config_refuses_configure(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "log = maybe\n", cx);
        cx.simulate_keystrokes("ctrl-d down enter"); // rows: Add, Configure
        cx.run_until_parked();
        assert!(dialog_open(cx), "error box");
        assert!(file_manager(cx).read_with(cx, |this, _| this.hotlist_dialog.is_none()));
    }

    #[gpui_kit::test]
    fn a_dialog_taking_focus_closes_the_popup_and_keeps_the_focus(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_hotlist(&tmp, &cfg, &[], cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-d");
        assert!(hotlist_open(cx));
        // E.g. a file operation's progress dialog opening on its own.
        cx.update(|window, cx| {
            super::commands::show_error("Some error", "details", None, window, cx)
        });
        cx.run_until_parked();
        assert!(!hotlist_open(cx));
        let view = file_manager(cx);
        let panels_focused = cx.update(|window, cx| view.read(cx).focus.is_focused(window));
        assert!(!panels_focused, "focus stays in the dialog");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx), "Enter reached the dialog's button");
    }

    #[gpui_kit::test]
    fn paths_are_trimmed_on_ok(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_hotlist(&tmp, &cfg, &[], cx);
        configure(cx);
        cx.simulate_keystrokes(&format!("down down tab tab {FIELD_ALL}"));
        cx.simulate_input(" ~/bin ");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx), "a padded path is accepted");
        assert_eq!(saved_hotlist(&file)[1].path, "~/bin");
    }
}

mod open_file {
    use super::*;

    /// A stand-in for xdg-open that writes its argument to `out`.
    pub(super) fn use_recording_opener(
        dir: &std::path::Path,
        cx: &mut VisualTestContext,
    ) -> std::path::PathBuf {
        let out = dir.join("opened");
        let opener = dir.join("opener");
        recording_script(&opener, &out);
        use_opener(opener.to_str().unwrap(), cx);
        out
    }

    fn use_opener(opener: &str, cx: &mut VisualTestContext) {
        file_manager(cx).update(cx, |this, _| this.opener = opener.into());
    }

    pub(super) fn opened(out: &std::path::Path, cx: &mut VisualTestContext) -> String {
        wait_until(cx, |_| {
            std::fs::read_to_string(out).is_ok_and(|s| s.ends_with('\n'))
        });
        std::fs::read_to_string(out).unwrap().trim_end().to_owned()
    }

    #[gpui_kit::test]
    fn enter_on_a_file_hands_it_to_the_opener(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let scratch = tempfile::tempdir().unwrap();
        let out = use_recording_opener(scratch.path(), cx);
        cx.simulate_keystrokes("end enter"); // on "f"
        assert_eq!(opened(&out, cx), tmp.path().join("f").display().to_string());
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn a_double_click_on_a_file_opens_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let scratch = tempfile::tempdir().unwrap();
        let out = use_recording_opener(scratch.path(), cx);
        click(cx, "row-left-3", 2);
        assert_eq!(opened(&out, cx), tmp.path().join("f").display().to_string());
    }

    #[gpui_kit::test]
    fn enter_on_a_folder_still_enters_it(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let scratch = tempfile::tempdir().unwrap();
        let out = use_recording_opener(scratch.path(), cx);
        cx.simulate_keystrokes("down enter");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
        cx.run_until_parked();
        assert!(!out.exists());
    }

    #[gpui_kit::test]
    fn an_opener_that_fails_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        use_opener("false", cx); // like xdg-open with no application for the type
        cx.simulate_keystrokes("end enter");
        wait_until(cx, dialog_open);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn a_missing_opener_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        use_opener("no-such-opener-xyz", cx);
        cx.simulate_keystrokes("end enter");
        wait_until(cx, dialog_open);
    }

    /// An executable file in the test folder, ready to exec, listed.
    fn executable(
        tmp: &tempfile::TempDir,
        name: &str,
        text: &str,
        cx: &mut VisualTestContext,
    ) -> std::path::PathBuf {
        let path = tmp.path().join(name);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        warm_up(&path, tmp.path());
        cx.simulate_keystrokes("ctrl-r");
        path
    }

    #[gpui_kit::test]
    fn enter_on_a_script_runs_it_in_the_panels_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let scratch = tempfile::tempdir().unwrap();
        let opened = use_recording_opener(scratch.path(), cx);
        executable(
            &tmp,
            "run.sh",
            "#!/bin/sh\n[ \"$1\" = warm-up ] || pwd > ran\n",
            cx,
        );
        cx.simulate_keystrokes("end enter"); // on run.sh
        let ran = tmp.path().join("ran");
        wait_until(cx, |_| {
            std::fs::read_to_string(&ran).is_ok_and(|s| s.ends_with('\n'))
        });
        let pwd = std::fs::read_to_string(&ran).unwrap();
        assert_eq!(
            std::path::Path::new(pwd.trim_end()).canonicalize().unwrap(),
            tmp.path().canonicalize().unwrap()
        );
        assert!(!opened.exists(), "not handed to the opener");
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn an_executable_document_goes_to_the_opener(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let scratch = tempfile::tempdir().unwrap();
        let out = use_recording_opener(scratch.path(), cx);
        // Like any file on an NTFS or SMB mount: executable, not a program.
        executable(&tmp, "report.pdf", "%PDF-1.7\n", cx);
        cx.simulate_keystrokes("end enter");
        assert_eq!(
            opened(&out, cx),
            tmp.path().join("report.pdf").display().to_string()
        );
    }

    #[gpui_kit::test]
    fn a_program_that_cannot_start_shows_an_error(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        executable(&tmp, "x-broken", "#!/no/such/interpreter\n", cx);
        cx.simulate_keystrokes("end enter");
        wait_until(cx, dialog_open);
    }

    #[gpui_kit::test]
    fn a_successful_open_shows_nothing_later(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        // window_on's opener is `true`.
        cx.simulate_keystrokes("end enter");
        for _ in 0..20 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(50));
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!dialog_open(cx));
    }
}

mod copy_message {
    use super::*;

    fn show(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            super::commands::show_error(
                "Cannot open file",
                "No application could open it.",
                None,
                window,
                cx,
            )
        });
        cx.run_until_parked();
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn ctrl_c_copies_an_error_box_and_leaves_it_open(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        show(cx);
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(
            clipboard_text(cx).as_deref(),
            Some("Cannot open file\nNo application could open it.")
        );
        assert!(dialog_open(cx), "copying doesn't close it");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn ctrl_ins_copies_it_too(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        show(cx);
        cx.simulate_keystrokes("ctrl-insert");
        assert_eq!(
            clipboard_text(cx).as_deref(),
            Some("Cannot open file\nNo application could open it.")
        );
        if cfg!(target_os = "macos") {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("x".into()));
            cx.simulate_keystrokes("cmd-c");
            assert_eq!(
                clipboard_text(cx).as_deref(),
                Some("Cannot open file\nNo application could open it.")
            );
        }
    }

    #[gpui_kit::test]
    fn a_real_error_box_copies_its_text(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        // Shift-F4 without an editor shows an error box.
        cx.simulate_keystrokes("shift-f4");
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(
            clipboard_text(cx).as_deref(),
            Some("Cannot open editor\nNo editor configured: set `editor` in config.toml.")
        );
    }

    #[gpui_kit::test]
    fn ctrl_c_in_a_confirm_dialog_copies_nothing(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        use_fake_trash(cx);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".into()));
        cx.simulate_keystrokes("down f8");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("before"));
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("escape");
    }
}

#[gpui_kit::test]
fn dialogs_take_the_dialog_background(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    cx.update(|_, cx| {
        let mut theme = Theme::get(cx).clone();
        theme.colors.dialog_bg = theme.colors.error; // distinct from panel_bg
        cx.set_global(theme);
        let mut dialog = commands::themed_dialog(gpui_kit::component::dialog::Dialog::new(cx), cx);
        let bg = gpui_kit::Styled::style(&mut dialog).background.clone();
        assert_eq!(
            bg,
            Some(gpui_kit::Fill::from(Theme::get(cx).colors.error)),
            "the dialog is not painted with dialog_bg"
        );
    });
}

/// gpui animations run on wall-clock time: a dialog sliding in moves
/// between frames, and under a loaded test run a click aimed at one frame's
/// position lands somewhere else. Tests use reduced motion (`setup`).
#[gpui_kit::test]
fn dialogs_appear_in_place_so_clicks_land(cx: &mut TestAppContext) {
    let (_tmp, _commander, cx) = open(cx);
    let cfg = tempfile::tempdir().unwrap();
    use_config(cfg.path(), "", cx);
    activate(cx);
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    let first = center(cx, "settings-sort");
    // Within the 250 ms an entrance would take.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(120));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(center(cx, "settings-sort"), first, "the dialog moved");
    click_at(cx, first, 1);
    assert!(config(cx).case_sensitive_sort);
}

mod archives {
    use super::*;

    fn zip_names(path: &std::path::Path) -> Vec<String> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut names: Vec<String> = (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().unwrap().into_owned())
            .collect();
        names.sort();
        names
    }

    fn is_link_entry(path: &std::path::Path, name: &str) -> bool {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        zip.by_name(name).unwrap().is_symlink()
    }

    fn link_prompt_open(cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        cx.debug_bounds("link-prompt").is_some()
    }

    #[gpui_kit::test]
    fn alt_f5_packs_the_entry_under_the_cursor_into_the_other_panel(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx); // left cursor on "f"
        cx.simulate_keystrokes("alt-f5");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx));
        assert_eq!(zip_names(&tmp.path().join("a/f.zip")), ["f"]);
    }

    #[gpui_kit::test]
    fn the_typed_name_gets_zip_added(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        cx.simulate_keystrokes("alt-f5");
        cx.run_until_parked();
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input("bundle");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(
            tmp.path().join("bundle.zip").is_file(),
            "relative to the active panel"
        );
    }

    #[gpui_kit::test]
    fn an_existing_zip_asks_before_overwriting(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        let zip = tmp.path().join("a/f.zip");
        std::fs::write(&zip, "old").unwrap();
        cx.simulate_keystrokes("alt-f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter"); // the prompt
        cx.run_until_parked();
        assert!(dialog_open(cx), "the confirm box");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(std::fs::read_to_string(&zip).unwrap(), "old");
        cx.simulate_keystrokes("alt-f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter"); // Overwrite (preselected)
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(zip_names(&zip), ["f"]);
    }

    /// `b` holds `link -> ../f`; packs `b` and waits for the link prompt.
    fn pack_b_with_a_link(tmp: &tempfile::TempDir, cx: &mut VisualTestContext) {
        let _ = std::fs::remove_file(tmp.path().join("a/b.zip"));
        let link = tmp.path().join("b/link");
        if link.symlink_metadata().is_err() {
            std::os::unix::fs::symlink("../f", &link).unwrap();
        }
        cx.simulate_keystrokes("home down down alt-f5"); // on "b"
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, link_prompt_open);
    }

    #[gpui_kit::test]
    fn the_link_prompt_buttons_follow_store_leave_out_and_cancel(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        let zip = tmp.path().join("a/b.zip");

        pack_b_with_a_link(&tmp, cx);
        cx.simulate_keystrokes("enter"); // Follow
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(zip_names(&zip), ["b/", "b/link"]);
        assert!(!is_link_entry(&zip, "b/link"), "followed: a file");

        pack_b_with_a_link(&tmp, cx);
        cx.simulate_keystrokes("right enter"); // Store as link
        wait_until(cx, |cx| !job_running(cx));
        assert!(is_link_entry(&zip, "b/link"));

        pack_b_with_a_link(&tmp, cx);
        cx.simulate_keystrokes("right right enter"); // Leave out
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(zip_names(&zip), ["b/"]);
        assert!(dialog_open(cx), "the left-out summary");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();

        pack_b_with_a_link(&tmp, cx);
        cx.simulate_keystrokes("escape"); // Cancel
        wait_until(cx, |cx| !job_running(cx));
        assert!(!zip.exists());
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn same_for_the_remaining_links_asks_once(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        std::os::unix::fs::symlink("../f", tmp.path().join("b/l1")).unwrap();
        std::os::unix::fs::symlink("../f", tmp.path().join("b/l2")).unwrap();
        cx.simulate_keystrokes("home down down alt-f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, link_prompt_open);
        click(cx, "link-all", 1);
        // Back to the buttons (Follow is still highlighted), then press it.
        cx.simulate_keystrokes("tab");
        press(cx, "enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!link_prompt_open(cx), "asked once");
        assert_eq!(
            zip_names(&tmp.path().join("a/b.zip")),
            ["b/", "b/l1", "b/l2"]
        );
    }

    #[gpui_kit::test]
    fn alt_r_ticks_the_box_and_alt_s_stores_every_link(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        std::os::unix::fs::symlink("../f", tmp.path().join("b/l1")).unwrap();
        std::os::unix::fs::symlink("../f", tmp.path().join("b/l2")).unwrap();
        cx.simulate_keystrokes("home down down alt-f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, link_prompt_open);
        cx.simulate_keystrokes("alt-r alt-s");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!link_prompt_open(cx), "asked once");
        let zip = tmp.path().join("a/b.zip");
        assert!(is_link_entry(&zip, "b/l1") && is_link_entry(&zip, "b/l2"));
    }

    #[gpui_kit::test]
    fn alt_f5_ends_the_quick_search_and_waits_for_a_loading_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("f alt-f5");
        cx.run_until_parked();
        assert_eq!(search(&commander, cx), None);
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("escape home");
        cx.run_until_parked();
        enter_held_a(&tmp, cx);
        assert!(loading(&commander, cx));
        cx.simulate_keystrokes("alt-f5");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        release(&tmp);
    }

    /// Extracts the left panel's last entry (`pkg.zip`) with `key`.
    fn extract_last_with(key: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("ctrl-r end");
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert!(dialog_open(cx), "the folder prompt");
    }

    #[gpui_kit::test]
    fn alt_f6_extracts_into_the_other_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open_with_target(cx);
        make_zip(
            &tmp.path().join("pkg.zip"),
            &[("pkg/", ""), ("pkg/x.txt", "x")],
        );
        extract_last_with("alt-f6", cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("a/pkg/x.txt")).unwrap(),
            "x"
        );
        assert!(
            labels(&commander, Side::Right, cx).contains(&"pkg".to_owned()),
            "reloaded"
        );
    }

    #[gpui_kit::test]
    fn alt_f9_extracts_too(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        make_zip(&tmp.path().join("pkg.zip"), &[("x.txt", "x")]);
        extract_last_with("alt-f9", cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("a/pkg/x.txt")).unwrap(),
            "x"
        );
    }

    #[gpui_kit::test]
    fn a_typed_relative_folder_is_used_and_created(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        make_zip(&tmp.path().join("pkg.zip"), &[("pkg/x.txt", "x")]);
        extract_last_with("alt-f6", cx);
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input("out/here");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("out/here/pkg/x.txt")).unwrap(),
            "x"
        );
    }

    #[gpui_kit::test]
    fn no_archive_under_the_cursor_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open_with_target(cx); // on "f"
        cx.simulate_keystrokes("alt-f6");
        cx.run_until_parked();
        assert!(dialog_open(cx), "the error box");
        assert!(!job_running(cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn an_existing_file_asks_and_enter_overwrites(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        make_zip(&tmp.path().join("pkg.zip"), &[("pkg/x.txt", "new")]);
        std::fs::create_dir_all(tmp.path().join("a/pkg")).unwrap();
        std::fs::write(tmp.path().join("a/pkg/x.txt"), "old").unwrap();
        extract_last_with("alt-f6", cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| cx.debug_bounds("conflict-new").is_some());
        cx.simulate_keystrokes("enter"); // Overwrite
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("a/pkg/x.txt")).unwrap(),
            "new"
        );
    }

    #[gpui_kit::test]
    fn several_selected_archives_extract_each(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        make_zip(&tmp.path().join("one.zip"), &[("1.txt", "1")]);
        make_zip(&tmp.path().join("two.zip"), &[("2.txt", "2")]);
        // Rows: .., a, b, f, one.zip, two.zip
        cx.simulate_keystrokes("ctrl-r end space up space alt-f6");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("a/one/1.txt").is_file());
        assert!(tmp.path().join("a/two/2.txt").is_file());
    }

    #[gpui_kit::test]
    fn alt_f6_waits_for_a_loading_panel(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        enter_held_a(&tmp, cx);
        cx.simulate_keystrokes("alt-f6");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        release(&tmp);
    }

    /// A zip with `pkg/x.txt` ("x") under the AES password "pw", rewritten
    /// until the wrong password "nope" fails the quick check (AES lets a
    /// wrong password through 1 time in 65536).
    fn make_locked_zip(path: &std::path::Path) {
        use std::io::Write;
        for _ in 0..1000 {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
            let options = zip::write::SimpleFileOptions::default()
                .with_aes_encryption(zip::AesMode::Aes256, "pw");
            zip.start_file("pkg/x.txt", options).unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
            let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
            if archive.by_index_decrypt(0, b"nope").is_err() {
                return;
            }
        }
        panic!("no zip rejecting \"nope\"");
    }

    fn password_prompt_open(cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        cx.debug_bounds("password-prompt").is_some()
    }

    fn wrong_shown(cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds("password-wrong").is_some()
    }

    /// Alt-F6 on `pkg.zip`, OK on the folder prompt, then waits for the
    /// password prompt.
    fn extract_locked(tmp: &tempfile::TempDir, cx: &mut VisualTestContext) {
        make_locked_zip(&tmp.path().join("pkg.zip"));
        extract_last_with("alt-f6", cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, password_prompt_open);
    }

    fn extracted(tmp: &tempfile::TempDir) -> Option<String> {
        std::fs::read_to_string(tmp.path().join("a/pkg/x.txt")).ok()
    }

    #[gpui_kit::test]
    fn a_password_zip_asks_and_enter_extracts(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        extract_locked(&tmp, cx);
        assert!(!wrong_shown(cx));
        let masked = cx.update(|window, cx| {
            use gpui_kit::component::WindowExt;
            use gpui_kit::component::input::AnyInputState;
            match window.focused_input(cx) {
                Some(AnyInputState::Input(state)) => state.read(cx).presentation().is_masked(),
                _ => false,
            }
        });
        assert!(masked, "the focused field is masked");
        cx.simulate_input("pw");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(extracted(&tmp).as_deref(), Some("x"));
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn alt_s_in_the_password_field_skips_the_archive(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        extract_locked(&tmp, cx);
        cx.simulate_input("pw");
        cx.simulate_keystrokes("alt-s");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!password_prompt_open(cx));
        assert_eq!(extracted(&tmp), None);
    }

    #[gpui_kit::test]
    fn a_wrong_password_asks_again_and_the_ok_button_answers_once(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        extract_locked(&tmp, cx);
        cx.simulate_input("nope");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| password_prompt_open(cx) && wrong_shown(cx));
        cx.simulate_input("pw");
        // The button row: OK is highlighted.
        cx.simulate_keystrokes("tab");
        press(cx, "enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(extracted(&tmp).as_deref(), Some("x"));
        assert!(!dialog_open(cx), "no stale answer, no error box");
    }

    /// `pkg.zip` with `pkg/x.txt` under AES "pw" and `pkg/y.txt` under
    /// AES "other", each rewritten until "pw" fails `y`'s quick check.
    fn make_two_password_zip(path: &std::path::Path) {
        use std::io::Write;
        for _ in 0..1000 {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
            for (name, password) in [("pkg/x.txt", "pw"), ("pkg/y.txt", "other")] {
                let options = zip::write::SimpleFileOptions::default()
                    .with_aes_encryption(zip::AesMode::Aes256, password);
                zip.start_file(name, options).unwrap();
                zip.write_all(b"x").unwrap();
            }
            zip.finish().unwrap();
            let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
            if archive.by_index_decrypt(1, b"pw").is_err() {
                return;
            }
        }
        panic!("no zip rejecting \"pw\" for y");
    }

    #[gpui_kit::test]
    fn the_ok_button_answers_exactly_once(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        make_two_password_zip(&tmp.path().join("pkg.zip"));
        extract_last_with("alt-f6", cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, password_prompt_open);
        cx.simulate_input("pw");
        cx.simulate_keystrokes("tab");
        press(cx, "enter"); // OK: x.txt extracts, y.txt asks
        wait_until(cx, password_prompt_open);
        // A second "pw" left in the channel would have answered this
        // question at once and brought up "Wrong password.".
        assert!(!wrong_shown(cx), "asked fresh, not answered by a stale OK");
        cx.simulate_input("other");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("a/pkg/y.txt").is_file());
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn skip_archive_extracts_nothing_and_shows_no_error(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        extract_locked(&tmp, cx);
        cx.simulate_keystrokes("tab right");
        press(cx, "enter"); // Skip archive
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(extracted(&tmp), None);
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn escape_cancels_the_job(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        extract_locked(&tmp, cx);
        cx.simulate_keystrokes("escape");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(extracted(&tmp), None);
        assert!(
            !dialog_open(cx),
            "both the prompt and the progress dialog closed"
        );
    }
}

mod compare {
    use super::*;

    /// Runs Compare by content and returns the box's text (copied with
    /// Ctrl-C), then closes the box.
    fn compare(cx: &mut VisualTestContext) -> String {
        cx.dispatch_action(crate::actions::CompareContents);
        wait_until(cx, |cx| !job_running(cx));
        assert!(dialog_open(cx), "a result or error box");
        cx.simulate_keystrokes("ctrl-c");
        let text = clipboard_text(cx).unwrap();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        text
    }

    /// Adds files `g` and `h` next to `f` (listing: .., a, b, f, g, h).
    fn with_files(tmp: &tempfile::TempDir, f: &str, g: &str, cx: &mut VisualTestContext) {
        std::fs::write(tmp.path().join("f"), f).unwrap();
        std::fs::write(tmp.path().join("g"), g).unwrap();
        std::fs::write(tmp.path().join("h"), "").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn two_selected_files_in_one_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        with_files(&tmp, "same", "same", cx);
        cx.simulate_keystrokes("end up up insert insert");
        assert_eq!(compare(cx), "Compare\nThe files are identical.");
        assert_eq!(selected(&commander, Side::Left, cx), ["f", "g"], "kept");
        std::fs::write(tmp.path().join("g"), "diff").unwrap();
        assert_eq!(compare(cx), "Compare\nThe files differ.");
    }

    #[gpui_kit::test]
    fn the_cursor_entries_of_both_panels(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        std::fs::write(tmp.path().join("a/x.txt"), "1").unwrap();
        std::fs::write(tmp.path().join("a/only.txt"), "").unwrap();
        std::fs::write(tmp.path().join("b/x.txt"), "2").unwrap();
        std::fs::create_dir(tmp.path().join("b/sub")).unwrap();
        // Left on a, right (active) on b.
        cx.simulate_keystrokes("down tab down down");
        assert_eq!(
            compare(cx),
            "Compare\nThe folders differ:\nonly in left: only.txt\nonly in right: sub/\ndifferent: x.txt"
        );
        std::fs::write(tmp.path().join("b/x.txt"), "1").unwrap();
        std::fs::write(tmp.path().join("b/only.txt"), "").unwrap();
        std::fs::remove_dir(tmp.path().join("b/sub")).unwrap();
        assert_eq!(compare(cx), "Compare\nThe folders are identical (2 files).");
    }

    #[gpui_kit::test]
    fn one_selected_entry_per_panel_beats_the_cursor(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        with_files(&tmp, "1", "1", cx);
        // Left: f selected, the cursor stays on it. Right: cursor on h.
        cx.simulate_keystrokes("end up up space tab end");
        assert_eq!(compare(cx), "Compare\nThe files differ.", "f vs h");
        cx.simulate_keystrokes("up space");
        assert_eq!(compare(cx), "Compare\nThe files are identical.", "f vs g");
    }

    #[gpui_kit::test]
    fn the_names_label_a_pair_from_one_panel(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        std::fs::write(tmp.path().join("b/new"), "").unwrap();
        cx.simulate_keystrokes("down insert insert");
        assert_eq!(compare(cx), "Compare\nThe folders differ:\nonly in b: new");
    }

    #[gpui_kit::test]
    fn wrong_picks_are_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        with_files(&tmp, "", "", cx);
        let select = "Cannot compare\nSelect two files or two folders to compare.";
        // Both cursors on "..".
        assert_eq!(compare(cx), select);
        // A file and a folder.
        cx.simulate_keystrokes("down tab end");
        assert_eq!(
            compare(cx),
            "Cannot compare\nCannot compare a file with a folder."
        );
        // Three selected in the active panel.
        cx.simulate_keystrokes("end up up insert insert insert");
        assert_eq!(compare(cx), select);
    }

    #[gpui_kit::test]
    fn compare_waits_while_a_panel_loads(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        enter_held_a(&tmp, cx);
        cx.dispatch_action(crate::actions::CompareContents);
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(!job_running(cx));
        release(&tmp);
    }

    #[gpui_kit::test]
    fn the_files_menu_offers_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let labels = cx.update(|_, cx| {
            let state = crate::menus::MenuState::of(_commander.read(cx));
            crate::menus::menus(state, false)
                .remove(0)
                .entries
                .into_iter()
                .filter_map(|entry| match entry {
                    crate::menus::MenuEntry::Item { label, action, .. } => {
                        Some((label, action.name()))
                    }
                    crate::menus::MenuEntry::Separator => None,
                })
                .collect::<Vec<_>>()
        });
        assert!(labels.contains(&("Compare by content", "yagni_commander::CompareContents")));
    }
}

mod archive_browsing {
    use super::*;
    use yagni_commander_core::archive::IN_ARCHIVE;

    /// The left panel inside `pkg.zip` (src/lib/a.rs, src/main.rs,
    /// README), the right panel on `a`.
    pub(super) fn inside_zip(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
        let (tmp, commander, cx) = open_with_target(cx);
        make_zip(
            &tmp.path().join("pkg.zip"),
            &[("src/lib/a.rs", "a"), ("src/main.rs", "m"), ("README", "r")],
        );
        cx.simulate_keystrokes("ctrl-r end enter");
        cx.run_until_parked();
        assert!(commander.read_with(cx, |c, _| c.panel(Side::Left).in_archive()));
        (tmp, commander, cx)
    }

    /// The error box's text, then closes it.
    fn refusal(cx: &mut VisualTestContext) -> String {
        assert!(dialog_open(cx), "an error box");
        let text = box_text(cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        text
    }

    #[gpui_kit::test]
    fn enter_opens_a_zip_and_backspace_leaves_it(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = inside_zip(cx);
        assert_eq!(labels(&commander, Side::Left, cx), ["..", "src", "README"]);
        cx.simulate_keystrokes("down enter");
        assert_eq!(
            path(&commander, Side::Left, cx),
            tmp.path().join("pkg.zip/src")
        );
        cx.simulate_keystrokes("backspace backspace");
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        assert!(!commander.read_with(cx, |c, _| c.panel(Side::Left).in_archive()));
    }

    #[gpui_kit::test]
    fn writing_keys_are_refused_inside(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = inside_zip(cx);
        for key in [
            "f2",
            "f4",
            "f6",
            "f7",
            "f8",
            "delete",
            "shift-f8",
            "shift-delete",
            "shift-f4",
            "ctrl-x",
            "alt-f5",
            "alt-f6",
            "alt-f9",
        ] {
            cx.simulate_keystrokes("end");
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            assert_eq!(
                refusal(cx),
                format!("Inside an archive\n{IN_ARCHIVE}"),
                "{key}"
            );
        }
        assert!(!job_running(cx));
        assert!(tmp.path().join("f").exists());
        assert!(tmp.path().join("pkg.zip").is_file());
    }

    #[gpui_kit::test]
    fn compare_is_refused_when_an_entry_is_inside(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = inside_zip(cx);
        // The right panel's cursor on a real file, the left on README.
        std::fs::write(tmp.path().join("a/x"), "r").unwrap();
        cx.simulate_keystrokes("tab ctrl-r end tab end");
        cx.run_until_parked();
        cx.dispatch_action(crate::actions::CompareContents);
        cx.run_until_parked();
        assert_eq!(refusal(cx), format!("Inside an archive\n{IN_ARCHIVE}"));
        assert!(!job_running(cx));
    }

    #[gpui_kit::test]
    fn f5_copies_selected_entries_out(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = inside_zip(cx);
        cx.simulate_keystrokes("home down enter"); // into src
        cx.simulate_keystrokes("ctrl-a f5");
        cx.run_until_parked();
        assert!(dialog_open(cx), "destination prompt");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error");
        let read = |p: &str| std::fs::read_to_string(tmp.path().join(p)).unwrap();
        assert_eq!(read("a/lib/a.rs"), "a");
        assert_eq!(read("a/main.rs"), "m");
        assert!(selected(&commander, Side::Left, cx).is_empty(), "copied");
        assert!(commander.read_with(cx, |c, _| c.panel(Side::Left).in_archive()));
        assert!(
            labels(&commander, Side::Right, cx).contains(&"lib".to_owned()),
            "reloaded"
        );
    }

    #[gpui_kit::test]
    fn f5_extracts_several_entries_into_the_archives_own_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = inside_zip(cx);
        cx.simulate_keystrokes("tab backspace tab"); // right panel on the zip's folder
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-a f5 enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error box");
        let readme = std::fs::read_to_string(tmp.path().join("README")).unwrap();
        assert_eq!(readme, "r");
        assert!(tmp.path().join("src/main.rs").exists());
    }

    #[gpui_kit::test]
    fn f5_on_one_entry_can_rename_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = inside_zip(cx);
        cx.simulate_keystrokes("end f5"); // README
        cx.run_until_parked();
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input(&tmp.path().join("a/read.txt").display().to_string());
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        let copy = std::fs::read_to_string(tmp.path().join("a/read.txt")).unwrap();
        assert_eq!(copy, "r");
    }

    #[gpui_kit::test]
    fn f5_on_one_folder_preselects_its_whole_name(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = inside_zip(cx);
        cx.simulate_keystrokes("home down f5"); // src
        cx.run_until_parked();
        cx.simulate_input("v1.0");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("a/v1.0/lib/a.rs").exists());
    }

    #[gpui_kit::test]
    fn copies_into_an_archive_are_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = inside_zip(cx);
        // The right panel into the zip too, the left back to the folder.
        cx.simulate_keystrokes("alt-z backspace");
        cx.run_until_parked();
        cx.simulate_keystrokes("end f5"); // `pkg.zip` itself as the source
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(box_text(cx), "Cannot copy\nCan't copy into an archive");
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        assert!(!job_running(cx));
        assert!(!dialog_open(cx));
        assert!(tmp.path().join("pkg.zip").is_file());
    }

    /// Points the F3 temp folder at a fresh folder.
    fn use_temp_dir(cx: &mut VisualTestContext) -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("viewer-tmp");
        file_manager(cx).update(cx, |this, _| this.temp_dir = Some(dir));
        temp
    }

    fn copies(temp: &tempfile::TempDir) -> usize {
        std::fs::read_dir(temp.path().join("viewer-tmp"))
            .map(|d| d.count())
            .unwrap_or(0)
    }

    #[gpui_kit::test]
    fn f3_views_an_entry_and_closing_deletes_its_copy(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = inside_zip(cx);
        let temp = use_temp_dir(cx);
        cx.simulate_keystrokes("end f3"); // README
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error");
        assert_eq!(viewers(cx), 1);
        assert_eq!(copies(&temp), 1, "one private copy");
        let window = cx
            .windows()
            .into_iter()
            .find(|w| crate::viewer_view::tests::viewer_in(*w, cx).is_some())
            .unwrap();
        let mut viewer_cx = VisualTestContext::from_window(window, cx);
        viewer_cx.simulate_keystrokes("escape");
        viewer_cx.run_until_parked();
        cx.run_until_parked();
        assert_eq!(viewers(cx), 0);
        assert_eq!(copies(&temp), 0, "deleted with the window");
    }

    #[gpui_kit::test]
    fn f3_on_a_folder_does_nothing_and_on_a_link_explains(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open_with_target(cx);
        let temp = use_temp_dir(cx);
        let file = std::fs::File::create(tmp.path().join("links.tar")).unwrap();
        let mut builder = tar::Builder::new(file);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        builder.append_link(&mut header, "zlink", "target").unwrap();
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Directory);
        header.set_size(0);
        header.set_mode(0o755);
        builder
            .append_data(&mut header, "dir/", std::io::empty())
            .unwrap();
        builder.finish().unwrap();
        drop(builder);
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        let ix = labels(&commander, Side::Left, cx)
            .iter()
            .position(|l| l == "links.tar")
            .unwrap();
        commander.update(cx, |c, _| {
            c.execute(Command::CursorTo(Side::Left, ix));
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(commander.read_with(cx, |c, _| c.panel(Side::Left).in_archive()));

        cx.simulate_keystrokes("home down f3"); // "dir" (folders first)
        cx.run_until_parked();
        assert!(!dialog_open(cx) && !job_running(cx), "a folder: nothing");
        cx.simulate_keystrokes("end f3"); // "zlink"
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot view file\nOnly files can be viewed inside an archive."
        );
        assert_eq!(viewers(cx), 0);
        assert_eq!(copies(&temp), 0);
    }

    #[gpui_kit::test]
    fn enter_on_a_file_inside_opens_a_read_only_copy(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, _commander, cx) = inside_zip(cx);
        let temp = use_temp_dir(cx);
        let scratch = tempfile::tempdir().unwrap();
        let out = super::open_file::use_recording_opener(scratch.path(), cx);
        cx.simulate_keystrokes("end enter"); // README
        let opened = std::path::PathBuf::from(super::open_file::opened(&out, cx));
        assert!(
            opened.starts_with(temp.path().join("viewer-tmp")),
            "{opened:?}"
        );
        assert_eq!(opened.file_name().unwrap(), "README");
        assert_eq!(std::fs::read_to_string(&opened).unwrap(), "r");
        let mode = std::fs::metadata(&opened).unwrap().permissions().mode();
        assert_eq!(mode & 0o222, 0, "read-only: {mode:o}");
        assert!(!dialog_open(cx));
        assert_eq!(viewers(cx), 0, "the opener, not the viewer");
        assert_eq!(copies(&temp), 1, "kept for the application");
    }

    #[gpui_kit::test]
    fn enter_on_a_link_inside_explains(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open_with_target(cx);
        let temp = use_temp_dir(cx);
        let file = std::fs::File::create(tmp.path().join("links.tar")).unwrap();
        let mut builder = tar::Builder::new(file);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        builder.append_link(&mut header, "zlink", "target").unwrap();
        builder.finish().unwrap();
        drop(builder);
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        let ix = labels(&commander, Side::Left, cx)
            .iter()
            .position(|l| l == "links.tar")
            .unwrap();
        commander.update(cx, |c, _| {
            c.execute(Command::CursorTo(Side::Left, ix));
        });
        cx.simulate_keystrokes("enter end enter");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot open file\nOnly files can be opened inside an archive."
        );
        assert_eq!(copies(&temp), 0);
    }

    #[gpui_kit::test]
    fn the_tab_says_which_archive_format(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = inside_zip(cx);
        let label = |cx: &mut VisualTestContext| {
            commander.read_with(cx, |c, _| crate::panel_view::tab_label(c.panel(Side::Left)))
        };
        assert_eq!(label(cx), "zip:pkg", "the root: the archive's name");
        cx.simulate_keystrokes("down enter"); // src
        cx.run_until_parked();
        assert_eq!(label(cx), "zip:src");
        cx.simulate_keystrokes("backspace backspace");
        cx.run_until_parked();
        assert!(
            !label(cx).contains(':'),
            "out of the archive: {}",
            label(cx)
        );
    }

    #[gpui_kit::test]
    fn f3_inside_an_archive_writes_nothing_to_the_operation_log(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = inside_zip(cx);
        let _temp = use_temp_dir(cx);
        let logs = tempfile::tempdir().unwrap();
        let log = yagni_commander_core::oplog::OperationLog::open(logs.path()).unwrap();
        commander.update(cx, |c, _| c.set_log(Some(std::sync::Arc::new(log))));
        cx.simulate_keystrokes("end f3");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(viewers(cx), 1);
        let text: String = std::fs::read_dir(logs.path())
            .unwrap()
            .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
            .collect();
        assert!(!text.contains("viewer-tmp"), "{text}");
    }

    #[gpui_kit::test]
    fn f3_without_a_temp_folder_says_so(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = inside_zip(cx);
        file_manager(cx).update(cx, |this, _| this.temp_dir = None);
        cx.simulate_keystrokes("end f3");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot view file\nno folder for temporary files"
        );
    }

    #[gpui_kit::test]
    fn the_watcher_and_state_use_the_archives_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = inside_zip(cx);
        let watched = file_manager(cx).read_with(cx, |this, _| this.watched[0].clone());
        assert_eq!(watched.as_deref(), Some(tmp.path()));
        let saved = cx.update(|_, cx| cx.global::<AppState>().state.left_tabs.clone());
        assert_eq!(saved, [tmp.path().to_path_buf()]);
    }

    #[gpui_kit::test]
    fn the_window_title_shows_the_path_inside(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = inside_zip(cx);
        let title = commander.read_with(cx, |c, _| super::super::window_title(c));
        assert_eq!(
            title,
            format!("{} - yagni-commander", tmp.path().join("pkg.zip").display())
        );
    }
}

mod properties {
    use super::*;

    fn done(cx: &mut VisualTestContext) -> bool {
        dialog_open(cx)
            && file_manager(cx).read_with(cx, |this, _| this.info.as_ref().is_none_or(|i| i.done()))
    }

    /// Opens Properties, waits for its details and count, returns its text.
    fn properties(cx: &mut VisualTestContext) -> String {
        cx.simulate_keystrokes("alt-enter");
        wait_until(cx, done);
        box_text(cx)
    }

    fn value<'a>(text: &'a str, label: &str) -> Option<&'a str> {
        text.lines()
            .find_map(|l| l.strip_prefix(label)?.strip_prefix(": "))
    }

    #[gpui_kit::test]
    fn alt_enter_on_a_file(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        std::fs::write(tmp.path().join("f"), b"12345").unwrap();
        cx.simulate_keystrokes("end");
        let text = properties(cx);
        assert!(text.starts_with("Properties\n"), "{text}");
        assert_eq!(value(&text, "Name"), Some("f"));
        assert_eq!(
            value(&text, "Folder"),
            Some(tmp.path().display().to_string().as_str())
        );
        assert_eq!(value(&text, "Type"), Some("File"));
        assert_eq!(value(&text, "Size"), Some("5 bytes (5 B)"));
        assert!(value(&text, "Contains").is_none());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(file_manager(cx).read_with(cx, |this, _| this.info.is_none()));
    }

    #[gpui_kit::test]
    fn alt_enter_on_a_folder_counts_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        std::fs::write(tmp.path().join("a/x"), b"123").unwrap();
        std::fs::create_dir(tmp.path().join("a/sub")).unwrap();
        cx.simulate_keystrokes("home down"); // a
        let text = properties(cx);
        assert_eq!(value(&text, "Type"), Some("Folder"));
        assert_eq!(value(&text, "Contains"), Some("1 file, 1 folder"));
        assert_eq!(value(&text, "Size"), Some("3 bytes (3 B)"));
        cx.simulate_keystrokes("enter"); // OK
        cx.run_until_parked();
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn a_symlink_to_a_folder_counts_its_target(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        std::fs::write(tmp.path().join("a/x"), b"123").unwrap();
        std::os::unix::fs::symlink(tmp.path().join("a"), tmp.path().join("link")).unwrap();
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        cx.simulate_keystrokes("l");
        cx.simulate_keystrokes("escape");
        let text = properties(cx);
        assert_eq!(value(&text, "Name"), Some("link"));
        assert!(value(&text, "Type").is_some_and(|t| t.starts_with("Symbolic link to ")));
        assert_eq!(value(&text, "Contains"), Some("1 file, 0 folders"));
        assert_eq!(value(&text, "Size"), Some("3 bytes (3 B)"));
    }

    #[gpui_kit::test]
    fn on_dot_dot_it_shows_the_current_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("home");
        let text = properties(cx);
        let name = tmp
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(value(&text, "Name"), Some(name.as_str()));
        let parent = tmp.path().parent().unwrap().display().to_string();
        assert_eq!(value(&text, "Folder"), Some(parent.as_str()));
        assert_eq!(
            value(&text, "Contains"),
            Some("2 files, 2 folders"),
            "f, .dot, a, b"
        );
    }

    #[gpui_kit::test]
    fn inside_an_archive_from_the_index(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = super::archive_browsing::inside_zip(cx);
        cx.simulate_keystrokes("home down"); // src
        let text = properties(cx);
        assert_eq!(value(&text, "Contains"), Some("2 files, 1 folder"));
        assert!(value(&text, "Accessed").is_none());
        let zip = tmp.path().join("pkg.zip").display().to_string();
        assert_eq!(value(&text, "Folder"), Some(zip.as_str()));
        cx.simulate_keystrokes("escape home");
        cx.run_until_parked();
        let root = properties(cx); // ".." at the archive's root
        assert_eq!(value(&root, "Name"), Some("pkg.zip"));
        assert_eq!(value(&root, "Type"), Some("Folder"));
        assert_eq!(value(&root, "Contains"), Some("3 files, 2 folders"));
    }

    #[gpui_kit::test]
    fn the_menu_item_opens_it_too(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("end");
        cx.dispatch_action(crate::actions::ShowProperties);
        wait_until(cx, done);
        assert!(box_text(cx).contains("Name: f"));
    }

    #[gpui_kit::test]
    fn a_closed_box_stops_its_count_and_ignores_its_old_results(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("home down alt-enter");
        let cancel = file_manager(cx).read_with(cx, |this, _| this.info.as_ref().unwrap().cancel());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cancel.load(std::sync::atomic::Ordering::Relaxed), "stopped");
        assert!(file_manager(cx).read_with(cx, |this, _| this.info.is_none()));
        std::fs::write(tmp.path().join("f"), b"1").unwrap();
        cx.simulate_keystrokes("end");
        let text = properties(cx);
        assert_eq!(value(&text, "Name"), Some("f"), "the new box's own lines");
        assert_eq!(value(&text, "Size"), Some("1 byte (1 B)"));
    }

    #[gpui_kit::test]
    fn ignored_while_loading(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        enter_held_a(&tmp, cx);
        assert!(loading(&commander, cx));
        cx.simulate_keystrokes("alt-enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        release(&tmp);
    }
}

mod results_panel {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use yagni_commander_core::find::{self, Query, masks::Masks};

    /// `open`'s folder with `src/main.rs` and `src/sub/lib.rs`, the left
    /// panel showing the `*.rs` results.
    fn fed(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
        let (tmp, commander, cx) = open(cx);
        std::fs::create_dir_all(tmp.path().join("src/sub")).unwrap();
        std::fs::write(tmp.path().join("src/main.rs"), b"x").unwrap();
        std::fs::write(tmp.path().join("src/sub/lib.rs"), b"y").unwrap();
        let query = Query {
            root: tmp.path().into(),
            masks: Masks::parse("*.rs"),
            skip: Vec::new(),
            hidden: true,
            text: None,
        };
        let mut found = Vec::new();
        find::search(
            &query,
            &AtomicBool::new(false),
            &find::Progress::default(),
            &mut |f| found.push(f),
        );
        let results =
            find::Results::new(tmp.path().into(), "*.rs".into(), std::sync::Arc::new(found));
        commander.update(cx, |c, cx| {
            // Fed on the left: a new tab there shows them.
            c.feed(results);
            cx.notify();
        });
        cx.run_until_parked();
        (tmp, commander, cx)
    }

    fn labels(commander: &Entity<Commander>, side: Side, cx: &VisualTestContext) -> Vec<String> {
        commander.read_with(cx, |c, _| {
            c.panel(side)
                .entries()
                .iter()
                .map(|e| e.label.clone())
                .collect()
        })
    }

    #[gpui_kit::test]
    fn f2_f7_and_shift_f4_are_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = fed(cx);
        for key in ["down f2", "f7", "shift-f4"] {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            assert!(dialog_open(cx), "{key}");
            let text = box_text(cx);
            assert!(text.contains(find::IN_RESULTS), "{key}: {text}");
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            assert!(!dialog_open(cx), "{key}");
        }
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 5);
    }

    #[gpui_kit::test]
    fn f5_on_one_result_targets_its_file_name(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = fed(cx);
        // The right panel into `a`; the left cursor on src/main.rs.
        cx.simulate_keystrokes("tab down enter tab down");
        cx.simulate_keystrokes("f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("a/main.rs").is_file());
        assert_eq!(
            labels(&commander, Side::Left, cx),
            ["..", "src/main.rs", "src/sub/lib.rs"],
            "still the results after the reload"
        );
    }

    #[gpui_kit::test]
    fn f8_drops_the_trashed_result(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = fed(cx);
        use_fake_trash(cx);
        cx.simulate_keystrokes("down f8");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!tmp.path().join("src/main.rs").exists());
        assert_eq!(labels(&commander, Side::Left, cx), ["..", "src/sub/lib.rs"]);
    }

    #[gpui_kit::test]
    fn the_header_and_tab_say_results(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = fed(cx);
        commander.read_with(cx, |c, _| {
            let panel = c.panel(Side::Left);
            assert_eq!(
                crate::panel_view::header_parts(panel),
                (
                    Some("Results: *.rs in ".to_owned()),
                    tmp.path().display().to_string()
                )
            );
            assert_eq!(crate::panel_view::tab_label(panel), "Results");
            assert_eq!(
                crate::panel_view::header_parts(c.panel(Side::Right)),
                (None, tmp.path().display().to_string())
            );
        });
    }

    #[gpui_kit::test]
    fn a_narrow_header_shortens_the_path_not_the_results_prefix(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = fed(cx);
        let prefix = bounds(cx, "results-prefix-left".into()).unwrap().size.width;
        // The divider far left: the left header gets very narrow.
        let start = center(cx, "divider");
        let target = gpui_kit::point(gpui_kit::px(40.0), start.y);
        let left = gpui_kit::MouseButton::Left;
        let modifiers = gpui_kit::Modifiers::default();
        cx.simulate_mouse_down(start, left, modifiers);
        cx.simulate_mouse_move(target, left, modifiers);
        cx.simulate_mouse_up(target, left, modifiers);
        assert_eq!(
            bounds(cx, "results-prefix-left".into()).unwrap().size.width,
            prefix
        );
    }
}

mod find_files {
    use super::*;
    use crate::find_dialog::{Field, FindDialog, Status, status_text};
    use yagni_commander_core::find::SearchSummary;

    /// `open`'s folder plus `a/x.rs` and `b/y.txt` (containing "needle").
    fn opened(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
        let (tmp, commander, cx) = open(cx);
        std::fs::write(tmp.path().join("a/x.rs"), b"fn main").unwrap();
        std::fs::write(tmp.path().join("b/y.txt"), b"a needle here").unwrap();
        activate(cx);
        (tmp, commander, cx)
    }

    fn dialog(cx: &mut VisualTestContext) -> Entity<FindDialog> {
        file_manager(cx).read_with(cx, |this, _| this.find.clone().expect("find dialog"))
    }

    fn running(cx: &mut VisualTestContext) -> bool {
        let view = dialog(cx);
        view.read_with(cx, |v, _| v.running())
    }

    fn results(cx: &mut VisualTestContext) -> Vec<String> {
        let view = dialog(cx);
        view.read_with(cx, |v, _| v.result_labels())
    }

    fn set(cx: &mut VisualTestContext, field: Field, text: &str) {
        let view = dialog(cx);
        view.update_in(cx, |v, window, cx| v.set_field(field, text, window, cx));
    }

    /// Alt-F7, the masks typed, Enter; waits for the search to end.
    fn search(cx: &mut VisualTestContext, masks: &str) {
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        set(cx, Field::Masks, masks);
        run_search(cx);
    }

    fn run_search(cx: &mut VisualTestContext) {
        let view = dialog(cx);
        view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        wait_until(cx, |cx| !running(cx));
    }

    #[gpui_kit::test]
    fn alt_f7_and_the_menu_action_open_the_dialog(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        let view = dialog(cx);
        let search_in = view.read_with(cx, |v, cx| v.field(Field::SearchIn, cx));
        assert_eq!(search_in, tmp.path().display().to_string());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        cx.dispatch_action(crate::actions::FindFiles);
        cx.run_until_parked();
        assert!(dialog_open(cx));
    }

    /// Test windows draw only when asked: the list's fit takes a frame.
    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    #[gpui_kit::test]
    fn in_a_short_window_the_list_shrinks_so_the_status_line_shows(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(1000.0)));
        search(cx, "*");
        settle(cx);
        let tall = cx.debug_bounds("find-list").unwrap().size.height;
        assert_eq!(tall, px(240.0), "nothing given up while it fits");
        let gap = |cx: &mut VisualTestContext| {
            let status = cx.debug_bounds("find-status").unwrap();
            cx.debug_bounds("button-Search").unwrap().top() - status.bottom()
        };
        let room = gap(cx);
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(560.0)));
        settle(cx);
        let list = cx.debug_bounds("find-list").unwrap();
        let status = cx.debug_bounds("find-status").unwrap();
        let button = cx.debug_bounds("button-Search").unwrap();
        assert!(list.size.height < tall, "{list:?}");
        assert!(status.bottom() <= button.top(), "{status:?} {button:?}");
        // All of the overflow, or the dialog scrolls by the rest.
        assert!((gap(cx) - room).abs() < px(1.0), "{:?} {room:?}", gap(cx));
        // Taller again: the list gets its height back.
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(1000.0)));
        settle(cx);
        assert_eq!(cx.debug_bounds("find-list").unwrap().size.height, tall);
    }

    #[gpui_kit::test]
    fn hidden_files_are_found_until_alt_h_turns_them_off(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        std::fs::write(tmp.path().join("a/.dot.rs"), b"").unwrap();
        std::fs::create_dir(tmp.path().join(".cfg")).unwrap();
        std::fs::write(tmp.path().join(".cfg/in.rs"), b"").unwrap();
        search(cx, "*.rs");
        assert_eq!(results(cx), [".cfg/in.rs", "a/.dot.rs", "a/x.rs"]);
        cx.simulate_keystrokes("alt-h");
        run_search(cx);
        assert_eq!(results(cx), ["a/x.rs"]);
        // Kept while the app runs, like the other boxes.
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        let view = dialog(cx);
        assert!(!view.read_with(cx, |v, _| v.options()[1]));
    }

    #[gpui_kit::test]
    fn a_name_search_lists_results_and_enter_goes_to_the_file(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = opened(cx);
        search(cx, "*.rs");
        assert_eq!(results(cx), ["a/x.rs"]);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
        let at = commander.read_with(cx, |c, _| {
            c.panel(Side::Left).cursor_entry().unwrap().label.clone()
        });
        assert_eq!(at, "x.rs");
        // The panel has the keys again.
        cx.simulate_keystrokes("home");
        assert_eq!(cursor(&commander, Side::Left, cx), 0);
    }

    #[gpui_kit::test]
    fn the_results_list_takes_arrow_keys(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = opened(cx);
        search(cx, "*.rs *.txt");
        assert_eq!(results(cx), ["a/x.rs", "b/y.txt"]);
        cx.simulate_keystrokes("down down up end home pagedown enter");
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    fn drawn(cx: &mut VisualTestContext, selector: &str) -> bool {
        bounds(cx, selector.to_owned()).is_some()
    }

    #[gpui_kit::test]
    fn focus_shows_on_one_control_at_a_time(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        search(cx, "*.rs *.txt");
        // The list has focus after a search: a bright cursor, no rings.
        assert!(drawn(cx, "find-cursor-focused"));
        assert!(!drawn(cx, "focus-ring-button"));
        // The buttons: a ring on the selected one, the cursor muted.
        cx.simulate_keystrokes("tab");
        assert!(drawn(cx, "focus-ring-button"));
        assert!(!drawn(cx, "find-cursor-focused"));
        assert!(drawn(cx, "find-cursor"), "still shown, muted");
        cx.simulate_keystrokes("shift-tab");
        assert!(drawn(cx, "find-cursor-focused"));
        assert!(!drawn(cx, "focus-ring-button"));
        // Back again: the last option box, which Space toggles.
        cx.simulate_keystrokes("shift-tab");
        assert!(drawn(cx, "focus-ring-find-not"));
        assert!(!drawn(cx, "find-cursor-focused"));
        let view = dialog(cx);
        assert!(!view.read_with(cx, |v, _| v.options()[5]));
        cx.simulate_keystrokes("space");
        assert!(view.read_with(cx, |v, _| v.options()[5]));
        cx.simulate_keystrokes("space");
        assert!(!view.read_with(cx, |v, _| v.options()[5]));
        // A text field: its own ring, none of ours.
        view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
        assert!(!drawn(cx, "focus-ring-find-not"));
        assert!(!drawn(cx, "focus-ring-button"));
        assert!(!drawn(cx, "find-cursor-focused"));
    }

    #[gpui_kit::test]
    fn the_grip_sits_square_in_the_dialogs_corner(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        let dialog = bounds(cx, "dialog-0".into()).unwrap();
        let grip = bounds(cx, "find-grip-dots".into()).unwrap();
        let right = dialog.right() - grip.right();
        let bottom = dialog.bottom() - grip.bottom();
        assert_eq!(right, bottom, "the same inset from both edges");
        assert!(
            right >= gpui_kit::px(4.0) && right <= gpui_kit::px(8.0),
            "{right:?}"
        );
    }

    #[gpui_kit::test]
    fn the_dialog_resizes_from_its_corner_but_not_below_its_size(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        // Room to grow: in a short window the list gives up height.
        cx.simulate_resize(gpui_kit::size(px(1400.0), px(1200.0)));
        search(cx, "*.rs");
        let list = |cx: &mut VisualTestContext| bounds(cx, "find-list".into()).unwrap().size;
        let before = list(cx);
        let grip = center(cx, "find-grip");
        let drag = |cx: &mut VisualTestContext, dx: f32, dy: f32| {
            let left = gpui_kit::MouseButton::Left;
            let modifiers = gpui_kit::Modifiers::default();
            let to = gpui_kit::point(grip.x + gpui_kit::px(dx), grip.y + gpui_kit::px(dy));
            cx.simulate_mouse_down(grip, left, modifiers);
            cx.simulate_mouse_move(to, left, modifiers);
            cx.simulate_mouse_up(to, left, modifiers);
            cx.run_until_parked();
        };
        drag(cx, 50.0, 80.0);
        let bigger = list(cx);
        // Centered: the corner follows the mouse, so the width grows twice.
        assert_eq!(bigger.width, before.width + gpui_kit::px(100.0));
        assert_eq!(bigger.height, before.height + gpui_kit::px(80.0));
        // Released: moving on changes nothing.
        cx.simulate_mouse_move(grip, None, gpui_kit::Modifiers::default());
        assert_eq!(list(cx), bigger);
        // Never smaller than it opened.
        let grip_now = center(cx, "find-grip");
        let left = gpui_kit::MouseButton::Left;
        let modifiers = gpui_kit::Modifiers::default();
        let far = gpui_kit::point(gpui_kit::px(1.0), gpui_kit::px(1.0));
        cx.simulate_mouse_down(grip_now, left, modifiers);
        cx.simulate_mouse_move(far, left, modifiers);
        cx.simulate_mouse_up(far, left, modifiers);
        assert_eq!(list(cx), before);
        // The size stays for the next Alt-F7.
        drag(cx, 50.0, 80.0);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        assert_eq!(list(cx), bigger);
    }

    #[gpui_kit::test]
    fn the_dialog_resizes_in_px_when_zoomed(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_resize(gpui_kit::size(px(1400.0), px(1600.0)));
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cx.simulate_keystrokes("alt-f7");
        let list = |cx: &mut VisualTestContext| bounds(cx, "find-list".into()).unwrap().size;
        let before = list(cx);
        let grip = center(cx, "find-grip");
        let left = gpui_kit::MouseButton::Left;
        let modifiers = gpui_kit::Modifiers::default();
        let to = gpui_kit::point(grip.x + gpui_kit::px(50.0), grip.y + gpui_kit::px(80.0));
        cx.simulate_mouse_down(grip, left, modifiers);
        cx.simulate_mouse_move(to, left, modifiers);
        cx.simulate_mouse_up(to, left, modifiers);
        cx.run_until_parked();
        let bigger = list(cx);
        assert_eq!(bigger.height, before.height + gpui_kit::px(80.0));
        assert!(bigger.width > before.width);
    }

    #[gpui_kit::test]
    fn double_click_goes_to_the_file(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = opened(cx);
        search(cx, "y.txt");
        click(cx, "find-result-0", 2);
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
    }

    #[gpui_kit::test]
    fn a_content_search_and_its_options(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        set(cx, Field::Text, "NEEDLE");
        run_search(cx);
        assert_eq!(results(cx), ["b/y.txt"]);
        click(cx, "find-case", 1);
        run_search(cx);
        assert!(results(cx).is_empty(), "case-sensitive");
        click(cx, "find-case", 1);
        click(cx, "find-not", 1);
        set(cx, Field::Masks, "*.rs *.txt");
        run_search(cx);
        assert_eq!(results(cx), ["a/x.rs"], "not containing");
        click(cx, "find-not", 1);
        click(cx, "find-regex", 1);
        click(cx, "find-words", 1);
        set(cx, Field::Text, "ne+dle|fn");
        run_search(cx);
        assert_eq!(results(cx), ["a/x.rs", "b/y.txt"]);
    }

    /// `opened`'s folder plus `.git/g.rs`, `node_modules/n.rs`, `bin/b.rs`.
    fn with_tooling(tmp: &tempfile::TempDir) {
        for dir in [".git", "node_modules", "bin"] {
            std::fs::create_dir(tmp.path().join(dir)).unwrap();
            std::fs::write(tmp.path().join(dir).join("x.rs"), b"").unwrap();
        }
    }

    #[gpui_kit::test]
    fn git_and_node_modules_are_skipped_by_default(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        with_tooling(&tmp);
        search(cx, "*.rs");
        assert_eq!(results(cx), ["a/x.rs", "bin/x.rs"]);
        let status = dialog(cx).read_with(cx, |v, _| v.status());
        assert_eq!(status, "2 found, 2 folders skipped");
        assert_eq!(
            dialog(cx).read_with(cx, |v, _| v.skip_text()),
            ".git, node_modules"
        );
    }

    #[gpui_kit::test]
    fn the_skip_popup_toggles_folders_and_remembers_them(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        with_tooling(&tmp);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        click(cx, "find-skip", 1);
        assert!(drawn(cx, "find-skip-popup"));
        // .git, node_modules, bin: Space turns bin on, then .git off.
        cx.simulate_keystrokes("down down space up up space");
        // Enter closes the popup, not the dialog, and searches nothing.
        cx.simulate_keystrokes("enter");
        assert!(!drawn(cx, "find-skip-popup"));
        assert!(dialog_open(cx));
        assert!(!running(cx) && results(cx).is_empty());
        assert_eq!(
            dialog(cx).read_with(cx, |v, _| v.skip_text()),
            "node_modules, bin"
        );
        set(cx, Field::Masks, "*.rs");
        run_search(cx);
        assert_eq!(results(cx), [".git/x.rs", "a/x.rs"]);
        // Saved in the state file's data, for the next start.
        let saved = cx.update(|_, cx| cx.global::<AppState>().state.find_skip.clone());
        assert_eq!(
            saved,
            Some(vec!["node_modules".to_owned(), "bin".to_owned()])
        );
        // Escape closes the popup only, too.
        click(cx, "find-skip", 1);
        cx.simulate_keystrokes("escape");
        assert!(!drawn(cx, "find-skip-popup"));
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn a_click_on_a_skip_popup_row_toggles_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        click(cx, "find-skip", 1);
        click(cx, "find-skip-row-3", 1); // obj
        assert_eq!(
            dialog(cx).read_with(cx, |v, _| v.skip_text()),
            ".git, node_modules, obj"
        );
    }

    #[gpui_kit::test]
    fn the_mouse_moves_the_skip_popups_cursor(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        click(cx, "find-skip", 1);
        hover(cx, "find-skip-row-3"); // obj
        cx.simulate_keystrokes("space");
        assert_eq!(
            dialog(cx).read_with(cx, |v, _| v.skip_text()),
            ".git, node_modules, obj"
        );
    }

    #[gpui_kit::test]
    fn the_saved_skip_list_is_used_on_the_next_start(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        with_tooling(&tmp);
        cx.update(|_, cx| {
            cx.global_mut::<AppState>().state.find_skip = Some(vec!["bin".to_owned()]);
        });
        search(cx, "*.rs");
        assert_eq!(results(cx), [".git/x.rs", "a/x.rs", "node_modules/x.rs"]);
    }

    #[test]
    fn skip_texts() {
        use crate::find_dialog::skip_text;
        let on = |names: &[&str]| -> Vec<bool> {
            yagni_commander_core::find::SKIP_FOLDERS
                .iter()
                .map(|f| names.contains(f))
                .collect()
        };
        assert_eq!(skip_text(&on(&[])), "none");
        assert_eq!(skip_text(&on(&[".git", "bin", "obj"])), ".git, bin, obj");
        assert_eq!(
            skip_text(&on(&[".git", "node_modules", "bin", "obj", "target"])),
            ".git, node_modules +3"
        );
    }

    #[gpui_kit::test]
    fn names_and_text_each_have_a_case_box(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        std::fs::write(tmp.path().join("README"), b"").unwrap();
        std::fs::write(tmp.path().join("readme.md"), b"").unwrap();
        search(cx, "README");
        assert_eq!(results(cx), ["README", "readme.md"]);
        // The text box leaves names alone.
        click(cx, "find-case", 1);
        run_search(cx);
        assert_eq!(results(cx), ["README", "readme.md"]);
        click(cx, "find-case", 1);
        click(cx, "find-case-names", 1);
        run_search(cx);
        assert_eq!(results(cx), ["README"]);
    }

    #[gpui_kit::test]
    fn case_sensitive_text_keeps_names_case_insensitive(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        std::fs::write(tmp.path().join("UserService.cs"), b"var client = 1;").unwrap();
        std::fs::write(tmp.path().join("other-service.txt"), b"Client only").unwrap();
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        set(cx, Field::Text, "client");
        click(cx, "find-case", 1);
        set(cx, Field::Masks, "*service*");
        run_search(cx);
        assert_eq!(results(cx), ["UserService.cs"]);
    }

    #[gpui_kit::test]
    fn the_dialog_remembers_fields_and_results_and_resets_search_in(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        search(cx, "*.rs");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        cx.simulate_keystrokes("down enter"); // into a
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        let view = dialog(cx);
        let (masks, search_in) = view.read_with(cx, |v, cx| {
            (v.field(Field::Masks, cx), v.field(Field::SearchIn, cx))
        });
        assert_eq!(masks, "*.rs");
        assert_eq!(search_in, tmp.path().join("a").display().to_string());
        assert_eq!(results(cx), ["a/x.rs"]);
    }

    #[gpui_kit::test]
    fn escape_stops_a_search_then_closes(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        let view = dialog_with_hold(cx);
        set(cx, Field::Masks, "*");
        view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(running(cx));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(dialog_open(cx), "the first Escape stops");
        assert!(!running(cx));
        let status = view.read_with(cx, |v, _| v.status());
        assert!(status.ends_with(", stopped"), "{status}");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
    }

    /// Opens the dialog with its next search held before the walk.
    fn dialog_with_hold(cx: &mut VisualTestContext) -> Entity<FindDialog> {
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        let view = dialog(cx);
        view.update(cx, |v, _| v.hold = true);
        view
    }

    #[gpui_kit::test]
    fn a_closed_search_never_adds_to_the_next_one(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        let view = dialog_with_hold(cx);
        set(cx, Field::Masks, "*.txt");
        view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let first = view.read_with(cx, |v, _| v.held().unwrap());
        // Close stops it; a new search starts while the first is held.
        click(cx, "button-Close", 1);
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        search(cx, "*.rs");
        first.store(false, std::sync::atomic::Ordering::Relaxed);
        for _ in 0..5 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(200));
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(results(cx), ["a/x.rs"]);
    }

    #[gpui_kit::test]
    fn feed_to_panel_opens_a_new_tab_on_the_active_side(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = opened(cx);
        search(cx, "*.rs *.txt");
        click(cx, "button-Feed to listbox", 1);
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(commander.read_with(cx, |c, _| c.active()), Side::Left);
        let (tabs, front, searched_from_stays) = commander.read_with(cx, |c, _| {
            let tabs = c.tabs(Side::Left);
            (
                tabs.count(),
                tabs.index(),
                !tabs.get(0).unwrap().in_results(),
            )
        });
        assert_eq!((tabs, front), (2, 1));
        assert!(searched_from_stays);
        assert!(!commander.read_with(cx, |c, _| c.panel(Side::Right).in_results()));
        let (in_results, labels) = commander.read_with(cx, |c, _| {
            let panel = c.panel(Side::Left);
            (
                panel.in_results(),
                panel
                    .entries()
                    .iter()
                    .map(|e| e.label.clone())
                    .collect::<Vec<_>>(),
            )
        });
        assert!(in_results);
        assert_eq!(labels, ["..", "a/x.rs", "b/y.txt"]);
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        // The keys go to the results.
        cx.simulate_keystrokes("end");
        assert_eq!(cursor(&commander, Side::Left, cx), 2);
    }

    #[gpui_kit::test]
    fn copy_keys_on_a_result_use_its_real_path(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        search(cx, "*.rs");
        click(cx, "button-Feed to listbox", 1);
        cx.run_until_parked();
        cx.simulate_keystrokes("end ctrl-c");
        let file = tmp.path().join("a/x.rs");
        assert_eq!(clipboard_text(cx), Some(file.display().to_string()));
        cx.simulate_keystrokes("ctrl-shift-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("x.rs"));
        cx.simulate_keystrokes("ctrl-alt-c");
        let dir = tmp.path().join("a");
        assert_eq!(clipboard_text(cx), Some(dir.display().to_string()));
    }

    #[gpui_kit::test]
    fn feed_shares_the_dialogs_results_instead_of_copying_them(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = opened(cx);
        search(cx, "*.rs *.txt");
        let view = dialog(cx);
        let found = view.read_with(cx, |v, _| v.found_entries());
        click(cx, "button-Feed to listbox", 1);
        cx.run_until_parked();
        let shared = commander.read_with(cx, |c, _| {
            std::sync::Arc::ptr_eq(&c.panel(c.active()).results().unwrap().entries, &found)
        });
        assert!(shared);
    }

    #[gpui_kit::test]
    fn alt_l_feeds_to_the_panel_from_anywhere_in_the_dialog(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = opened(cx);
        let fed = |cx: &mut VisualTestContext| {
            commander.read_with(cx, |c, _| c.panel(c.active()).in_results())
        };
        // From the results list (focused after a search).
        search(cx, "*.rs");
        cx.simulate_keystrokes("alt-l");
        cx.run_until_parked();
        assert!(!dialog_open(cx) && fed(cx), "from the list");
        // From a text field: nothing typed into it.
        cx.simulate_keystrokes("backspace");
        search(cx, "*.rs");
        let view = dialog(cx);
        view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
        cx.simulate_keystrokes("alt-l");
        cx.run_until_parked();
        assert!(!dialog_open(cx) && fed(cx), "from a field");
        assert_eq!(
            view.read_with(cx, |v, cx| v.field(Field::Masks, cx)),
            "*.rs"
        );
        // From the buttons.
        cx.simulate_keystrokes("backspace");
        search(cx, "*.rs");
        cx.simulate_keystrokes("tab alt-l");
        cx.run_until_parked();
        assert!(!dialog_open(cx) && fed(cx), "from the buttons");
    }

    #[gpui_kit::test]
    fn alt_f_selects_search_for_from_the_list_and_the_buttons(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        search(cx, "*.rs");
        let view = dialog(cx);
        cx.simulate_keystrokes("alt-f");
        cx.simulate_input("x");
        assert_eq!(view.read_with(cx, |v, cx| v.field(Field::Masks, cx)), "x");
        search(cx, "*.rs");
        cx.simulate_keystrokes("tab alt-f");
        cx.simulate_input("y");
        assert_eq!(view.read_with(cx, |v, cx| v.field(Field::Masks, cx)), "y");
        assert!(dialog_open(cx), "the dialog stays");
    }

    #[gpui_kit::test]
    fn alt_t_selects_containing_text_from_a_field_the_list_and_the_buttons(
        cx: &mut TestAppContext,
    ) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        let view = dialog(cx);
        let text =
            |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.field(Field::Text, cx));
        // From Search for, with its text replaced when typed over.
        cx.simulate_keystrokes("alt-t");
        cx.simulate_input("old");
        view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
        cx.simulate_keystrokes("alt-t");
        cx.simulate_input("x");
        assert_eq!(text(cx), "x", "from a field");
        search(cx, "*.rs");
        cx.simulate_keystrokes("alt-t");
        cx.simulate_input("y");
        assert_eq!(text(cx), "y", "from the list");
        search(cx, "*.rs");
        cx.simulate_keystrokes("tab alt-t");
        cx.simulate_input("z");
        assert_eq!(text(cx), "z", "from the buttons");
        assert!(dialog_open(cx), "the dialog stays");
    }

    #[gpui_kit::test]
    fn alt_i_selects_search_in(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-i");
        cx.simulate_input("/x");
        let view = dialog(cx);
        assert_eq!(
            view.read_with(cx, |v, cx| v.field(Field::SearchIn, cx)),
            "/x"
        );
    }

    #[gpui_kit::test]
    fn alt_letters_toggle_the_option_boxes_and_focus_stays(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        let view = dialog(cx);
        assert_eq!(
            view.read_with(cx, |v, _| v.options()),
            [false, true, false, false, false, false],
            "only Hidden files at first"
        );
        cx.simulate_keystrokes("alt-t alt-c alt-h alt-a alt-w alt-r alt-n");
        assert_eq!(
            view.read_with(cx, |v, _| v.options()),
            [true, false, true, true, true, true]
        );
        cx.simulate_input("q");
        assert_eq!(view.read_with(cx, |v, cx| v.field(Field::Text, cx)), "q");
        cx.simulate_keystrokes("alt-a");
        assert_eq!(
            view.read_with(cx, |v, _| v.options()),
            [true, false, false, true, true, true]
        );
    }

    #[gpui_kit::test]
    fn alt_k_opens_skip_folders_and_another_alt_key_closes_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-k");
        cx.run_until_parked();
        assert!(drawn(cx, "find-skip-popup"));
        cx.simulate_keystrokes("alt-f");
        cx.run_until_parked();
        assert!(!drawn(cx, "find-skip-popup"));
        cx.simulate_input("m");
        let view = dialog(cx);
        assert_eq!(view.read_with(cx, |v, cx| v.field(Field::Masks, cx)), "m");
    }

    #[gpui_kit::test]
    fn alt_s_searches_and_stops(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        dialog_with_hold(cx);
        set(cx, Field::Masks, "*.rs");
        cx.simulate_keystrokes("alt-s");
        cx.run_until_parked();
        assert!(running(cx));
        cx.simulate_keystrokes("alt-s");
        cx.run_until_parked();
        assert!(!running(cx), "Stop");
        cx.simulate_keystrokes("alt-s");
        wait_until(cx, |cx| !running(cx));
        assert_eq!(results(cx), ["a/x.rs"]);
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn alt_g_goes_to_the_selected_result_from_anywhere(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = opened(cx);
        let on_result = |cx: &mut VisualTestContext| {
            commander.read_with(cx, |c, _| {
                let name = &c.panel(c.active()).cursor_entry().unwrap().name;
                name.to_string_lossy().ends_with(".rs")
            })
        };
        search(cx, "*.rs");
        cx.simulate_keystrokes("alt-g");
        cx.run_until_parked();
        assert!(!dialog_open(cx) && on_result(cx), "from the list");
        cx.simulate_keystrokes("home");
        assert!(!on_result(cx));
        search(cx, "*.rs");
        let view = dialog(cx);
        view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
        cx.simulate_keystrokes("alt-g");
        cx.run_until_parked();
        assert!(!dialog_open(cx) && on_result(cx), "from a field");
        assert_eq!(
            view.read_with(cx, |v, cx| v.field(Field::Masks, cx)),
            "*.rs",
            "nothing typed"
        );
        cx.simulate_keystrokes("home");
        search(cx, "*.rs");
        cx.simulate_keystrokes("tab alt-g");
        cx.run_until_parked();
        assert!(!dialog_open(cx) && on_result(cx), "from the buttons");
    }

    #[gpui_kit::test]
    fn alt_g_does_nothing_without_results(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        search(cx, "*.nothing");
        cx.simulate_keystrokes("alt-g");
        cx.run_until_parked();
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn feed_does_nothing_without_results(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = opened(cx);
        search(cx, "*.none");
        click(cx, "button-Feed to listbox", 1);
        cx.run_until_parked();
        assert!(dialog_open(cx));
        assert!(!commander.read_with(cx, |c, _| c.panel(Side::Left).in_results()));
    }

    #[gpui_kit::test]
    fn f3_on_a_result_opens_a_viewer_and_the_dialog_stays(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        search(cx, "*.txt");
        cx.simulate_keystrokes("f3");
        cx.run_until_parked();
        assert_eq!(viewers(cx), 1);
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn f4_on_a_result_opens_the_editor_and_the_dialog_stays(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        let out = tempfile::tempdir().unwrap();
        let got = out.path().join("got");
        // The path comes last, so it is the script's `$0`.
        set_editor(&format!("sh -c 'echo \"$0\" > {}'", got.display()), cx);
        search(cx, "*.txt");
        cx.simulate_keystrokes("f4");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        for _ in 0..200 {
            if std::fs::read_to_string(&got).is_ok_and(|t| t.ends_with('\n')) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            std::fs::read_to_string(&got).unwrap().trim(),
            tmp.path().join("b/y.txt").display().to_string()
        );
    }

    #[gpui_kit::test]
    fn f4_on_a_result_without_an_editor_says_so_over_the_dialog(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        search(cx, "*.txt");
        cx.simulate_keystrokes("f4");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot open editor\nNo editor configured: set `editor` in config.toml."
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        // The error box gave the keys back to the list.
        cx.simulate_keystrokes("f3");
        cx.run_until_parked();
        assert_eq!(viewers(cx), 1);
    }

    /// The match the viewer opened by F3 on a result shows, once its
    /// search ends.
    fn viewer_match(cx: &mut VisualTestContext) -> Option<std::ops::Range<u64>> {
        let viewer = cx
            .windows()
            .into_iter()
            .find_map(|w| crate::viewer_view::tests::viewer_in(w, cx))
            .expect("a viewer");
        wait_until(cx, |cx| !viewer.read_with(cx, |v, _| v.searching()));
        viewer.read_with(cx, |v, _| v.current_match())
    }

    #[gpui_kit::test]
    fn f3_after_a_text_search_shows_the_first_match(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        set(cx, Field::Masks, "*.txt");
        set(cx, Field::Text, "NEEDLE");
        run_search(cx);
        // The fields changed since: the search's own text counts.
        set(cx, Field::Text, "here");
        cx.simulate_keystrokes("f3");
        cx.run_until_parked();
        assert_eq!(viewer_match(cx), Some(2..8));
    }

    #[gpui_kit::test]
    fn f3_in_a_fed_panel_shows_the_first_match_too(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        set(cx, Field::Masks, "*.txt");
        set(cx, Field::Text, "NEEDLE");
        run_search(cx);
        cx.simulate_keystrokes("alt-l");
        cx.run_until_parked();
        assert!(commander.read_with(cx, |c, _| c.panel(c.active()).in_results()));
        // Ctrl-R re-checks the results and keeps the text.
        cx.simulate_keystrokes("ctrl-r end f3");
        cx.run_until_parked();
        assert_eq!(viewer_match(cx), Some(2..8));
    }

    #[gpui_kit::test]
    fn f3_after_a_not_containing_search_just_views(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        set(cx, Field::Masks, "*.txt");
        set(cx, Field::Text, "absent");
        click(cx, "find-not", 1);
        run_search(cx);
        cx.simulate_keystrokes("f3");
        cx.run_until_parked();
        assert_eq!(viewer_match(cx), None);
    }

    #[gpui_kit::test]
    fn bad_input_shows_an_error_and_keeps_the_dialog(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = opened(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        let gone = tmp.path().join("gone").display().to_string();
        let cases = [
            (Field::SearchIn, gone.as_str(), "is not a folder"),
            (Field::Text, "(", "Invalid regular expression"),
        ];
        click(cx, "find-regex", 1);
        for (field, text, message) in cases {
            set(cx, field, text);
            let view = dialog(cx);
            view.update_in(cx, |v, window, cx| v.focus_field(Field::Masks, window, cx));
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
            let shown = box_text(cx);
            assert!(shown.contains(message), "{shown}");
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            assert!(dialog_open(cx), "the find dialog stays");
            assert!(!running(cx));
            // Put it right for the next case.
            let fixed = match field {
                Field::SearchIn => tmp.path().display().to_string(),
                _ => String::new(),
            };
            set(cx, field, &fixed);
        }
    }

    #[test]
    fn status_lines() {
        assert_eq!(status_text(&Status::Idle), "");
        assert_eq!(
            status_text(&Status::Running {
                seen: 12345,
                found: 12
            }),
            "Searching... 12,345 files, 12 found"
        );
        let done = SearchSummary {
            found: 12,
            unreadable: 3,
            other_filesystems: 1,
            stopped: true,
            ..SearchSummary::default()
        };
        assert_eq!(
            status_text(&Status::Done(done)),
            "12 found, 3 unreadable, 1 other filesystem skipped, stopped"
        );
        let two = SearchSummary {
            other_filesystems: 2,
            ..SearchSummary::default()
        };
        assert_eq!(
            status_text(&Status::Done(two)),
            "0 found, 2 other filesystems skipped"
        );
        let skipped = SearchSummary {
            skipped: 1,
            ..SearchSummary::default()
        };
        assert_eq!(
            status_text(&Status::Done(skipped)),
            "0 found, 1 folder skipped"
        );
    }
}

mod open_terminal {
    use super::*;

    /// A stand-in terminal that writes the folder it started in to `out`.
    fn use_recording_terminal(
        dir: &std::path::Path,
        cx: &mut VisualTestContext,
    ) -> std::path::PathBuf {
        let out = dir.join("terminal-ran-in");
        let command = format!("sh -c 'pwd > \"{}\"'", out.display());
        file_manager(cx).update(cx, |this, _| this.terminal = Some(command));
        out
    }

    /// `pwd`'s answer for `dir`: on macOS the temporary folder is behind a
    /// symlink (`/var` is `/private/var`).
    fn physical(dir: &std::path::Path) -> String {
        dir.canonicalize().unwrap().display().to_string()
    }

    fn started_in(out: &std::path::Path, cx: &mut VisualTestContext) -> String {
        wait_until(cx, |_| {
            std::fs::read_to_string(out).is_ok_and(|s| s.ends_with('\n'))
        });
        std::fs::read_to_string(out).unwrap().trim().to_owned()
    }

    #[gpui_kit::test]
    fn ctrl_shift_t_starts_a_terminal_in_the_active_panels_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let out = use_recording_terminal(tmp.path(), cx);
        cx.simulate_keystrokes("tab down enter"); // the right panel into a
        cx.simulate_keystrokes("ctrl-shift-t");
        assert_eq!(started_in(&out, cx), physical(&tmp.path().join("a")));
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn the_menu_item_does_the_same(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let out = use_recording_terminal(tmp.path(), cx);
        cx.dispatch_action(crate::actions::OpenTerminal);
        assert_eq!(started_in(&out, cx), physical(tmp.path()));
    }

    #[gpui_kit::test]
    fn inside_an_archive_it_starts_in_the_archives_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = super::archive_browsing::inside_zip(cx);
        let out = use_recording_terminal(tmp.path(), cx);
        cx.simulate_keystrokes("ctrl-shift-t");
        assert_eq!(started_in(&out, cx), physical(tmp.path()));
    }

    #[gpui_kit::test]
    fn the_terminal_setting_replaces_the_default_and_gets_the_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let out = tmp.path().join("terminal-ran-in");
        // `$0` is the folder given, then the folder it started in.
        let command = format!(
            r#"terminal = "sh -c 'printf \"%s %s\\n\" \"$0\" \"$(pwd)\" > \"$1\"' {{active_dir}} '{}'""#,
            out.display()
        );
        use_config(cfg.path(), &command, cx);
        cx.simulate_keystrokes("tab down enter"); // the right panel into a
        cx.simulate_keystrokes("ctrl-shift-t");
        let dir = tmp.path().join("a");
        let wanted = format!("{} {}", dir.display(), physical(&dir));
        assert_eq!(started_in(&out, cx), wanted);
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn a_terminal_setting_with_another_parameter_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "terminal = \"kitty {active_path}\"\n", cx);
        cx.simulate_keystrokes("ctrl-shift-t");
        wait_until(cx, dialog_open);
        let text = box_text(cx);
        assert!(text.starts_with("Cannot open a terminal"), "{text}");
        assert!(text.contains("no parameter but {active_dir}"), "{text}");
    }

    #[gpui_kit::test]
    fn a_terminal_that_cannot_start_shows_an_error(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        file_manager(cx).update(cx, |this, _| {
            this.terminal = Some("no-such-terminal-here".into())
        });
        cx.simulate_keystrokes("ctrl-shift-t");
        wait_until(cx, dialog_open);
        let text = box_text(cx);
        assert!(text.starts_with("Cannot open a terminal"), "{text}");
        assert!(text.contains("no-such-terminal-here"), "{text}");
    }

    /// The left panel on a host, a recording terminal, and the command the
    /// box offers for that folder.
    fn on_host(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        Entity<Commander>,
        std::path::PathBuf,
        String,
        &mut VisualTestContext,
    ) {
        let (tmp, commander, cx) = super::remote_folders::on_remote(cx);
        let out = use_recording_terminal(tmp.path(), cx);
        let remote = path(&commander, Side::Left, cx);
        let command = yagni_commander_core::remote::shell_command(&remote).unwrap();
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".into()));
        cx.simulate_keystrokes("ctrl-shift-t");
        assert!(dialog_open(cx));
        (tmp, commander, out, command, cx)
    }

    #[gpui_kit::test]
    fn on_a_host_enter_copies_the_ssh_command_and_starts_a_terminal_in_home(
        cx: &mut TestAppContext,
    ) {
        let (_tmp, _commander, out, command, cx) = on_host(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(clipboard_text(cx).as_deref(), Some(command.as_str()));
        let home = yagni_commander_core::storage::home_dir();
        assert_eq!(started_in(&out, cx), home.display().to_string());
    }

    #[gpui_kit::test]
    fn copy_only_starts_no_terminal(cx: &mut TestAppContext) {
        let (_tmp, _commander, out, command, cx) = on_host(cx);
        cx.simulate_keystrokes("left enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(clipboard_text(cx).as_deref(), Some(command.as_str()));
        for _ in 0..10 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
        }
        assert!(!out.exists());
    }

    #[gpui_kit::test]
    fn alt_o_copies_only(cx: &mut TestAppContext) {
        let (_tmp, _commander, out, command, cx) = on_host(cx);
        cx.simulate_keystrokes("alt-o");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(clipboard_text(cx).as_deref(), Some(command.as_str()));
        for _ in 0..10 {
            cx.executor()
                .advance_clock(crate::file_manager::commands::OPENER_POLL);
            cx.run_until_parked();
        }
        assert!(!out.exists());
    }

    #[gpui_kit::test]
    fn cancel_and_escape_copy_nothing(cx: &mut TestAppContext) {
        let (_tmp, commander, out, _command, cx) = on_host(cx);
        cx.simulate_keystrokes("right enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        cx.simulate_keystrokes("ctrl-shift-t");
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(clipboard_text(cx).as_deref(), Some("before"));
        assert!(!out.exists());
        // Focus is back on the panels: the keys move the cursor again.
        cx.simulate_keystrokes("home");
        assert_eq!(cursor(&commander, Side::Left, cx), 0);
    }
}

mod zoom {
    use super::*;
    use crate::zoom::Zoom;
    use gpui_kit::component::ActiveTheme as _;

    fn ui_font_size(cx: &mut VisualTestContext) -> f32 {
        cx.run_until_parked();
        cx.update(|_, cx| f32::from(cx.theme().font_size))
    }

    #[gpui_kit::test]
    fn keypad_plus_and_minus_change_the_ui_level(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("ctrl-add ctrl-add");
        assert_eq!(ui_font_size(cx), 18.0);
        cx.simulate_keystrokes("ctrl-subtract");
        assert_eq!(ui_font_size(cx), 17.0);
    }

    #[gpui_kit::test]
    fn ctrl_equals_minus_and_zero_change_the_ui_level(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("ctrl-=");
        assert_eq!(ui_font_size(cx), 17.0);
        cx.simulate_keystrokes("ctrl-+");
        assert_eq!(ui_font_size(cx), 18.0);
        cx.simulate_keystrokes("ctrl-- ctrl-- ctrl--");
        assert_eq!(ui_font_size(cx), 15.0);
        cx.simulate_keystrokes("ctrl-0");
        assert_eq!(ui_font_size(cx), 16.0);
        let saved = cx.update(|_, cx| cx.global::<AppState>().state.ui_zoom);
        assert_eq!(saved, 16.0);
        assert_eq!(
            cx.update(|_, cx| Zoom::get(cx).viewer),
            16.0,
            "viewer level untouched"
        );
    }

    #[cfg(target_os = "linux")]
    #[gpui_kit::test]
    fn show_menu_zoom_in_raises_the_ui_level(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        // Show is the 3rd menu; Zoom in is third from the end (Up wraps to the last item).
        cx.simulate_keystrokes("f10 right right right up up up enter");
        assert_eq!(ui_font_size(cx), 17.0);
    }

    #[gpui_kit::test]
    fn the_level_stops_at_its_limits(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        for _ in 0..30 {
            cx.simulate_keystrokes("ctrl-=");
        }
        assert_eq!(ui_font_size(cx), 32.0);
        for _ in 0..30 {
            cx.simulate_keystrokes("ctrl--");
        }
        assert_eq!(ui_font_size(cx), 10.0);
    }

    #[gpui_kit::test]
    fn ctrl_equals_does_not_reach_the_quick_search(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("b");
        cx.simulate_keystrokes("ctrl-=");
        assert_eq!(ui_font_size(cx), 17.0);
        let search = commander.read_with(cx, |c, _| c.search().map(str::to_owned));
        assert_eq!(
            search.as_deref(),
            Some("b"),
            "zooming neither types `=` nor ends the search"
        );
    }

    #[gpui_kit::test]
    fn installing_the_theme_keeps_the_ui_level(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("ctrl-= ctrl-=");
        cx.update(|_, cx| Theme::default().install(cx));
        assert_eq!(ui_font_size(cx), 18.0);
    }

    #[gpui_kit::test]
    fn rows_scale_with_the_ui_level(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let before = bounds(cx, "row-left-0".into()).unwrap().size.height;
        assert_eq!(before, px(22.0));
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        let after = bounds(cx, "row-left-0".into()).unwrap().size.height;
        assert_eq!(after, px(33.0), "22 px at 24 px is 33 px");
        let tab = bounds(cx, "tab-left-0".into()).unwrap().size.height;
        assert_eq!(tab, px(33.0), "tab 22 px (26 - 4) at 24 px");
    }

    #[gpui_kit::test]
    fn page_down_follows_the_zoom(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..200 {
            std::fs::write(tmp.path().join(format!("f{i:03}")), b"").unwrap();
        }
        setup(cx);
        let commander = cx.new(|_| Commander::new(tmp.path(), tmp.path(), false).unwrap());
        let cx = window_on(commander.clone(), cx);
        file_manager(cx).update(cx, |this, _| this.load = None);
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cx.run_until_parked();
        let rows = file_manager(cx)
            .read_with(cx, |fm, cx| fm.left.read(cx).visible_rows(cx))
            .unwrap();
        let list = bounds(cx, "list-left".into()).unwrap().size.height;
        assert_eq!(rows, (f32::from(list) / 33.0) as usize);
        cx.simulate_keystrokes("pagedown");
        let cursor = commander.read_with(cx, |c, _| c.panel(Side::Left).cursor());
        assert_eq!(cursor, rows - 1);
    }

    fn cursor_row_is_inside_the_list(cx: &mut VisualTestContext, row: usize) {
        let list = bounds(cx, "list-left".into()).unwrap();
        let drawn = bounds(cx, format!("row-left-{row}")).expect("cursor row not drawn");
        assert!(
            drawn.top() >= list.top() && drawn.bottom() <= list.bottom() + gpui_kit::px(1.0),
            "{drawn:?} outside {list:?}"
        );
    }

    #[gpui_kit::test]
    fn zooming_keeps_the_cursor_in_view(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..200 {
            std::fs::write(tmp.path().join(format!("f{i:03}")), b"").unwrap();
        }
        setup(cx);
        let commander = cx.new(|_| Commander::new(tmp.path(), tmp.path(), false).unwrap());
        let cx = window_on(commander.clone(), cx);
        file_manager(cx).update(cx, |this, _| this.load = None);
        for _ in 0..90 {
            cx.simulate_keystrokes("down");
        }
        let row = commander.read_with(cx, |c, _| c.panel(Side::Left).cursor());
        cursor_row_is_inside_the_list(cx, row);
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cursor_row_is_inside_the_list(cx, row);
        for _ in 0..14 {
            cx.simulate_keystrokes("ctrl--");
        }
        cursor_row_is_inside_the_list(cx, row);
        cx.simulate_keystrokes("ctrl-0");
        cursor_row_is_inside_the_list(cx, row);
    }

    /// `panel_width` is what decides the columns: it must match the layout.
    #[gpui_kit::test]
    fn panel_width_matches_the_drawn_panels(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        for zoom_in in [0, 8] {
            for _ in 0..zoom_in {
                cx.simulate_keystrokes("ctrl-=");
            }
            drag_divider_to(cx, 300.0);
            let split = file_manager(cx).read_with(cx, |fm, _| fm.split_ratio);
            let (viewport, ui) =
                cx.update(|window, cx| (f32::from(window.viewport_size().width), Zoom::get(cx).ui));
            for (side, list) in [(Side::Left, "list-left"), (Side::Right, "list-right")] {
                // The list sits inside the panel's 1 px border.
                let drawn = f32::from(bounds(cx, list.into()).unwrap().size.width) + 2.0;
                let computed = crate::file_manager::panel_width(side, viewport, split, ui);
                assert!(
                    (drawn - computed).abs() < 0.5,
                    "{side:?} at {ui}: {drawn} vs {computed}"
                );
            }
        }
    }

    #[gpui_kit::test]
    fn dragging_the_divider_works_zoomed(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        let before = bounds(cx, "row-left-0".into()).unwrap().size.width;
        let start = center(cx, "divider");
        let target = gpui_kit::point(start.x / 2.0, start.y);
        let modifiers = gpui_kit::Modifiers::default();
        let left = gpui_kit::MouseButton::Left;
        cx.simulate_mouse_down(start, left, modifiers);
        cx.simulate_mouse_move(target, left, modifiers);
        cx.simulate_mouse_up(target, left, modifiers);
        let after = bounds(cx, "row-left-0".into()).unwrap().size.width;
        assert!(after < before * 0.7, "{before:?} -> {after:?}");
        // The divider's center follows the mouse.
        let divider = center(cx, "divider");
        assert!((f32::from(divider.x) - f32::from(target.x)).abs() < 1.0);
    }

    #[gpui_kit::test]
    fn a_prompt_field_scales_with_the_zoom(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("f7");
        let field = bounds(cx, "prompt-field".into()).unwrap();
        let dialog = bounds(cx, "dialog-0".into()).unwrap();
        cx.simulate_keystrokes("escape");
        for _ in 0..16 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cx.simulate_keystrokes("f7");
        let zoomed = bounds(cx, "prompt-field".into()).unwrap();
        assert_eq!(
            zoomed.size.height,
            field.size.height * 2.0,
            "32 px is twice 16 px"
        );
        // gpui-component's own dialog padding is px, so only nearly double.
        assert!(zoomed.size.width > field.size.width * 1.9);
        let wide = bounds(cx, "dialog-0".into()).unwrap();
        assert_eq!(wide.size.width, dialog.size.width * 2.0);
    }

    #[gpui_kit::test]
    fn the_find_dialog_keeps_its_minimum_width_in_rems(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        for _ in 0..8 {
            cx.simulate_keystrokes("ctrl-=");
        }
        cx.simulate_keystrokes("alt-f7");
        let dialog = bounds(cx, "dialog-0".into()).unwrap();
        assert!(
            dialog.size.width >= gpui_kit::px(680.0 * 1.5),
            "{:?}",
            dialog.size.width
        );
    }
}

mod themes {
    use super::*;
    use gpui_kit::component::ActiveTheme as _;

    fn theme_name(cx: &mut VisualTestContext) -> String {
        cx.run_until_parked();
        cx.update(|_, cx| Theme::get(cx).name.clone())
    }

    fn notice(cx: &mut VisualTestContext) -> Option<String> {
        let view = file_manager(cx);
        view.read_with(cx, |this, _| this.notice.as_ref().map(|n| n.to_string()))
    }

    #[gpui_kit::test]
    fn choosing_a_theme_switches_and_saves_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "# mine\n", cx);
        change_setting(Setting::Theme("classic".into()), cx);
        assert_eq!(theme_name(cx), "Classic");
        assert!(
            cx.update(|_, cx| !cx.theme().is_dark()),
            "gpui-component in light mode"
        );
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("theme = \"classic\"")
        );
        change_setting(Setting::Theme("gruvbox-dark".into()), cx);
        assert_eq!(theme_name(cx), "Gruvbox Dark");
        assert!(cx.update(|_, cx| cx.theme().is_dark()));
    }

    #[gpui_kit::test]
    fn ctrl_r_applies_a_hand_edited_theme(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        std::fs::write(&path, "theme = \"classic\"\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(theme_name(cx), "Classic");
    }

    #[gpui_kit::test]
    fn an_unknown_theme_falls_back_with_a_notice_every_time(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        std::fs::write(&path, "theme = \"solarized\"\nicons = false\n").unwrap();
        let text = "Unknown theme \"solarized\", using Tokyo Night";
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(theme_name(cx), "Tokyo Night");
        assert!(!config(cx).icons, "the other settings still apply");
        assert_eq!(notice(cx).as_deref(), Some(text));
        // Any command clears it; Ctrl-R with the same id shows it again.
        cx.simulate_keystrokes("down");
        assert_eq!(notice(cx), None);
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(notice(cx).as_deref(), Some(text));
    }

    #[gpui_kit::test]
    fn unknown_settings_are_named_in_the_status_line(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        std::fs::write(&path, "futur = 1\nicons = false\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        assert_eq!(
            notice(cx).as_deref(),
            Some("Ignored unknown setting: futur")
        );
        assert!(!config(cx).icons, "the other settings still apply");
        cx.simulate_keystrokes("down");
        assert_eq!(notice(cx), None);
    }

    fn settings_view(cx: &mut VisualTestContext) -> Entity<crate::settings_dialog::SettingsView> {
        let view = file_manager(cx);
        view.read_with(cx, |this, _| this.settings.clone())
            .expect("settings open")
    }

    fn dropdown_open(cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        let view = settings_view(cx);
        view.read_with(cx, |this, cx| this.theme_open(cx))
    }

    fn dropdown_value(cx: &mut VisualTestContext) -> Option<String> {
        let view = settings_view(cx);
        view.read_with(cx, |this, cx| this.theme_value(cx))
    }

    /// Ctrl-, then Tab from Close (focused on opening) round to the Theme
    /// dropdown, the first control, and Enter to open it.
    fn open_theme_dropdown(cx: &mut VisualTestContext) {
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert!(!dropdown_open(cx));
        cx.simulate_keystrokes("enter");
        assert!(
            settings_open(cx),
            "Enter opens the list, not the dialog's OK"
        );
        assert!(dropdown_open(cx));
    }

    #[gpui_kit::test]
    fn the_theme_dropdown_switches_with_the_keyboard(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        open_theme_dropdown(cx);
        cx.simulate_keystrokes("down down down down down down enter"); // Classic, the last
        assert_eq!(theme_name(cx), "Classic");
        assert_eq!(config(cx).theme.as_deref(), Some("classic"));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("theme = \"classic\"")
        );
        assert!(settings_open(cx));
        assert_eq!(dropdown_value(cx).as_deref(), Some("Classic"));
    }

    #[gpui_kit::test]
    fn space_opens_the_theme_dropdown(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        cx.simulate_keystrokes("tab"); // Close -> Theme
        press(cx, "space");
        assert!(dropdown_open(cx));
        cx.simulate_keystrokes("down");
        press(cx, "space");
        assert_eq!(theme_name(cx), "Gruvbox Dark");
        assert!(settings_open(cx));
        assert!(!dropdown_open(cx));
    }

    #[gpui_kit::test]
    fn enter_in_the_theme_dropdown_picks_without_closing(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        open_theme_dropdown(cx);
        cx.simulate_keystrokes("down enter");
        assert_eq!(theme_name(cx), "Gruvbox Dark");
        assert!(settings_open(cx));
        assert!(!dropdown_open(cx));
        // Enter on the closed dropdown opens it again, still not the OK.
        cx.simulate_keystrokes("enter");
        assert!(settings_open(cx));
        assert!(dropdown_open(cx));
    }

    #[gpui_kit::test]
    fn escape_closes_the_dropdown_before_the_dialog(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        open_theme_dropdown(cx);
        cx.simulate_keystrokes("down escape");
        assert!(settings_open(cx));
        assert!(!dropdown_open(cx));
        assert_eq!(theme_name(cx), "Tokyo Night");
        assert_eq!(config(cx).theme, None);
        cx.simulate_keystrokes("escape");
        assert!(!settings_open(cx));
    }

    #[gpui_kit::test]
    fn the_theme_dropdown_works_with_the_mouse(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        click(cx, "settings-theme", 1);
        assert!(dropdown_open(cx));
        // The list sits under the trigger: its second row is about two
        // trigger heights down.
        let trigger = cx.debug_bounds("settings-theme").unwrap();
        let second = gpui_kit::point(
            trigger.center().x,
            trigger.bottom() + trigger.size.height * 1.5,
        );
        click_at(cx, second, 1);
        cx.run_until_parked();
        assert_eq!(theme_name(cx), "Gruvbox Dark");
        assert!(settings_open(cx));
        assert!(!dropdown_open(cx));
    }

    #[gpui_kit::test]
    fn a_click_on_the_open_dropdown_closes_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        click(cx, "settings-theme", 1);
        assert!(dropdown_open(cx));
        click(cx, "settings-theme", 1);
        assert!(!dropdown_open(cx), "closed, not closed and reopened");
        assert!(settings_open(cx));
        assert_eq!(theme_name(cx), "Tokyo Night");
    }

    #[gpui_kit::test]
    fn a_row_click_picks_by_its_selector(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        click(cx, "settings-theme", 1);
        assert!(cx.debug_bounds("dropdown-theme-list").is_some());
        click(cx, "dropdown-theme-row-6", 1);
        assert_eq!(theme_name(cx), "Classic");
        assert!(cx.debug_bounds("dropdown-theme-list").is_none());
    }

    #[gpui_kit::test]
    fn the_mouse_moves_the_dropdowns_highlight(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        click(cx, "settings-theme", 1);
        hover(cx, "dropdown-theme-row-6");
        assert_eq!(theme_name(cx), "Tokyo Night", "nothing picked yet");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(theme_name(cx), "Classic");
    }

    #[gpui_kit::test]
    fn a_click_elsewhere_closes_the_list_and_keeps_its_focus(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        open_theme_dropdown(cx);
        // Right of the open list, which covers the field's left part (the
        // field's last ~15 px take no clicks: gpui-component's input).
        let field = cx.debug_bounds("settings-editor").unwrap();
        let beside = gpui_kit::point(
            field.origin.x + gpui_kit::px(250.0),
            field.origin.y + field.size.height / 2.0,
        );
        click_at(cx, beside, 1);
        cx.run_until_parked();
        assert!(!dropdown_open(cx));
        assert!(settings_open(cx));
        cx.simulate_input("vi");
        let view = settings_view(cx);
        assert_eq!(view.read_with(cx, |v, cx| v.editor_text(cx)), "vi");
    }

    #[gpui_kit::test]
    fn the_dropdown_moves_with_home_and_end_and_closes_on_tab(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        open_theme_dropdown(cx);
        cx.simulate_keystrokes("end enter");
        assert_eq!(theme_name(cx), "Classic");
        cx.simulate_keystrokes("enter home enter");
        assert_eq!(theme_name(cx), "Tokyo Night");
        cx.simulate_keystrokes("enter down tab");
        assert!(!dropdown_open(cx));
        assert!(settings_open(cx));
        assert_eq!(theme_name(cx), "Tokyo Night", "Tab doesn't pick");
    }

    #[gpui_kit::test]
    fn picking_the_current_theme_saves_nothing(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        open_theme_dropdown(cx);
        cx.simulate_keystrokes("enter");
        assert!(!dropdown_open(cx));
        assert_eq!(config(cx).theme, None);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("theme ="));
    }

    #[gpui_kit::test]
    fn the_theme_dropdown_shows_the_current_theme(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "theme = \"gruvbox-dark\"\n", cx);
        cx.simulate_keystrokes("ctrl-r");
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        assert!(settings_open(cx));
        assert_eq!(dropdown_value(cx).as_deref(), Some("Gruvbox Dark"));
    }

    #[gpui_kit::test]
    fn the_theme_dropdown_is_disabled_with_a_config_problem(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "log = maybe\n", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        assert!(cx.debug_bounds("settings-problem").is_some());
        click(cx, "settings-theme", 1);
        assert!(!dropdown_open(cx));
        assert_eq!(theme_name(cx), "Tokyo Night");
    }

    #[gpui_kit::test]
    fn ctrl_k_ctrl_t_cycles_the_themes_and_saves_each(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "# mine\n", cx);
        let ids: Vec<_> = crate::theme::ids_and_names();
        // Unset is the default, the first; the last wraps round to it.
        for (id, name) in ids.iter().skip(1).chain(ids.iter().take(1)) {
            cx.simulate_keystrokes("ctrl-k ctrl-t");
            assert_eq!(&theme_name(cx), name);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains("# mine\n"), "{text}");
            assert!(text.contains(&format!("theme = \"{id}\"")), "{text}");
        }
    }

    #[gpui_kit::test]
    fn ctrl_k_ctrl_t_starts_from_the_default_after_an_unknown_theme(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "theme = \"solarized\"\n", cx);
        cx.simulate_keystrokes("ctrl-k ctrl-t");
        assert_eq!(theme_name(cx), crate::theme::ids_and_names()[1].1);
    }

    #[gpui_kit::test]
    fn ctrl_k_ctrl_t_is_refused_with_a_config_problem(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "log = maybe\n", cx);
        cx.simulate_keystrokes("ctrl-k ctrl-t");
        assert_eq!(theme_name(cx), "Tokyo Night");
        assert!(dialog_open(cx), "the config problem is shown");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "log = maybe\n");
    }

    #[gpui_kit::test]
    fn ctrl_k_ctrl_t_works_in_a_dialog(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        cx.simulate_keystrokes("f7");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        cx.simulate_keystrokes("ctrl-k ctrl-t");
        assert_eq!(theme_name(cx), crate::theme::ids_and_names()[1].1);
        assert!(dialog_open(cx), "the prompt stays");
    }

    pub(super) fn open_viewer(cx: &mut VisualTestContext) -> VisualTestContext {
        cx.simulate_keystrokes("end f3"); // "f"
        cx.run_until_parked();
        let window = cx
            .windows()
            .into_iter()
            .find(|w| crate::viewer_view::tests::viewer_in(*w, cx).is_some())
            .expect("a viewer");
        let mut viewer_cx = VisualTestContext::from_window(window, cx);
        viewer_cx.update(|window, _| window.activate_window());
        viewer_cx.run_until_parked();
        viewer_cx
    }

    #[gpui_kit::test]
    fn ctrl_k_ctrl_t_works_in_the_viewer(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        let mut viewer_cx = open_viewer(cx);
        viewer_cx.simulate_keystrokes("ctrl-k ctrl-t");
        viewer_cx.run_until_parked();
        let (id, name) = crate::theme::ids_and_names()[1].clone();
        assert_eq!(theme_name(cx), name);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("theme = \"{id}\"")), "{text}");
    }

    #[gpui_kit::test]
    fn ctrl_k_ctrl_t_in_the_viewer_shows_a_config_problem_there(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "log = maybe\n", cx);
        let mut viewer_cx = open_viewer(cx);
        viewer_cx.simulate_keystrokes("ctrl-k ctrl-t");
        viewer_cx.run_until_parked();
        assert_eq!(theme_name(cx), "Tokyo Night");
        assert!(dialog_open(&mut viewer_cx), "in the viewer");
        assert!(!dialog_open(cx), "not in the main window");
    }

    #[gpui_kit::test]
    fn a_theme_switch_keeps_the_zoom(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        cx.simulate_keystrokes("ctrl-= ctrl-=");
        change_setting(Setting::Theme("classic".into()), cx);
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| f32::from(cx.theme().font_size)), 18.0);
    }
}

mod open_with {
    use super::*;
    use std::sync::{Arc, Mutex};
    use yagni_commander_core::apps::{App, Found};

    /// Apps named `names` (the first the default) that write their name to
    /// `started` in `dir` when started. Returns the files looked up.
    fn use_apps(
        dir: &std::path::Path,
        names: &[&str],
        cx: &mut VisualTestContext,
    ) -> Arc<Mutex<Vec<std::path::PathBuf>>> {
        let out = dir.join("started");
        let apps = names
            .iter()
            .enumerate()
            .map(|(ix, name)| App {
                name: (*name).into(),
                default: ix == 0,
                program: "sh".into(),
                args: vec![
                    "-c".into(),
                    format!(
                        "echo {name} > '{0}.part' && mv '{0}.part' '{0}'",
                        out.display()
                    )
                    .into(),
                ],
                dir: dir.to_path_buf(),
            })
            .collect();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let lookup = crate::file_manager::open_with::lookup_from(apps, seen.clone());
        file_manager(cx).update(cx, |this, _| this.apps_lookup = Some(lookup));
        seen
    }

    fn is_open(cx: &mut VisualTestContext) -> bool {
        file_manager(cx).read_with(cx, |this, _| this.open_with.is_some())
    }

    fn highlight(cx: &mut VisualTestContext) -> usize {
        file_manager(cx).read_with(cx, |this, cx| {
            this.open_with.as_ref().unwrap().popup.read(cx).highlight()
        })
    }

    /// Shift-Enter on the cursor entry and waits for the popup.
    fn open_popup(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("shift-enter");
        wait_until(cx, is_open);
    }

    fn started(dir: &std::path::Path, cx: &mut VisualTestContext) -> String {
        let out = dir.join("started");
        wait_until(cx, |_| out.exists());
        std::fs::read_to_string(out).unwrap().trim().to_owned()
    }

    #[gpui_kit::test]
    fn shift_enter_lists_the_apps_and_enter_starts_the_highlighted_one(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let seen = use_apps(tmp.path(), &["Kate", "Gedit", "Vim"], cx);
        cx.simulate_keystrokes("end");
        open_popup(cx);
        assert_eq!(*seen.lock().unwrap(), [tmp.path().join("f")]);
        let title = bounds(cx, "open-with-title".into()).unwrap();
        let first = bounds(cx, "open-with-row-0".into()).unwrap();
        assert!(
            title.bottom() <= first.origin.y,
            "the title is above the list"
        );
        let popup = bounds(cx, "open-with-popup".into()).unwrap();
        assert_eq!(title.top(), popup.top() + px(1.0), "nothing above the band");
        assert!(bounds(cx, "open-with-row-2".into()).is_some());
        assert_eq!(highlight(cx), 0, "on the default");
        cx.simulate_keystrokes("up down down");
        assert_eq!(highlight(cx), 1, "wraps");
        cx.simulate_keystrokes("enter");
        assert!(!is_open(cx));
        assert_eq!(started(tmp.path(), cx), "Gedit");
    }

    #[gpui_kit::test]
    fn the_mouse_moves_the_highlight(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_apps(tmp.path(), &["Kate", "Gedit", "Vim"], cx);
        cx.simulate_keystrokes("end");
        open_popup(cx);
        hover(cx, "open-with-row-2");
        assert_eq!(highlight(cx), 2);
        cx.simulate_keystrokes("enter");
        assert_eq!(started(tmp.path(), cx), "Vim");
    }

    #[gpui_kit::test]
    fn a_letter_moves_or_starts_at_once_when_unique(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_apps(tmp.path(), &["Kate", "Kwrite", "Vim"], cx);
        cx.simulate_keystrokes("end");
        open_popup(cx);
        cx.simulate_keystrokes("k");
        assert_eq!(highlight(cx), 1, "the next one starting with k");
        cx.simulate_keystrokes("K");
        assert_eq!(highlight(cx), 0, "wraps, ignoring case");
        assert!(is_open(cx));
        cx.simulate_keystrokes("v");
        assert!(!is_open(cx));
        assert_eq!(started(tmp.path(), cx), "Vim");
    }

    #[gpui_kit::test]
    fn a_click_starts_an_app_and_escape_closes(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_apps(tmp.path(), &["Kate", "Vim"], cx);
        cx.simulate_keystrokes("end");
        open_popup(cx);
        cx.simulate_keystrokes("escape");
        assert!(!is_open(cx));
        cx.simulate_keystrokes("up");
        assert_eq!(
            cursor(&commander, Side::Left, cx),
            2,
            "keys reach the panel"
        );
        cx.simulate_keystrokes("down");
        open_popup(cx);
        click(cx, "open-with-row-1", 1);
        assert!(!is_open(cx));
        assert_eq!(started(tmp.path(), cx), "Vim");
    }

    #[gpui_kit::test]
    fn other_keys_are_ignored_while_it_is_open(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_apps(tmp.path(), &["Kate"], cx);
        cx.simulate_keystrokes("end");
        open_popup(cx);
        cx.simulate_keystrokes("tab f7 ctrl-t");
        assert!(is_open(cx));
        assert!(!dialog_open(cx));
        commander.read_with(cx, |c, _| {
            assert_eq!(c.active(), Side::Left);
            assert_eq!(c.tabs(Side::Left).count(), 1);
        });
    }

    #[gpui_kit::test]
    fn it_opens_under_the_cursor_row(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_apps(tmp.path(), &["Kate"], cx);
        cx.simulate_keystrokes("end");
        open_popup(cx);
        let row = bounds(cx, "row-left-3".into()).unwrap();
        let popup = bounds(cx, "open-with-popup".into()).unwrap();
        assert!(
            (popup.origin.y - row.bottom()).abs() <= px(1.0),
            "{popup:?} under {row:?}"
        );
        assert!(popup.origin.x > row.origin.x);
    }

    #[gpui_kit::test]
    fn folders_and_the_parent_entry_do_nothing(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let seen = use_apps(tmp.path(), &["Kate"], cx);
        cx.simulate_keystrokes("shift-enter down shift-enter");
        wait_until(cx, |_| true);
        assert!(seen.lock().unwrap().is_empty());
        assert!(!is_open(cx) && !dialog_open(cx));
    }

    #[gpui_kit::test]
    fn no_app_shows_a_message_naming_the_type(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_apps(tmp.path(), &[], cx);
        cx.simulate_keystrokes("end shift-enter");
        wait_until(cx, dialog_open);
        assert!(!is_open(cx));
        assert_eq!(
            box_text(cx),
            "Open with\nNo application is registered for “f” (text/plain)."
        );
    }

    #[gpui_kit::test]
    fn a_failed_lookup_shows_why(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        file_manager(cx).update(cx, |this, _| {
            this.apps_lookup = Some(Arc::new(|_: &std::path::Path| {
                Err(std::io::Error::other("not a regular file"))
            }))
        });
        cx.simulate_keystrokes("end shift-enter");
        wait_until(cx, dialog_open);
        assert_eq!(box_text(cx), "Cannot open with\nnot a regular file");
    }

    #[gpui_kit::test]
    fn a_late_result_is_dropped_once_the_cursor_moved(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let held = Mutex::new(held);
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        file_manager(cx).update(cx, |this, _| {
            let done = done.clone();
            this.apps_lookup = Some(Arc::new(move |_: &std::path::Path| {
                let _ = held.lock().unwrap().recv();
                done.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(Found {
                    apps: Vec::new(),
                    kind: None,
                })
            }))
        });
        cx.simulate_keystrokes("end shift-enter up");
        release.send(()).unwrap();
        wait_until(cx, |_| done.load(std::sync::atomic::Ordering::SeqCst));
        // One more poll for the result to arrive.
        wait_until(cx, |_| true);
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
        assert!(!is_open(cx) && !dialog_open(cx));
    }

    #[gpui_kit::test]
    fn the_popup_closes_when_the_window_is_deactivated(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        use_apps(tmp.path(), &["Kate"], cx);
        cx.update(|window, _| window.activate_window());
        cx.simulate_keystrokes("end");
        open_popup(cx);
        cx.deactivate_window();
        cx.run_until_parked();
        assert!(!is_open(cx));
    }
}

mod remote_folders {
    use super::*;
    use std::os::unix::ffi::OsStrExt;
    use yagni_commander_core::remote::{self, ON_REMOTE, OPEN_ON_REMOTE};

    /// Every host is this machine, through OpenSSH's `sftp-server` over
    /// pipes (no ssh).
    /// The host `nowhere` fails as ssh does for an unknown name. (One
    /// connector for every test: they run at once, so none may swap it.)
    pub(super) fn use_local_server() {
        fn local(host: &str, _share: bool) -> std::process::Command {
            if host == "nowhere" {
                let mut command = std::process::Command::new("sh");
                command.args([
                    "-c",
                    "echo 'ssh: Could not resolve hostname nowhere' >&2; exit 255",
                ]);
                return command;
            }
            std::process::Command::new(yagni_commander_core::sftp::test_server())
        }
        remote::set_connector(local);
    }

    fn remote_path(dir: &std::path::Path) -> std::path::PathBuf {
        remote::path_of("test-host", dir.as_os_str().as_bytes())
    }

    /// `open_with_target` (the right panel on `a`), with the left panel on
    /// the same folder as a remote one, its cursor on `f`.
    pub(super) fn on_remote(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
        use_local_server();
        let (tmp, commander, cx) = open_with_target(cx);
        let top = remote_path(tmp.path());
        commander.update(cx, |c, cx| {
            c.go_to(top.clone());
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), top);
        cx.simulate_keystrokes("end");
        (tmp, commander, cx)
    }

    fn refusal(cx: &mut VisualTestContext) -> String {
        assert!(dialog_open(cx), "an error box");
        let text = box_text(cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        text
    }

    #[gpui_kit::test]
    fn enter_and_backspace_browse_the_remote_folder(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        assert_eq!(labels(&commander, Side::Left, cx), ["..", "a", "b", "f"]);
        cx.simulate_keystrokes("home down enter");
        cx.run_until_parked();
        assert_eq!(
            path(&commander, Side::Left, cx),
            remote_path(&tmp.path().join("a"))
        );
        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), remote_path(tmp.path()));
    }

    #[gpui_kit::test]
    fn enter_on_a_remote_file_explains_why_nothing_runs(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        std::fs::write(tmp.path().join("run.sh"), "#!/bin/sh\ntouch ran\n").unwrap();
        std::fs::set_permissions(
            tmp.path().join("run.sh"),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        for name in ["f", "run.sh"] {
            let ix = labels(&commander, Side::Left, cx)
                .iter()
                .position(|l| l == name)
                .unwrap();
            commander.update(cx, |c, cx| {
                c.execute(Command::CursorTo(Side::Left, ix));
                cx.notify();
            });
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
            assert_eq!(
                refusal(cx),
                format!("On a remote folder\n{OPEN_ON_REMOTE}"),
                "{name}"
            );
        }
        assert!(!tmp.path().join("ran").exists());
        assert_eq!(path(&commander, Side::Left, cx), remote_path(tmp.path()));
    }

    #[gpui_kit::test]
    fn what_needs_local_files_is_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = on_remote(cx);
        for key in [
            "alt-f5",
            "alt-f6",
            "alt-f9",
            "alt-f7",
            "alt-enter",
            "ctrl-shift-t",
            "shift-enter",
        ] {
            cx.simulate_keystrokes("end");
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            assert_eq!(
                refusal(cx),
                format!("On a remote folder\n{ON_REMOTE}"),
                "{key}"
            );
        }
        assert!(!job_running(cx));
        assert!(tmp.path().join("f").exists());
    }

    #[gpui_kit::test]
    fn f5_downloads_to_the_other_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        cx.simulate_keystrokes("f5");
        cx.run_until_parked();
        assert!(dialog_open(cx), "destination prompt");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error");
        assert_eq!(std::fs::read(tmp.path().join("a/f")).unwrap(), b"new");
        assert!(
            labels(&commander, Side::Right, cx).contains(&"f".to_owned()),
            "reloaded"
        );
    }

    #[gpui_kit::test]
    fn f5_uploads_to_a_remote_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        // The local side copies; the remote one is the destination.
        std::fs::write(tmp.path().join("a/g"), "g").unwrap();
        cx.simulate_keystrokes("tab ctrl-r end f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error");
        assert_eq!(std::fs::read(tmp.path().join("g")).unwrap(), b"g");
        assert!(labels(&commander, Side::Left, cx).contains(&"g".to_owned()));
        assert!(!tmp.path().join("a/sftp:").exists());
    }

    #[gpui_kit::test]
    fn f6_moves_from_a_remote_panel(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = on_remote(cx);
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error");
        assert!(!tmp.path().join("f").exists());
        assert_eq!(std::fs::read(tmp.path().join("a/f")).unwrap(), b"new");
    }

    #[gpui_kit::test]
    fn a_relative_destination_is_inside_the_remote_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = on_remote(cx);
        cx.simulate_keystrokes("f5");
        cx.run_until_parked();
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input("b/copied");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("b/copied")).unwrap(), b"new");
    }

    #[gpui_kit::test]
    fn f8_deletes_permanently_and_says_so(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = on_remote(cx);
        use_fake_trash(cx);
        cx.simulate_keystrokes("f8");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        assert!(cx.debug_bounds("button-Delete").is_some(), "Shift-F8's box");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!tmp.path().join("f").exists());
    }

    fn cursor_label(commander: &Entity<Commander>, cx: &VisualTestContext) -> String {
        commander.read_with(cx, |c, _| {
            c.panel(Side::Left).cursor_entry().unwrap().label.clone()
        })
    }

    #[gpui_kit::test]
    fn f2_and_f7_work_on_the_host_and_put_the_cursor_there(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        cx.simulate_keystrokes("f2");
        cx.run_until_parked();
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input("renamed");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("renamed").exists());
        assert_eq!(cursor_label(&commander, cx), "renamed");
        cx.simulate_keystrokes("f7");
        cx.run_until_parked();
        cx.simulate_input("x/y");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("x/y").is_dir());
        assert_eq!(cursor_label(&commander, cx), "x");
        // A taken name fails once the host says so.
        cx.simulate_keystrokes("f2");
        cx.run_until_parked();
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input("b");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        let text = box_text(cx);
        assert!(
            text.starts_with("Rename failed\n") && text.ends_with(": “b” exists"),
            "{text}"
        );
    }

    #[gpui_kit::test]
    fn a_bad_name_is_refused_in_the_prompt(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = on_remote(cx);
        cx.simulate_keystrokes("f2");
        cx.run_until_parked();
        cx.simulate_keystrokes(FIELD_ALL);
        cx.simulate_input("a/b");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(box_text(cx), "Rename failed\n“a/b” contains “/”");
        assert!(!job_running(cx));
    }

    /// `on_remote` with an editor that exits at once and a temp folder.
    fn editing(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        tempfile::TempDir,
        Entity<Commander>,
        &mut VisualTestContext,
    ) {
        let (tmp, commander, cx) = on_remote(cx);
        set_editor("true", cx);
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("viewer-tmp");
        file_manager(cx).update(cx, |this, _| this.temp_dir = Some(dir));
        (tmp, temp, commander, cx)
    }

    fn edited_copy(cx: &mut VisualTestContext) -> std::path::PathBuf {
        file_manager(cx).read_with(cx, |this, _| this.edited[0].local.clone())
    }

    /// Advances the edit watch until `done`.
    fn watch_until(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) {
        for _ in 0..200 {
            cx.executor()
                .advance_clock(crate::file_manager::remote_edit::EDIT_POLL);
            cx.run_until_parked();
            if done(cx) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("timed out");
    }

    /// Saves `text` into the edited copy, with a later time (so it differs
    /// within the file system's precision).
    fn save(cx: &mut VisualTestContext, text: &str) {
        let local = edited_copy(cx);
        std::fs::write(&local, text).unwrap();
        let file = std::fs::File::options().write(true).open(&local).unwrap();
        let later =
            file.metadata().unwrap().modified().unwrap() + std::time::Duration::from_secs(2);
        file.set_modified(later).unwrap();
    }

    fn remote_text(tmp: &tempfile::TempDir, name: &str) -> String {
        std::fs::read_to_string(tmp.path().join(name)).unwrap_or_default()
    }

    #[gpui_kit::test]
    fn f4_edits_a_copy_and_each_save_is_uploaded(cx: &mut TestAppContext) {
        let (tmp, _temp, _commander, cx) = editing(cx);
        cx.simulate_keystrokes("f4");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error");
        assert_eq!(std::fs::read(edited_copy(cx)).unwrap(), b"new");
        save(cx, "first save");
        watch_until(cx, |_| remote_text(&tmp, "f") == "first save");
        save(cx, "second save");
        watch_until(cx, |_| remote_text(&tmp, "f") == "second save");
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn an_upload_refreshes_the_panels_showing_the_folder(cx: &mut TestAppContext) {
        let (tmp, _temp, commander, cx) = editing(cx);
        cx.simulate_keystrokes("f4");
        wait_until(cx, |cx| !job_running(cx));
        save(cx, "a longer text");
        let f = |cx: &mut VisualTestContext| {
            commander.read_with(cx, |c, _| {
                let entry = c.panel(Side::Left).entries().iter().find(|e| e.name == "f");
                entry.map(|e| (e.size, e.modified)).unwrap()
            })
        };
        watch_until(cx, |cx| f(cx).0 == Some(13));
        let on_host = std::fs::metadata(tmp.path().join("f")).unwrap();
        assert_eq!(f(cx).1, Some(on_host.modified().unwrap()));
    }

    #[gpui_kit::test]
    fn a_remote_file_changed_meanwhile_asks_before_uploading(cx: &mut TestAppContext) {
        let (tmp, _temp, _commander, cx) = editing(cx);
        cx.simulate_keystrokes("f4");
        wait_until(cx, |cx| !job_running(cx));
        std::fs::write(tmp.path().join("f"), "someone else").unwrap();
        // The save comes from the editor: this window is in the background.
        cx.deactivate_window();
        save(cx, "mine");
        watch_until(cx, dialog_open);
        assert!(
            cx.update(|window, _| window.is_window_active()),
            "brought forward"
        );
        assert!(cx.debug_bounds("remote-changed").is_some());
        assert_eq!(remote_text(&tmp, "f"), "someone else");
        cx.simulate_keystrokes("left enter"); // Upload
        watch_until(cx, |_| remote_text(&tmp, "f") == "mine");
    }

    #[gpui_kit::test]
    fn f4_edits_only_plain_files(cx: &mut TestAppContext) {
        let (tmp, _temp, _commander, cx) = editing(cx);
        std::os::unix::fs::symlink("f", tmp.path().join("link")).unwrap();
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        for target in ["link", "a"] {
            cx.simulate_input(target);
            cx.simulate_keystrokes("escape f4");
            cx.run_until_parked();
            assert_eq!(
                box_text(cx),
                "Cannot edit file\nOnly plain files can be edited on a remote folder.",
                "{target}"
            );
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
        }
        assert!(!job_running(cx));
    }

    #[gpui_kit::test]
    fn f4_again_reopens_the_copy_in_use(cx: &mut TestAppContext) {
        let (_tmp, _temp, _commander, cx) = editing(cx);
        cx.simulate_keystrokes("f4");
        wait_until(cx, |cx| !job_running(cx));
        let first = edited_copy(cx);
        save(cx, "unsent");
        cx.simulate_keystrokes("f4");
        cx.run_until_parked();
        assert!(!job_running(cx), "nothing fetched again");
        assert_eq!(edited_copy(cx), first);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "unsent");
        let count = file_manager(cx).read_with(cx, |this, _| this.edited.len());
        assert_eq!(count, 1);
    }

    #[gpui_kit::test]
    fn f5_out_of_an_archive_to_a_remote_panel_is_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = on_remote(cx);
        make_zip(&tmp.path().join("a/pkg.zip"), &[("README", "r")]);
        // The right panel (local `a`) into the zip; the left one is remote.
        cx.simulate_keystrokes("tab ctrl-r end enter end f5");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot copy\nCan't extract to a remote folder"
        );
        assert!(!job_running(cx));
        assert!(!tmp.path().join("README").exists());
    }

    #[gpui_kit::test]
    fn shift_f4_creates_the_remote_file_and_edits_it(cx: &mut TestAppContext) {
        let (tmp, _temp, _commander, cx) = editing(cx);
        cx.simulate_keystrokes("shift-f4");
        cx.run_until_parked();
        cx.simulate_input("notes/new.txt");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| {
            !job_running(cx) && file_manager(cx).read_with(cx, |this, _| !this.edited.is_empty())
        });
        assert!(tmp.path().join("notes/new.txt").is_file());
        save(cx, "hello");
        watch_until(cx, |_| remote_text(&tmp, "notes/new.txt") == "hello");
    }

    #[gpui_kit::test]
    fn f3_downloads_and_opens_a_viewer(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = on_remote(cx);
        let temp = tempfile::tempdir().unwrap();
        file_manager(cx).update(cx, |this, _| {
            this.temp_dir = Some(temp.path().join("viewer-tmp"))
        });
        cx.simulate_keystrokes("f3");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no error");
        assert_eq!(viewers(cx), 1);
    }

    #[gpui_kit::test]
    fn the_tab_says_sftp(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        let name = tmp
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let label = |cx: &mut VisualTestContext| {
            commander.read_with(cx, |c, _| crate::panel_view::tab_label(c.panel(Side::Left)))
        };
        assert_eq!(label(cx), format!("sftp:{name}"));
        commander.update(cx, |c, cx| {
            c.go_to("sftp://test-host/".into());
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(label(cx), "sftp:test-host", "the root: the host");
        let right = commander.read_with(cx, |c, _| {
            crate::panel_view::tab_label(c.panel(Side::Right))
        });
        assert_eq!(right, "a", "a local tab as before");
    }

    #[gpui_kit::test]
    fn the_header_keeps_the_host_in_sight(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        let parts = commander.read_with(cx, |c, _| {
            crate::panel_view::header_parts(c.panel(Side::Left))
        });
        let path = tmp.path().display().to_string();
        assert_eq!(parts, (Some("test-host:".to_owned()), path));
    }

    #[gpui_kit::test]
    fn a_remote_folder_is_neither_watched_nor_saved(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = on_remote(cx);
        let watched = file_manager(cx).read_with(cx, |this, _| this.watched.clone());
        assert!(
            watched.iter().flatten().all(|w| !remote::is_remote(w)),
            "{watched:?}"
        );
        // A restart must not connect: the side's only tab is saved as home.
        let saved = cx.update(|_, cx| cx.global::<AppState>().state.left_tabs.clone());
        let home = commander.read_with(cx, |c, _| c.home().to_path_buf());
        assert_eq!(saved, [home]);
        // With a local tab beside it, that one is kept and comes to the front.
        cx.simulate_keystrokes("ctrl-t");
        cx.run_until_parked();
        commander.update(cx, |c, cx| {
            c.go_to(tmp.path().to_path_buf());
            cx.notify();
        });
        cx.run_until_parked();
        let state = cx.update(|_, cx| cx.global::<AppState>().state.clone());
        assert_eq!(state.left_tabs, [tmp.path().to_path_buf()]);
        assert_eq!(state.left_tab, 0);
    }

    #[gpui_kit::test]
    fn an_unreachable_host_shows_ssh_s_reason(cx: &mut TestAppContext) {
        use_local_server();
        let (_tmp, commander, cx) = open(cx);
        commander.update(cx, |c, cx| {
            c.go_to("sftp://nowhere/".into());
            cx.notify();
        });
        cx.run_until_parked();
        let error = commander.read_with(cx, |c, _| c.error().map(str::to_owned));
        assert!(
            error
                .as_deref()
                .is_some_and(|e| e.contains("Could not resolve hostname")),
            "{error:?}"
        );
        let error = error.unwrap();
        // A click on it copies it.
        let at = cx.debug_bounds("status-error").expect("drawn").center();
        cx.simulate_click(at, gpui_kit::Modifiers::none());
        assert_eq!(clipboard_text(cx).as_deref(), Some(error.as_str()));
    }
}

mod command_palette {
    use super::tab_order::{assert_focus, assert_order};
    use super::*;

    fn palette(cx: &mut VisualTestContext) -> Entity<crate::command_palette::Palette> {
        let view = file_manager(cx).read_with(cx, |this, _| this.palette.clone());
        view.expect("the palette is open")
    }

    fn texts(cx: &mut VisualTestContext) -> Vec<String> {
        palette(cx).read_with(cx, |p, _| p.texts().into_iter().map(Into::into).collect())
    }

    fn key_of(cx: &mut VisualTestContext, text: &str) -> Option<String> {
        palette(cx).read_with(cx, |p, _| {
            let ix = p.texts().iter().position(|t| *t == text);
            let ix = ix.unwrap_or_else(|| panic!("{text} not listed"));
            p.keys()[ix].map(Into::into)
        })
    }

    fn panels_focused(cx: &mut VisualTestContext) -> bool {
        file_manager(cx).update_in(cx, |this, window, _| this.focus.is_focused(window))
    }

    fn open_palette(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("ctrl-shift-p");
        cx.run_until_parked();
        assert!(dialog_open(cx));
    }

    #[gpui_kit::test]
    fn ctrl_shift_p_lists_every_command_with_its_key(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        open_palette(cx);
        let texts = texts(cx);
        assert_eq!(texts[0], "Files: View", "menu order");
        assert_eq!(texts.last().unwrap(), "Theme: Next theme", "its own last");
        assert!(
            !texts.iter().any(|t| t.contains("Command palette")),
            "not itself"
        );
        assert!(cx.debug_bounds("palette-row-0").is_some(), "drawn");
        assert_eq!(key_of(cx, "Files: View").as_deref(), Some("F3"));
        assert_eq!(
            key_of(cx, "Mark: Select group...").as_deref(),
            Some("Num +")
        );
        assert_eq!(
            key_of(cx, "Theme: Next theme").as_deref(),
            Some("Ctrl+K Ctrl+T")
        );
        assert_eq!(key_of(cx, "Files: Compare by content"), None, "unbound");
        // The key each platform's menu shows: on macOS the first binding
        // (the Cmd twin, Finder's delete keys), on Linux the last.
        let (trash, copy, quit) = if cfg!(target_os = "macos") {
            ("⌘⌫", "⌘C", "⌘Q")
        } else {
            ("F8", "Ctrl+C", "Alt+F4")
        };
        assert_eq!(key_of(cx, "Files: Move to trash").as_deref(), Some(trash));
        assert_eq!(key_of(cx, "Files: Copy files").as_deref(), Some(copy));
        assert_eq!(key_of(cx, "Files: Quit").as_deref(), Some(quit));
    }

    #[gpui_kit::test]
    fn typing_filters_and_enter_runs_the_command(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        activate(cx);
        open_palette(cx);
        cx.simulate_input("hidden");
        cx.run_until_parked();
        assert_eq!(texts(cx)[0], "Show: Hidden files", "the best match first");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(commander.read_with(cx, |c, _| c.shows_hidden()));
        assert!(panels_focused(cx), "the panels have the keys again");
        let palette = file_manager(cx).read_with(cx, |this, _| this.palette.is_some());
        assert!(!palette);
    }

    #[gpui_kit::test]
    fn a_command_that_opens_a_dialog_opens_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        activate(cx);
        open_palette(cx);
        cx.simulate_input("new folder");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(dialog_open(cx), "F7's prompt");
        cx.simulate_input("made");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(tmp.path().join("made").is_dir());
    }

    #[gpui_kit::test]
    fn next_theme_runs_from_the_palette(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        open_palette(cx);
        cx.simulate_input("next theme");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let (id, name) = crate::theme::ids_and_names()[1].clone();
        assert_eq!(cx.update(|_, cx| Theme::get(cx).name.clone()), name);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("theme = \"{id}\"")), "{text}");
    }

    fn run(cx: &mut VisualTestContext, typed: &str, expected: &str) {
        open_palette(cx);
        cx.simulate_input(typed);
        cx.run_until_parked();
        assert_eq!(texts(cx)[0], expected);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_hotlist_popups_rows_run_from_the_palette(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = super::hotlist::use_hotlist(&tmp, &cfg, &[], cx);
        activate(cx);
        run(cx, "hotlist add", "Hotlist: Add current folder");
        assert!(dialog_open(cx), "the name prompt");
        cx.simulate_input("Here");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let saved = super::hotlist::saved_hotlist(&file);
        assert_eq!(saved.last().unwrap().name, "Here");
        run(cx, "hotlist conf", "Hotlist: Configure...");
        assert!(cx.debug_bounds("button-Add current folder").is_some());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn configure_user_commands_runs_from_the_palette(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        run(cx, "user conf", "User commands: Configure...");
        assert!(dialog_open(cx));
        assert!(
            cx.debug_bounds("button-New").is_some(),
            "the commands' dialog"
        );
    }

    #[gpui_kit::test]
    fn edit_ssh_config_runs_from_the_palette(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let home = tempfile::tempdir().unwrap();
        let ssh_home = home.path().to_path_buf();
        file_manager(cx).update(cx, |this, _| this.ssh_home = Some(ssh_home));
        let out = tempfile::tempdir().unwrap();
        let editor = out.path().join("editor");
        let got = out.path().join("got");
        recording_script(&editor, &got);
        set_editor(&editor.display().to_string(), cx);
        run(cx, "ssh", "SFTP: Edit ~/.ssh/config");
        assert!(!dialog_open(cx));
        for _ in 0..200 {
            if got.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let config = home.path().join(".ssh/config");
        assert_eq!(
            std::fs::read_to_string(&got).unwrap().trim(),
            config.display().to_string()
        );
    }

    #[gpui_kit::test]
    fn escape_runs_nothing_and_no_match_keeps_it_open(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        activate(cx);
        open_palette(cx);
        cx.simulate_input("zzzz");
        cx.run_until_parked();
        assert!(texts(cx).is_empty());
        assert!(cx.debug_bounds("palette-empty").is_some());
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(dialog_open(cx), "nothing to run");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(panels_focused(cx));
        assert_eq!(cursor(&commander, Side::Left, cx), 0);
        assert!(!commander.read_with(cx, |c, _| c.shows_hidden()));
    }

    #[gpui_kit::test]
    fn arrows_and_page_keys_move_and_a_double_click_runs(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = open(cx);
        open_palette(cx);
        let chosen = |cx: &mut VisualTestContext| {
            palette(cx).read_with(cx, |p, _| p.chosen().map(|a| a.name()))
        };
        assert_eq!(chosen(cx), Some("yagni_commander::View"));
        cx.simulate_keystrokes("down down");
        assert_eq!(chosen(cx), Some("yagni_commander::OpenWith"));
        cx.simulate_keystrokes("up");
        assert_eq!(chosen(cx), Some("yagni_commander::Edit"));
        cx.simulate_keystrokes("pagedown");
        assert_eq!(
            palette(cx).read_with(cx, |p, _| p.cursor()),
            1 + 14,
            "a page less a row"
        );
        cx.simulate_keystrokes("pageup pageup");
        assert_eq!(
            chosen(cx),
            Some("yagni_commander::View"),
            "stops at the top"
        );
        // A click picks a row, a double click runs it.
        cx.simulate_input("hidden");
        cx.run_until_parked();
        let row = cx.debug_bounds("palette-row-0").unwrap().center();
        for count in [1, 2] {
            cx.simulate_event(gpui_kit::MouseDownEvent {
                position: row,
                button: gpui_kit::MouseButton::Left,
                modifiers: gpui_kit::Modifiers::none(),
                click_count: count,
                first_mouse: false,
            });
            cx.simulate_event(gpui_kit::MouseUpEvent {
                position: row,
                button: gpui_kit::MouseButton::Left,
                modifiers: gpui_kit::Modifiers::none(),
                click_count: count,
            });
        }
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(commander.read_with(cx, |c, _| c.shows_hidden()));
    }

    #[gpui_kit::test]
    fn the_list_scrolls_and_stays_inside_a_short_window(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        open_palette(cx);
        let last = texts(cx).len() - 1;
        let last_row = format!("palette-row-{last}");
        assert_scrollbar_at_edge(cx, "palette-row-0", "palette-rows", "palette-list");
        assert!(!shown_in(cx, &last_row, "palette-rows"));
        cx.simulate_keystrokes("pagedown pagedown pagedown pagedown pagedown pagedown");
        assert!(
            shown_in(cx, &last_row, "palette-rows"),
            "the highlight in view"
        );
        cx.simulate_resize(gpui_kit::size(px(900.0), px(400.0)));
        cx.simulate_keystrokes("up");
        assert!(shown_in(
            cx,
            &format!("palette-row-{}", last - 1),
            "palette-rows"
        ));
        assert!(inside_window(cx, "palette-list"));
    }

    #[gpui_kit::test]
    fn the_field_is_the_only_tab_stop(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        open_palette(cx);
        assert_focus(cx, "Input", &[]);
        assert_order(cx, "tab", &["Input", "Input"], &[]);
        assert_order(cx, "shift-tab", &["Input", "Input"], &[]);
    }
}

mod connect {
    use super::*;
    use crate::connect_dialog::Row;

    /// `open`, with `~/.ssh/config` in a temporary home naming `web` and
    /// `db`, and every host served by a local `sftp-server`.
    fn with_hosts(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        tempfile::TempDir,
        Entity<Commander>,
        &mut VisualTestContext,
    ) {
        super::remote_folders::use_local_server();
        let (tmp, commander, cx) = open(cx);
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join(".ssh")).unwrap();
        std::fs::write(
            home.path().join(".ssh/config"),
            "Host web\n  HostName 10.0.0.5\n  User deploy\nHost db\n  HostName db.lan\n",
        )
        .unwrap();
        let ssh_home = home.path().to_path_buf();
        file_manager(cx).update(cx, |this, _| this.ssh_home = Some(ssh_home));
        (tmp, home, commander, cx)
    }

    fn rows(cx: &mut VisualTestContext) -> Vec<Row> {
        let view = file_manager(cx).read_with(cx, |this, _| this.connect_dialog.clone());
        view.expect("the dialog is open")
            .read_with(cx, |v, _| v.rows().to_vec())
    }

    fn target(cx: &mut VisualTestContext) -> Option<String> {
        let view = file_manager(cx).read_with(cx, |this, _| this.connect_dialog.clone());
        view.unwrap().read_with(cx, |v, _| v.target())
    }

    fn login_folder(host: &str) -> std::path::PathBuf {
        use std::os::unix::ffi::OsStrExt;
        let here = std::env::current_dir().unwrap();
        yagni_commander_core::remote::path_of(host, here.as_os_str().as_bytes())
    }

    fn left_tabs(
        commander: &Entity<Commander>,
        cx: &mut VisualTestContext,
    ) -> Vec<std::path::PathBuf> {
        commander.read_with(cx, |c, _| {
            let tabs = c.tabs(Side::Left).iter();
            tabs.map(|p| p.path().to_path_buf()).collect()
        })
    }

    #[gpui_kit::test]
    fn ctrl_f_opens_a_new_tab_also_on_a_host_already_open(cx: &mut TestAppContext) {
        let (tmp, _home, commander, cx) = with_hosts(cx);
        for _ in 0..2 {
            cx.simulate_keystrokes("ctrl-f");
            cx.run_until_parked();
            cx.simulate_input("db");
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
        }
        let db = login_folder("db");
        assert_eq!(
            left_tabs(&commander, cx),
            [tmp.path().to_path_buf(), db.clone(), db]
        );
    }

    #[gpui_kit::test]
    fn ctrl_d_changes_the_current_tab_to_a_host_and_back(cx: &mut TestAppContext) {
        let (tmp, _home, commander, cx) = with_hosts(cx);
        let cfg = tempfile::tempdir().unwrap();
        let host = format!("sftp://db{}", tmp.path().display());
        super::hotlist::use_hotlist(&tmp, &cfg, &[("&Host", &host)], cx);
        cx.simulate_keystrokes("ctrl-d h");
        cx.run_until_parked();
        assert_eq!(left_tabs(&commander, cx), [std::path::PathBuf::from(&host)]);
        cx.simulate_keystrokes("ctrl-d b");
        cx.run_until_parked();
        assert_eq!(left_tabs(&commander, cx), [tmp.path().join("b")]);
        // A tab already on that host is left alone.
        cx.simulate_keystrokes("ctrl-d h");
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-t ctrl-d a");
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-d h");
        cx.run_until_parked();
        let host = std::path::PathBuf::from(&host);
        assert_eq!(left_tabs(&commander, cx), [host.clone(), host]);
        let front = commander.read_with(cx, |c, _| c.tabs(Side::Left).index());
        assert_eq!(front, 1, "still the tab the key was pressed in");
    }

    #[gpui_kit::test]
    fn ctrl_f_lists_the_hosts_and_enter_opens_the_first(cx: &mut TestAppContext) {
        let (tmp, _home, commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        assert_eq!(rows(cx), [Row::Host(0), Row::Host(1)]);
        assert!(cx.debug_bounds("connect-row-1").is_some(), "drawn");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(
            path(&commander, Side::Left, cx),
            login_folder("db"),
            "by name"
        );
        // In a tab of its own: the local folder stays in the first.
        let tabs: Vec<_> = commander.read_with(cx, |c, _| {
            c.tabs(Side::Left)
                .iter()
                .map(|p| p.path().to_path_buf())
                .collect()
        });
        assert_eq!(tabs, [tmp.path().to_path_buf(), login_folder("db")]);
    }

    #[gpui_kit::test]
    fn many_hosts_scroll_with_a_scrollbar(cx: &mut TestAppContext) {
        let (_tmp, home, _commander, cx) = with_hosts(cx);
        let hosts: String = (10..50).map(|n| format!("Host h{n}\n")).collect();
        std::fs::write(home.path().join(".ssh/config"), hosts).unwrap();
        cx.simulate_keystrokes("ctrl-f");
        assert_scrollbar_at_edge(cx, "connect-row-0", "connect-rows", "connect-list");
        assert!(!shown_in(cx, "connect-row-39", "connect-rows"));
        for _ in 0..39 {
            cx.simulate_keystrokes("down");
        }
        assert!(shown_in(cx, "connect-row-39", "connect-rows"));
        // In a short window the list gives way, not the dialog around it.
        cx.simulate_resize(gpui_kit::size(px(900.0), px(400.0)));
        cx.simulate_keystrokes("up");
        assert!(shown_in(cx, "connect-row-38", "connect-rows"));
        let list = bounds(cx, "connect-list".into()).unwrap();
        let button = bounds(cx, "button-Connect".into()).unwrap();
        assert!(list.bottom() < button.top(), "{list:?} over {button:?}");
        assert!(inside_window(cx, "button-Connect"));
    }

    #[gpui_kit::test]
    fn typing_filters_and_arrows_move_while_the_field_has_focus(cx: &mut TestAppContext) {
        let (_tmp, _home, commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_input("lan");
        cx.run_until_parked();
        assert_eq!(rows(cx), [Row::Host(0), Row::Typed("lan".into())]);
        cx.simulate_keystrokes("down");
        assert_eq!(target(cx).as_deref(), Some("lan"));
        cx.simulate_keystrokes("down");
        assert_eq!(target(cx).as_deref(), Some("lan"), "stops at the end");
        cx.simulate_keystrokes("up");
        assert_eq!(target(cx).as_deref(), Some("db"));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), login_folder("db"));
    }

    #[gpui_kit::test]
    fn page_keys_move_in_the_list_and_home_end_stay_in_the_field(cx: &mut TestAppContext) {
        let (_tmp, home, _commander, cx) = with_hosts(cx);
        let config: String = (0..25).map(|i| format!("Host h{i:02}\n")).collect();
        std::fs::write(home.path().join(".ssh/config"), config).unwrap();
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_keystrokes("pagedown");
        assert_eq!(target(cx).as_deref(), Some("h14"));
        cx.simulate_keystrokes("pagedown pagedown");
        assert_eq!(target(cx).as_deref(), Some("h24"), "stops at the end");
        cx.simulate_keystrokes("pageup");
        assert_eq!(target(cx).as_deref(), Some("h10"));
        cx.simulate_keystrokes("pageup pageup");
        assert_eq!(target(cx).as_deref(), Some("h00"));
        // Home moves the caret: "h" typed there goes before the "1".
        cx.simulate_input("1");
        cx.simulate_keystrokes("home");
        cx.simulate_input("h");
        cx.run_until_parked();
        // "h1" matches h10 to h19, then the typed text itself ("1h",
        // had Home not moved the caret, would match nothing).
        assert_eq!(rows(cx).len(), 11);
    }

    #[gpui_kit::test]
    fn a_typed_host_not_in_the_config(cx: &mut TestAppContext) {
        let (_tmp, _home, commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_input("me@other");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(path(&commander, Side::Left, cx), login_folder("me@other"));
    }

    #[gpui_kit::test]
    fn a_typed_text_that_is_no_host_name_is_refused(cx: &mut TestAppContext) {
        let (tmp, _home, commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_input("-oProxyCommand=x");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot connect\n“-oProxyCommand=x” is not a host name."
        );
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    }

    #[gpui_kit::test]
    fn escape_closes_and_a_double_click_connects(cx: &mut TestAppContext) {
        let (tmp, _home, commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        let row = cx.debug_bounds("connect-row-1").unwrap().center();
        cx.simulate_click(row, gpui_kit::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(target(cx).as_deref(), Some("web"), "a click selects");
        cx.simulate_event(gpui_kit::MouseDownEvent {
            position: row,
            button: gpui_kit::MouseButton::Left,
            modifiers: gpui_kit::Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        cx.simulate_event(gpui_kit::MouseUpEvent {
            position: row,
            button: gpui_kit::MouseButton::Left,
            modifiers: gpui_kit::Modifiers::none(),
            click_count: 2,
        });
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), login_folder("web"));
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let at = cx.debug_bounds(selector).expect("drawn").center();
        cx.simulate_click(at, gpui_kit::Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn edit_opens_the_config_in_the_editor_and_makes_it_if_missing(cx: &mut TestAppContext) {
        let (_tmp, home, _commander, cx) = with_hosts(cx);
        let ssh = home.path().join(".ssh");
        std::fs::remove_dir_all(&ssh).unwrap();
        let out = tempfile::tempdir().unwrap();
        let editor = out.path().join("editor");
        let got = out.path().join("got");
        recording_script(&editor, &got);
        set_editor(&editor.display().to_string(), cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        // Apart at the left, and not the default: Enter still connects.
        let edit = cx.debug_bounds("button-Edit ~/.ssh/config").unwrap();
        let cancel = cx.debug_bounds("button-Cancel").unwrap();
        assert!(
            cancel.left() - edit.right() > gpui_kit::px(40.0),
            "{edit:?} {cancel:?}"
        );
        click(cx, "button-Edit ~/.ssh/config");
        assert!(!dialog_open(cx));
        let config = ssh.join("config");
        for _ in 0..200 {
            if got.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            std::fs::read_to_string(&got).unwrap().trim(),
            config.display().to_string()
        );
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&config).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[gpui_kit::test]
    fn alt_e_edits_the_config_from_the_field(cx: &mut TestAppContext) {
        let (_tmp, home, _commander, cx) = with_hosts(cx);
        let out = tempfile::tempdir().unwrap();
        let editor = out.path().join("editor");
        let got = out.path().join("got");
        recording_script(&editor, &got);
        set_editor(&editor.display().to_string(), cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_input("bo");
        cx.simulate_keystrokes("alt-e");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        for _ in 0..200 {
            if got.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let config = home.path().join(".ssh/config");
        assert_eq!(
            std::fs::read_to_string(&got).unwrap().trim(),
            config.display().to_string()
        );
    }

    #[gpui_kit::test]
    fn edit_without_an_editor_says_so(cx: &mut TestAppContext) {
        let (_tmp, _home, _commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        click(cx, "button-Edit ~/.ssh/config");
        assert_eq!(
            box_text(cx),
            "Cannot open editor\nNo editor configured: set `editor` in config.toml."
        );
    }

    /// The button with the focus ring, or `None` (the field has focus).
    fn ring_on(cx: &mut VisualTestContext) -> Option<&'static str> {
        let ring = cx.debug_bounds("focus-ring-button")?;
        [
            ("Edit ~/.ssh/config", "button-Edit ~/.ssh/config"),
            ("Cancel", "button-Cancel"),
            ("Connect", "button-Connect"),
        ]
        .into_iter()
        .find(|(_, selector)| {
            cx.debug_bounds(selector)
                .is_some_and(|bounds| bounds.contains(&ring.center()))
        })
        .map(|(name, _)| name)
    }

    #[gpui_kit::test]
    fn tab_goes_through_the_field_and_every_button(cx: &mut TestAppContext) {
        let (_tmp, _home, commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        let mut seen = vec![ring_on(cx)];
        for _ in 0..4 {
            cx.simulate_keystrokes("tab");
            cx.run_until_parked();
            seen.push(ring_on(cx));
        }
        assert_eq!(
            seen,
            [
                None,
                Some("Edit ~/.ssh/config"),
                Some("Cancel"),
                Some("Connect"),
                None
            ]
        );
        let mut back = Vec::new();
        for _ in 0..4 {
            cx.simulate_keystrokes("shift-tab");
            cx.run_until_parked();
            back.push(ring_on(cx));
        }
        assert_eq!(
            back,
            [
                Some("Connect"),
                Some("Cancel"),
                Some("Edit ~/.ssh/config"),
                None
            ]
        );
        // Back in the field, Enter connects to the highlighted host.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(path(&commander, Side::Left, cx), login_folder("db"));
    }

    #[gpui_kit::test]
    fn the_default_button_is_highlighted_again_after_leaving_the_row(cx: &mut TestAppContext) {
        let (_tmp, _home, _commander, cx) = with_hosts(cx);
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        cx.simulate_keystrokes("tab shift-tab"); // Edit, then the field
        cx.run_until_parked();
        assert_eq!(ring_on(cx), None);
        cx.simulate_keystrokes("shift-tab"); // into the row at its last
        cx.run_until_parked();
        assert_eq!(
            ring_on(cx),
            Some("Connect"),
            "not Edit, left selected before"
        );
    }

    #[gpui_kit::test]
    fn no_config_says_what_to_type(cx: &mut TestAppContext) {
        let (_tmp, home, _commander, cx) = with_hosts(cx);
        std::fs::remove_file(home.path().join(".ssh/config")).unwrap();
        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        assert!(rows(cx).is_empty());
        assert!(cx.debug_bounds("connect-empty").is_some());
    }
}

mod ssh_questions {
    use super::*;
    use std::sync::mpsc;
    use yagni_commander_core::askpass::{Kind, Question};

    /// `open`, with the file manager taking questions from the returned
    /// sender.
    fn asking(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        mpsc::Sender<Question>,
        &mut VisualTestContext,
    ) {
        let (tmp, _commander, cx) = open(cx);
        let (send, questions) = mpsc::channel();
        file_manager(cx).update_in(cx, |this, window, cx| this.ask_from(questions, window, cx));
        (tmp, send, cx)
    }

    fn arrive(cx: &mut VisualTestContext) {
        cx.executor()
            .advance_clock(crate::file_manager::commands::OPENER_POLL * 2);
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_password_is_typed_masked_and_sent_once(cx: &mut TestAppContext) {
        let (_tmp, send, cx) = asking(cx);
        let (question, answer) = Question::new("me@box's password: ", Kind::Secret);
        send.send(question).unwrap();
        arrive(cx);
        assert!(dialog_open(cx));
        assert!(cx.debug_bounds("ssh-question").is_some());
        cx.simulate_input("hunter2");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(answer.try_recv().unwrap().as_deref(), Some("hunter2"));
        assert!(answer.try_recv().is_err(), "answered once");
    }

    #[gpui_kit::test]
    fn escape_cancels_a_password(cx: &mut TestAppContext) {
        let (_tmp, send, cx) = asking(cx);
        let (question, answer) = Question::new("Passphrase: ", Kind::Secret);
        send.send(question).unwrap();
        arrive(cx);
        cx.simulate_input("x");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(answer.try_recv().unwrap(), None);
    }

    #[gpui_kit::test]
    fn a_host_key_defaults_to_no(cx: &mut TestAppContext) {
        let (_tmp, send, cx) = asking(cx);
        let prompt = "The authenticity of host 'box' can't be established.\nContinue (yes/no)? ";
        let (question, answer) = Question::new(prompt, Kind::Confirm);
        send.send(question).unwrap();
        arrive(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(answer.try_recv().unwrap(), None);

        let (question, answer) = Question::new(prompt, Kind::Confirm);
        send.send(question).unwrap();
        arrive(cx);
        cx.simulate_keystrokes("left enter");
        cx.run_until_parked();
        assert_eq!(answer.try_recv().unwrap().as_deref(), Some("yes"));
    }

    #[gpui_kit::test]
    fn alt_y_answers_yes_to_a_host_key(cx: &mut TestAppContext) {
        let (_tmp, send, cx) = asking(cx);
        let (question, answer) = Question::new("Continue (yes/no)? ", Kind::Confirm);
        send.send(question).unwrap();
        arrive(cx);
        // No has no letter: it is the default, and Escape's answer.
        cx.simulate_keystrokes("alt-n");
        cx.run_until_parked();
        assert!(dialog_open(cx), "Alt-N does nothing");
        cx.simulate_keystrokes("alt-y");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(answer.try_recv().unwrap().as_deref(), Some("yes"));
    }

    #[gpui_kit::test]
    fn a_job_keeps_its_dialogs_behind_an_open_question(cx: &mut TestAppContext) {
        let (tmp, send, cx) = asking(cx);
        super::use_fake_trash(cx);
        std::fs::write(tmp.path().join("hold"), "").unwrap();
        cx.simulate_keystrokes("end f8 enter"); // trash `f`, held
        cx.run_until_parked();
        assert!(job_running(cx));
        let (question, answer) = Question::new("password: ", Kind::Secret);
        send.send(question).unwrap();
        arrive(cx);
        assert!(cx.debug_bounds("ssh-question").is_some());
        // Long past the progress dialog's delay, and the job ends meanwhile.
        std::fs::remove_file(tmp.path().join("hold")).unwrap();
        for _ in 0..20 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(100));
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            !super::progress_open(cx),
            "no progress dialog over the question"
        );
        assert!(job_running(cx), "its end waits for the answer");
        assert!(cx.debug_bounds("ssh-question").is_some(), "still on top");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(answer.try_recv().unwrap(), None);
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "nothing left open");
        assert!(!tmp.path().join("f").exists());
    }

    #[gpui_kit::test]
    fn a_question_closed_any_way_stops_counting(cx: &mut TestAppContext) {
        let (_tmp, send, cx) = asking(cx);
        let (question, answer) = Question::new("password: ", Kind::Secret);
        send.send(question).unwrap();
        arrive(cx);
        let open = |cx: &mut VisualTestContext| {
            file_manager(cx).read_with(cx, |this, _| this.asking.get())
        };
        assert_eq!(open(cx), 1);
        // Closed by something other than its own buttons.
        cx.update(|window, cx| {
            use gpui_kit::component::WindowExt;
            window.close_dialog(cx)
        });
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(open(cx), 0, "no job held forever");
        assert_eq!(answer.try_recv().ok(), None, "never answered, dropped");
    }

    #[gpui_kit::test]
    fn a_question_brings_the_window_forward(cx: &mut TestAppContext) {
        let (_tmp, send, cx) = asking(cx);
        cx.deactivate_window();
        cx.run_until_parked();
        assert!(!cx.update(|window, _| window.is_window_active()));
        let (question, _answer) = Question::new("password: ", Kind::Secret);
        send.send(question).unwrap();
        arrive(cx);
        assert!(cx.update(|window, _| window.is_window_active()));
    }

    #[gpui_kit::test]
    fn focus_returns_to_the_panels(cx: &mut TestAppContext) {
        let (_tmp, send, cx) = asking(cx);
        let (question, _answer) = Question::new("password: ", Kind::Secret);
        send.send(question).unwrap();
        arrive(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let focused =
            file_manager(cx).update_in(cx, |this, window, _| this.focus.is_focused(window));
        assert!(focused);
    }
}

/// Tab and Shift-Tab in every dialog: in reading order (top to bottom, left
/// to right), the buttons last, Tab into the buttons on the first and
/// Shift-Tab on the last, disabled buttons skipped, round at the ends, and
/// never out of the dialog on top.
pub(crate) mod tab_order {
    use super::*;
    use gpui_kit::FocusHandle;

    /// What has keyboard focus: `button:<label>` for a button row (its
    /// focus ring inside that button; `labels` are the candidates), a name
    /// from `named`, else the innermost key context of the focused element.
    fn focus_name(
        cx: &mut VisualTestContext,
        labels: &[&str],
        named: &[(&'static str, FocusHandle)],
    ) -> String {
        cx.run_until_parked();
        let (focused, context) = cx.update(|window, cx| {
            let context = window.context_stack().last().map(|c| format!("{c:?}"));
            (window.focused(cx), context.unwrap_or_default())
        });
        if let Some(focused) = &focused
            && let Some((name, _)) = named.iter().find(|(_, handle)| handle == focused)
        {
            return (*name).to_owned();
        }
        if context == "ButtonRow" {
            let Some(ring) = cx.debug_bounds("focus-ring-button") else {
                return "button:none".into();
            };
            for label in labels {
                let selector = format!("button-{label}").leak();
                if cx
                    .debug_bounds(selector)
                    .is_some_and(|button| button.contains(&ring.center()))
                {
                    return format!("button:{label}");
                }
            }
            return "button:?".into();
        }
        context
    }

    /// Presses `key` once per entry of `expected`; what has focus after
    /// each press must be that entry.
    pub(crate) fn assert_order(
        cx: &mut VisualTestContext,
        key: &str,
        expected: &[&str],
        named: &[(&'static str, FocusHandle)],
    ) {
        let labels: Vec<&str> = expected
            .iter()
            .filter_map(|e| e.strip_prefix("button:"))
            .collect();
        let mut seen = Vec::new();
        for _ in expected {
            cx.simulate_keystrokes(key);
            seen.push(focus_name(cx, &labels, named));
        }
        assert_eq!(seen, expected, "{key}");
    }

    pub(crate) fn assert_focus(
        cx: &mut VisualTestContext,
        expected: &str,
        named: &[(&'static str, FocusHandle)],
    ) {
        let labels: Vec<&str> = expected.strip_prefix("button:").into_iter().collect();
        assert_eq!(focus_name(cx, &labels, named), expected);
    }

    #[gpui_kit::test]
    fn a_prompt_goes_field_cancel_ok(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("f7");
        assert_focus(cx, "Input", &[]);
        assert_order(
            cx,
            "tab",
            &["button:Cancel", "button:OK", "Input", "button:Cancel"],
            &[],
        );
        // No close button (x) in between: it was a tab stop after the buttons.
        assert_order(
            cx,
            "shift-tab",
            &["Input", "button:OK", "button:Cancel", "Input"],
            &[],
        );
    }

    #[gpui_kit::test]
    fn a_confirmation_goes_round_its_buttons(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("end f8");
        assert_focus(cx, "button:Move to trash", &[]);
        let order = ["button:Cancel", "button:Move to trash", "button:Cancel"];
        assert_order(cx, "tab", &order, &[]);
        assert_order(
            cx,
            "shift-tab",
            &["button:Move to trash", "button:Cancel"],
            &[],
        );
    }

    #[gpui_kit::test]
    fn the_user_commands_dialog_reaches_every_button(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "[[commands]]\ncommand = \"x\"\n", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-s up enter");
        cx.run_until_parked();
        let named = file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist_dialog.as_ref().unwrap().read(cx).tab_stops(cx)
        });
        assert_focus(cx, "list", &named);
        // A picked row opens the fields; before that Tab skips them.
        cx.simulate_keystrokes("down");
        let order = [
            "name",
            "path",
            "button:Help",
            "button:New",
            "button:Remove",
            "button:Move up",
            "button:Move down",
            "button:Cancel",
            "button:OK",
            "list",
        ];
        assert_order(cx, "tab", &order, &named);
        let mut back: Vec<&str> = order.into_iter().rev().skip(1).collect();
        back.push("list");
        assert_order(cx, "shift-tab", &back, &named);
    }

    #[gpui_kit::test]
    fn the_command_help_box_goes_round_its_two_buttons(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-s enter");
        cx.run_until_parked();
        click(cx, "button-Help", 1);
        assert_focus(cx, "button:Close", &[]);
        let order = [
            "button:Current values",
            "button:Close",
            "button:Current values",
        ];
        assert_order(cx, "tab", &order, &[]);
        assert_order(
            cx,
            "shift-tab",
            &["button:Close", "button:Current values"],
            &[],
        );
        cx.simulate_keystrokes("enter");
        assert_focus(cx, "button:Close", &[]);
        assert_order(cx, "tab", &["button:Close"], &[]);
        assert_order(cx, "shift-tab", &["button:Close"], &[]);
    }

    #[gpui_kit::test]
    fn an_empty_commands_dialog_skips_its_disabled_fields(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-s enter");
        cx.run_until_parked();
        let named = file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist_dialog.as_ref().unwrap().read(cx).tab_stops(cx)
        });
        assert_focus(cx, "list", &named);
        let order = [
            "button:Help",
            "button:New",
            "button:Remove",
            "button:Move up",
            "button:Move down",
            "button:Cancel",
            "button:OK",
            "list",
        ];
        assert_order(cx, "tab", &order, &named);
    }

    #[gpui_kit::test]
    fn the_changed_elsewhere_box_goes_round_its_buttons(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        activate(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_config(cfg.path(), "", cx);
        cx.simulate_keystrokes("ctrl-d up enter");
        cx.run_until_parked();
        let other = yagni_commander_core::config::HotlistEntry {
            name: "x".into(),
            path: tmp.path().display().to_string(),
        };
        yagni_commander_core::config::save_hotlist(&file, &[other]).unwrap();
        cx.simulate_keystrokes("enter");
        assert_focus(cx, "button:Cancel", &[]);
        let order = ["button:Replace", "button:Cancel", "button:Replace"];
        assert_order(cx, "tab", &order, &[]);
        assert_order(cx, "shift-tab", &["button:Cancel", "button:Replace"], &[]);
    }

    #[gpui_kit::test]
    fn the_hotlist_dialog_reaches_every_button(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-d up enter");
        cx.run_until_parked();
        let named = file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist_dialog.as_ref().unwrap().read(cx).tab_stops(cx)
        });
        assert_focus(cx, "list", &named);
        // The list is empty, so the disabled fields are skipped.
        let order = [
            "button:Add current folder",
            "button:Remove",
            "button:Move up",
            "button:Move down",
            "button:Cancel",
            "button:OK",
            "list",
        ];
        assert_order(cx, "tab", &order, &named);
        let mut back: Vec<&str> = order.into_iter().rev().skip(1).collect();
        back.push("list");
        assert_order(cx, "shift-tab", &back, &named);
    }

    #[gpui_kit::test]
    fn an_error_over_a_dialog_keeps_the_keys(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(
            cfg.path(),
            "[[hotlist]]\nname = \"Rel\"\npath = \"relative\"\n",
            cx,
        );
        activate(cx);
        cx.simulate_keystrokes("ctrl-d up enter");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(
            box_text(cx).starts_with("Hotlist not saved\n"),
            "{}",
            box_text(cx)
        );
        let named = file_manager(cx).read_with(cx, |this, cx| {
            this.hotlist_dialog.as_ref().unwrap().read(cx).tab_stops(cx)
        });
        assert_focus(cx, "button:Dismiss", &named);
        assert_order(cx, "tab", &["button:Dismiss"; 2], &named);
        assert_order(cx, "shift-tab", &["button:Dismiss"; 2], &named);
    }

    #[gpui_kit::test]
    fn the_remote_terminal_box_goes_round_its_buttons(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = super::remote_folders::on_remote(cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-shift-t");
        assert_focus(cx, "button:Copy and start terminal", &[]);
        let order = [
            "button:Cancel",
            "button:Copy only",
            "button:Copy and start terminal",
        ];
        assert_order(cx, "tab", &order, &[]);
        let back = [
            "button:Copy only",
            "button:Cancel",
            "button:Copy and start terminal",
        ];
        assert_order(cx, "shift-tab", &back, &[]);
    }

    #[gpui_kit::test]
    fn a_conflict_never_tabs_into_the_progress_dialog(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        activate(cx);
        conflict(&tmp, cx);
        assert_focus(cx, "button:Overwrite", &[]);
        let order = [
            "button:Overwrite all",
            "button:Skip",
            "button:Skip all",
            "button:Cancel",
            "button:Overwrite",
        ];
        assert_order(cx, "tab", &order, &[]);
        let back = [
            "button:Cancel",
            "button:Skip all",
            "button:Skip",
            "button:Overwrite all",
            "button:Overwrite",
        ];
        assert_order(cx, "shift-tab", &back, &[]);
        cx.simulate_keystrokes("escape");
        wait_until(cx, |cx| !job_running(cx));
    }

    #[gpui_kit::test]
    fn the_find_dialog_reads_left_to_right_and_skips_feed(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("alt-f7");
        cx.run_until_parked();
        let named = file_manager(cx).read_with(cx, |this, cx| {
            this.find.as_ref().unwrap().read(cx).tab_stops(cx)
        });
        assert_focus(cx, "masks", &named);
        let order = [
            "find-case-names",
            "search-in",
            "skip",
            "find-hidden",
            "text",
            "find-case",
            "find-words",
            "find-regex",
            "find-not",
            "results",
            // Feed to listbox is disabled until there are results.
            "button:Search",
            "button:Close",
            "masks",
        ];
        assert_order(cx, "tab", &order, &named);
        let mut back: Vec<&str> = order.into_iter().rev().skip(1).collect();
        back.push("masks");
        assert_order(cx, "shift-tab", &back, &named);
    }

    #[gpui_kit::test]
    fn the_checking_box_keeps_tab_on_cancel(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.dispatch_action(crate::actions::CheckForUpdates);
        cx.run_until_parked();
        assert!(cx.debug_bounds("update-checking").is_some());
        let named = Vec::new();
        assert_focus(cx, "button:Cancel", &named);
        assert_order(cx, "tab", &["button:Cancel"], &named);
        assert_order(cx, "shift-tab", &["button:Cancel"], &named);
    }

    #[gpui_kit::test]
    fn the_update_question_goes_round_its_buttons(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        file_manager(cx).update(cx, |this, cx| {
            this.updates.available = yagni_commander_core::update::Version::parse("999.0.0");
            this.updates.app = Some("/installed/app".into());
            cx.notify();
        });
        cx.run_until_parked();
        activate(cx);
        check_for_updates::release("v999.0.0", cx);
        check_for_updates::click_button(cx);
        let named = Vec::new();
        assert_focus(cx, "button:Update and restart", &named);
        let order = ["button:Not now", "button:Update and restart"];
        assert_order(cx, "tab", &order, &named);
        assert_order(cx, "shift-tab", &order, &named);
    }

    #[gpui_kit::test]
    fn the_install_box_keeps_tab_on_cancel(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let releases = tempfile::tempdir().unwrap();
        std::fs::create_dir(releases.path().join("v999.0.0")).unwrap();
        std::fs::write(releases.path().join("v999.0.0/install.sh"), "sleep 30\n").unwrap();
        let url = format!("file://{}", releases.path().display());
        file_manager(cx).update(cx, |this, cx| {
            this.updates.available = yagni_commander_core::update::Version::parse("999.0.0");
            this.updates.app = Some("/installed/app".into());
            this.updates.releases = url;
            cx.notify();
        });
        cx.run_until_parked();
        activate(cx);
        check_for_updates::release("v999.0.0", cx);
        check_for_updates::click_button(cx);
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| cx.debug_bounds("update-installing").is_some());
        let named = Vec::new();
        assert_focus(cx, "button:Cancel", &named);
        assert_order(cx, "tab", &["button:Cancel"], &named);
        assert_order(cx, "shift-tab", &["button:Cancel"], &named);
        cx.simulate_keystrokes("escape");
        wait_until(cx, |cx| !dialog_open(cx));
    }

    #[gpui_kit::test]
    fn the_settings_go_top_to_bottom(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        let named = file_manager(cx).read_with(cx, |this, cx| {
            this.settings.as_ref().unwrap().read(cx).tab_stops(cx)
        });
        assert_focus(cx, "button:OK", &named);
        // The switches have no handle of ours: they show as the dialog.
        let order = [
            "theme",
            "editor",
            "terminal",
            // Sort, Check for updates, Log.
            "DialogKeys",
            "DialogKeys",
            "DialogKeys",
            "days",
            // Icons, Git branch, Modified, Owner, Permissions.
            "DialogKeys",
            "DialogKeys",
            "DialogKeys",
            "DialogKeys",
            "DialogKeys",
            "shared",
            "button:Cancel",
        ];
        assert_order(cx, "tab", &order, &named);
        let mut back: Vec<&str> = order.into_iter().rev().skip(1).collect();
        back.push("button:OK");
        assert_order(cx, "shift-tab", &back, &named);
    }

    #[gpui_kit::test]
    fn the_link_prompt_goes_checkbox_then_buttons(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        activate(cx);
        std::os::unix::fs::symlink("../f", tmp.path().join("b/link")).unwrap();
        cx.simulate_keystrokes("home down down alt-f5"); // on "b"
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| cx.debug_bounds("link-prompt").is_some());
        assert_focus(cx, "button:Follow", &[]);
        let order = [
            "button:Store as link",
            "button:Leave out",
            "button:Cancel",
            "DialogKeys", // the checkbox, which has no handle of ours
            "button:Follow",
        ];
        assert_order(cx, "tab", &order, &[]);
        let back = [
            "DialogKeys",
            "button:Cancel",
            "button:Leave out",
            "button:Store as link",
            "button:Follow",
        ];
        assert_order(cx, "shift-tab", &back, &[]);
        cx.simulate_keystrokes("escape");
        wait_until(cx, |cx| !job_running(cx));
    }

    #[gpui_kit::test]
    fn the_connect_dialog_goes_field_then_buttons(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-f");
        assert_focus(cx, "Input", &[]);
        let order = [
            "button:Edit ~/.ssh/config",
            "button:Cancel",
            "button:Connect",
            "Input",
        ];
        assert_order(cx, "tab", &order, &[]);
        let back = [
            "button:Connect",
            "button:Cancel",
            "button:Edit ~/.ssh/config",
            "Input",
        ];
        assert_order(cx, "shift-tab", &back, &[]);
    }
}

mod git_branch {
    use super::*;

    /// Runs git in `dir` for test setup, with a fixed identity and branch.
    fn git(dir: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "init.defaultBranch=main"])
            .args(args)
            .current_dir(dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    /// Makes `a` (with a folder `sub`) a repository with one commit.
    fn make_repo(tmp: &tempfile::TempDir) -> std::path::PathBuf {
        let repo = tmp.path().join("a");
        std::fs::create_dir(repo.join("sub")).unwrap();
        std::fs::write(repo.join("sub/x"), "x").unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "x"]);
        repo
    }

    fn label(cx: &mut VisualTestContext, side: Side) -> Option<String> {
        file_manager(cx).read_with(cx, |this, _| this.git_label(side))
    }

    /// Left panel into `a` (the repository), right stays outside.
    fn open_repo(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        std::path::PathBuf,
        &mut VisualTestContext,
    ) {
        let (tmp, _commander, cx) = open(cx);
        let repo = make_repo(&tmp);
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        (tmp, repo, cx)
    }

    #[gpui_kit::test]
    fn the_header_shows_the_branch_inside_a_repository(cx: &mut TestAppContext) {
        let (_tmp, _repo, cx) = open_repo(cx);
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main"));
        assert!(cx.debug_bounds("git-left").is_some());
        assert_eq!(label(cx, Side::Right), None, "not a repository");
        assert!(cx.debug_bounds("git-right").is_none());
    }

    #[gpui_kit::test]
    fn the_branch_follows_the_folder_in_and_out(cx: &mut TestAppContext) {
        let (_tmp, _repo, cx) = open_repo(cx);
        // Into `sub` (".." first, then `sub`, then `.git` is hidden).
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main"));
        cx.simulate_keystrokes("backspace backspace");
        cx.run_until_parked();
        assert_eq!(label(cx, Side::Left), None, "left the repository");
    }

    #[gpui_kit::test]
    fn a_watcher_report_shows_a_change(cx: &mut TestAppContext) {
        let (_tmp, repo, cx) = open_repo(cx);
        std::fs::write(repo.join("new"), "n").unwrap();
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main"), "not yet");
        assert!(cx.debug_bounds("git-dirty-left").is_none());
        changed(cx, Side::Left);
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main •"));
        assert!(
            cx.debug_bounds("git-dirty-left").is_some(),
            "the dot is drawn"
        );
    }

    #[gpui_kit::test]
    fn activating_the_window_shows_a_commit_made_elsewhere(cx: &mut TestAppContext) {
        let (_tmp, repo, cx) = open_repo(cx);
        std::fs::write(repo.join("new"), "n").unwrap();
        activate(cx);
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main •"));
        git(&repo, &["add", "new"]);
        git(&repo, &["commit", "-qm", "new"]);
        git(&repo, &["checkout", "-qb", "topic"]);
        cx.deactivate_window();
        cx.run_until_parked();
        activate(cx);
        assert_eq!(label(cx, Side::Left).as_deref(), Some("topic"));
    }

    #[gpui_kit::test]
    fn ctrl_r_shows_a_new_repository(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        assert_eq!(label(cx, Side::Left), None);
        git(tmp.path(), &["init", "-q"]);
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main •"));
        assert_eq!(label(cx, Side::Right).as_deref(), Some("main •"));
    }

    #[gpui_kit::test]
    fn not_inside_an_archive(cx: &mut TestAppContext) {
        let (_tmp, repo, cx) = open_repo(cx);
        make_zip(&repo.join("z.zip"), &[("in.txt", "x")]);
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        // "..", "sub", "z.zip".
        cx.simulate_keystrokes("end enter");
        cx.run_until_parked();
        let commander = commander_of(cx);
        assert!(commander.read_with(cx, |c, _| c.panel(Side::Left).in_archive()));
        assert_eq!(label(cx, Side::Left), None);
    }

    #[gpui_kit::test]
    fn the_setting_turns_it_off_and_on(cx: &mut TestAppContext) {
        let (_tmp, _repo, cx) = open_repo(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-,");
        cx.run_until_parked();
        click(cx, "settings-git", 1);
        cx.run_until_parked();
        assert_eq!(label(cx, Side::Left), None);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.lines().any(|l| l == "git = false"), "{text}");
        click(cx, "settings-git", 1);
        cx.run_until_parked();
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main"));
    }

    #[gpui_kit::test]
    fn ctrl_r_applies_a_hand_edited_git_key(cx: &mut TestAppContext) {
        let (_tmp, _repo, cx) = open_repo(cx);
        let cfg = tempfile::tempdir().unwrap();
        let path = use_config(cfg.path(), "", cx);
        std::fs::write(&path, "git = false\n").unwrap();
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        assert_eq!(label(cx, Side::Left), None);
    }

    #[gpui_kit::test]
    fn on_threads_the_branch_arrives_after_the_listing(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        make_repo(&tmp);
        file_manager(cx).update(cx, |this, _| this.git = super::super::git::Heads::new(true));
        cx.simulate_keystrokes("down enter");
        wait_until(cx, |cx| label(cx, Side::Left).is_some());
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main"));
        // Within the repository nothing blinks: the label stays while the
        // new folder is looked up.
        cx.simulate_keystrokes("down enter");
        assert_eq!(label(cx, Side::Left).as_deref(), Some("main"));
        cx.simulate_keystrokes("backspace backspace");
        wait_until(cx, |cx| label(cx, Side::Left).is_none());
    }
}

mod user_commands {
    use super::*;

    /// Records its argument and folder in `out`, in the folder it starts in.
    const RECORD: &str =
        r#"sh -c 'printf "%s|%s" "$1" "$PWD" > out.part; mv out.part out' x {active_path}"#;

    fn use_commands(cfg: &tempfile::TempDir, cx: &mut VisualTestContext) -> std::path::PathBuf {
        let text = format!(
            "[[commands]]\nname = \"&Record\"\ncommand = \'\'\'{RECORD}\'\'\'\n\n[[commands]]\nname = \"&Missing\"\ncommand = \"/nonexistent/program\"\n\n[[commands]]\nname = \"&Open quote\"\ncommand = \"x \\\"y\"\n"
        );
        use_config(cfg.path(), &text, cx)
    }

    fn is_open(cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        file_manager(cx).read_with(cx, |this, _| this.hotlist.is_some())
    }

    fn recorded(dir: &std::path::Path, cx: &mut VisualTestContext) -> String {
        let out = dir.join("out");
        wait_until(cx, |_| out.exists());
        std::fs::read_to_string(out).unwrap()
    }

    fn expected(file: &std::path::Path, dir: &std::path::Path) -> String {
        format!(
            "{}|{}",
            file.display(),
            dir.canonicalize().unwrap().display()
        )
    }

    fn saved(file: &std::path::Path) -> yagni_commander_core::Config {
        toml::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    #[gpui_kit::test]
    fn a_letter_runs_the_command_on_the_file_under_the_cursor(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        cx.simulate_keystrokes("end ctrl-s");
        assert!(is_open(cx));
        cx.simulate_keystrokes("r");
        assert!(!is_open(cx));
        let want = expected(&tmp.path().join("f"), tmp.path());
        assert_eq!(recorded(tmp.path(), cx), want);
    }

    #[gpui_kit::test]
    fn enter_runs_the_highlighted_command_on_a_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        cx.simulate_keystrokes("home down ctrl-s enter");
        let want = expected(&tmp.path().join("a"), tmp.path());
        assert_eq!(recorded(tmp.path(), cx), want);
    }

    #[gpui_kit::test]
    fn on_the_parent_row_it_gets_the_current_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        let a = tmp.path().join("a");
        cx.simulate_keystrokes("home down enter home ctrl-s r");
        assert_eq!(recorded(&a, cx), expected(&a, &a));
    }

    #[gpui_kit::test]
    fn a_program_that_cannot_start_shows_why(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        cx.simulate_keystrokes("end ctrl-s m");
        wait_until(cx, dialog_open);
        let text = box_text(cx);
        assert!(
            text.contains("cannot start “/nonexistent/program”"),
            "{text}"
        );
    }

    /// A log for `commander`, and its lines without their timestamps.
    fn use_log(commander: &Entity<Commander>, cx: &mut VisualTestContext) -> tempfile::TempDir {
        let logs = tempfile::tempdir().unwrap();
        let log = yagni_commander_core::oplog::OperationLog::open(logs.path()).unwrap();
        commander.update(cx, |c, _| c.set_log(Some(std::sync::Arc::new(log))));
        logs
    }

    fn log_lines(logs: &tempfile::TempDir) -> Vec<String> {
        std::fs::read_dir(logs.path())
            .unwrap()
            .flatten()
            .flat_map(|f| {
                let text = std::fs::read_to_string(f.path()).unwrap();
                text.lines().map(|l| l[20..].to_owned()).collect::<Vec<_>>()
            })
            .collect()
    }

    #[gpui_kit::test]
    fn the_log_gets_the_command_with_its_parameters_filled_in(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        let logs = use_log(&commander, cx);
        cx.simulate_keystrokes("end ctrl-s r");
        recorded(tmp.path(), cx);
        let dir = tmp.path().display();
        let script = r#"'printf "%s|%s" "$1" "$PWD" > out.part; mv out.part out'"#;
        let want = format!("command sh -c {script} x {dir}/f (in {dir})");
        wait_until(cx, |_| !log_lines(&logs).is_empty());
        assert_eq!(log_lines(&logs), [want]);
    }

    #[gpui_kit::test]
    fn the_log_says_why_a_command_did_not_start(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        let logs = use_log(&commander, cx);
        cx.simulate_keystrokes("end ctrl-s m");
        wait_until(cx, dialog_open);
        let lines = log_lines(&logs);
        let start = format!(
            "command failed /nonexistent/program (in {}): ",
            tmp.path().display()
        );
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with(&start), "{lines:?}");
        assert!(lines[0].contains("cannot start"), "{lines:?}");
    }

    #[gpui_kit::test]
    fn open_with_writes_nothing_to_the_log(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let logs = use_log(&commander, cx);
        let app = yagni_commander_core::apps::App {
            name: "x".into(),
            default: false,
            program: "true".into(),
            args: Vec::new(),
            dir: tmp.path().to_owned(),
        };
        file_manager(cx).update_in(cx, |fm, window, cx| fm.start_app(app, None, window, cx));
        cx.run_until_parked();
        assert!(log_lines(&logs).is_empty());
    }

    #[gpui_kit::test]
    fn a_broken_hand_written_command_shows_why(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        cx.simulate_keystrokes("end ctrl-s o");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot run command\nA quote is left open, or a backslash ends the command"
        );
    }

    #[gpui_kit::test]
    fn escape_closes_and_nothing_runs(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        cx.simulate_keystrokes("ctrl-s");
        assert!(is_open(cx));
        cx.simulate_keystrokes("escape");
        assert!(!is_open(cx));
        assert!(!tmp.path().join("out").exists());
    }

    #[gpui_kit::test]
    fn both_popups_have_a_title_above_the_rows(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        for key in ["ctrl-s", "ctrl-d"] {
            cx.simulate_keystrokes(key);
            assert!(is_open(cx));
            let title = bounds(cx, "hotlist-title".into()).unwrap();
            let row = bounds(cx, "hotlist-row-0".into()).unwrap();
            assert!(title.bottom() <= row.top(), "{key}");
            // Nothing above the band, or its text sits off center.
            let popup = bounds(cx, "hotlist-popup".into()).unwrap();
            assert_eq!(
                title.top(),
                popup.top() + px(1.0),
                "{key}: under the border"
            );
            cx.simulate_keystrokes("escape");
        }
    }

    #[gpui_kit::test]
    fn the_popup_has_no_add_row(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_commands(&cfg, cx);
        cx.simulate_keystrokes("ctrl-s");
        assert!(is_open(cx));
        assert!(bounds(cx, "hotlist-row-3".into()).is_some(), "Configure");
        assert!(bounds(cx, "hotlist-row-4".into()).is_none());
    }

    #[gpui_kit::test]
    fn refused_inside_an_archive(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = super::archive_browsing::inside_zip(cx);
        cx.simulate_keystrokes("ctrl-s");
        assert!(!is_open(cx));
        assert!(box_text(cx).starts_with("Inside an archive"));
    }

    #[gpui_kit::test]
    fn configure_adds_a_command_that_works_at_once(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_config(cfg.path(), "icons = true\n", cx);
        activate(cx);
        cx.simulate_keystrokes("end ctrl-s enter");
        cx.run_until_parked();
        assert!(dialog_open(cx), "Configure is the only row");
        click(cx, "button-New", 1);
        cx.simulate_input("&Rec");
        cx.simulate_keystrokes("tab");
        cx.simulate_input(RECORD);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        let on_disk = saved(&file);
        assert_eq!(on_disk.commands.len(), 1);
        assert_eq!(on_disk.commands[0].name, "&Rec");
        assert_eq!(on_disk.commands[0].command, RECORD);
        assert_eq!(config(cx).commands, on_disk.commands, "applied at once");
        cx.simulate_keystrokes("ctrl-s r");
        let want = expected(&tmp.path().join("f"), tmp.path());
        assert_eq!(recorded(tmp.path(), cx), want);
    }

    /// The user command "&Host", which writes `args` and the folder it
    /// starts in to `out` in `dir` (on a host it starts in the real home,
    /// where a test must not write).
    fn use_host_command(
        dir: &std::path::Path,
        args: &str,
        cx: &mut VisualTestContext,
    ) -> tempfile::TempDir {
        let cfg = tempfile::tempdir().unwrap();
        let script =
            r#"out=$1; shift; printf "%s|" "$@" "$PWD" > "$out.part"; mv "$out.part" "$out""#;
        let out = dir.join("out");
        let text = format!(
            "[[commands]]\nname = \"&Host\"\ncommand = \'\'\'sh -c '{script}' x {} {args}\'\'\'\n",
            out.display()
        );
        use_config(cfg.path(), &text, cx);
        cfg
    }

    #[gpui_kit::test]
    fn on_a_host_a_command_gets_the_host_and_the_path_there(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = super::remote_folders::on_remote(cx);
        let args = "ssh-remote+{active_host} {active_path} {active_dir} {inactive_dir}";
        let _cfg = use_host_command(tmp.path(), args, cx);
        cx.simulate_keystrokes("end ctrl-s");
        assert!(is_open(cx));
        cx.simulate_keystrokes("h");
        let dir = tmp.path().display();
        let home = commander.read_with(cx, |c, _| c.home().canonicalize().unwrap());
        assert_eq!(
            recorded(tmp.path(), cx),
            format!(
                "ssh-remote+test-host|{dir}/f|{dir}|{dir}/a|{}|",
                home.display()
            )
        );
    }

    #[gpui_kit::test]
    fn on_a_hosts_parent_row_a_command_gets_the_current_folder(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = super::remote_folders::on_remote(cx);
        let _cfg = use_host_command(tmp.path(), "{active_host} {active_path}", cx);
        cx.simulate_keystrokes("home ctrl-s h");
        let got = recorded(tmp.path(), cx);
        let want = format!("test-host|{}|", tmp.path().display());
        assert!(got.starts_with(&want), "{got}");
    }

    #[gpui_kit::test]
    fn on_a_host_a_command_for_local_files_is_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = super::remote_folders::on_remote(cx);
        let _cfg = use_host_command(tmp.path(), "{active_path}", cx);
        cx.simulate_keystrokes("end ctrl-s h");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot run command\nOn a remote folder a command must name the host: use {active_host}"
        );
        assert!(!tmp.path().join("out").exists());
    }

    #[gpui_kit::test]
    fn the_other_panel_can_be_on_a_host(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = super::remote_folders::on_remote(cx);
        let _cfg = use_host_command(
            tmp.path(),
            "{active_dir} {inactive_host}:{inactive_path}",
            cx,
        );
        cx.simulate_keystrokes("end tab ctrl-s h");
        let dir = tmp.path().display();
        let got = recorded(tmp.path(), cx);
        let want = format!("{dir}/a|test-host:{dir}/f|");
        assert!(got.starts_with(&want), "{got}");
    }

    /// A long command once squeezed its name, so it started further left than
    /// the others; a long name ran into its command.
    #[gpui_kit::test]
    fn configure_lines_the_commands_up_whatever_their_length(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let (long_name, long_command) = ("name ".repeat(20), "x ".repeat(300));
        let text = format!(
            "[[commands]]\nname = \"a\"\ncommand = \"x\"\n\n[[commands]]\nname = \"b\"\ncommand = \"{long_command}\"\n\n[[commands]]\nname = \"{long_name}\"\ncommand = \"x\"\n"
        );
        use_config(cfg.path(), &text, cx);
        cx.simulate_keystrokes("ctrl-s up enter");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        let mut cell = |what: &str, ix: usize| {
            bounds(cx, format!("hotlist-entry-{what}-{ix}")).expect("drawn")
        };
        let (name, path, row) = (
            cell("name", 0),
            cell("path", 0),
            cell("path", 0).size.height,
        );
        for ix in 1..3 {
            assert_eq!(cell("name", ix).size.width, name.size.width, "name {ix}");
            assert_eq!(cell("path", ix).left(), path.left(), "command {ix}");
            assert_eq!(cell("path", ix).right(), path.right(), "command {ix}");
            assert_eq!(cell("path", ix).size.height, row, "one line {ix}");
        }
    }

    #[gpui_kit::test]
    fn help_lists_parameters_and_examples_that_a_click_copies(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "icons = true\n", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-s enter");
        cx.run_until_parked();
        click(cx, "button-Help", 1);
        cx.run_until_parked();
        assert!(bounds(cx, "command-help".into()).is_some());
        click(cx, "help-parameter-{right_stem}", 1);
        let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(copied.as_deref(), Some("{right_stem}"));
        click(cx, "help-example-sqlitebrowser {active_path}", 1);
        let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(copied.as_deref(), Some("sqlitebrowser {active_path}"));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(bounds(cx, "command-help".into()).is_none());
        assert!(dialog_open(cx), "Configure stays");
    }

    #[gpui_kit::test]
    fn current_values_show_what_each_parameter_is_now(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "icons = true\n", cx);
        activate(cx);
        cx.simulate_keystrokes("end ctrl-s enter");
        cx.run_until_parked();
        click(cx, "button-Help", 1);
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-v");
        cx.run_until_parked();
        assert!(bounds(cx, "command-values".into()).is_some());
        let dir = tmp.path().display().to_string();
        let text = box_text(cx);
        for line in [
            format!("{{active_path}}: {dir}/f"),
            "{active_name}: f".into(),
            "{active_ext}: ".into(),
            format!("{{active_dir}}: {dir}"),
            format!("{{inactive_path}}: {dir}"),
            format!("{{inactive_dir}}: {dir}"),
            format!("{{left_path}}: {dir}/f"),
            format!("{{right_dir}}: {dir}"),
        ] {
            assert!(text.lines().any(|l| l == line), "{line} in {text}");
        }
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(bounds(cx, "command-values".into()).is_none());
        assert!(bounds(cx, "command-help".into()).is_some(), "Help stays");
    }

    #[gpui_kit::test]
    fn current_values_say_when_the_other_panel_is_in_an_archive(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "icons = true\n", cx);
        activate(cx);
        let mut panels = file_manager(cx).read_with(cx, |fm, cx| fm.command_panels(cx));
        assert!(panels.inactive.is_some(), "the other panel is local here");
        panels.inactive = None;
        cx.update(|window, cx| crate::hotlist_dialog::show_command_values(&panels, window, cx));
        cx.run_until_parked();
        assert!(box_text(cx).contains("{inactive_name}: (inside an archive)"));
    }

    #[gpui_kit::test]
    fn inactive_parameters_read_the_other_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let script = "[[commands]]\nname = \"&Other\"\ncommand = \'\'\'sh -c 'printf \"%s|%s\" \"$1\" \"$2\" > out.part; mv out.part out' x {inactive_dir} {active_name}\'\'\'\n";
        use_config(cfg.path(), script, cx);
        activate(cx);
        cx.simulate_keystrokes("end ctrl-s o");
        let other = commander.read_with(cx, |c, _| c.panel(Side::Right).path().to_owned());
        assert_eq!(recorded(tmp.path(), cx), format!("{}|f", other.display()));
    }

    #[gpui_kit::test]
    fn left_and_right_parameters_read_their_side_from_either_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let script = "[[commands]]\nname = \"&Sides\"\ncommand = \'\'\'sh -c 'printf \"%s|%s\" \"$1\" \"$2\" > out.part; mv out.part out' x {left_dir} {right_dir}\'\'\'\n";
        use_config(cfg.path(), script, cx);
        activate(cx);
        cx.simulate_keystrokes("tab down enter tab");
        let dir = |side, cx: &mut VisualTestContext| {
            commander.read_with(cx, |c, _| c.panel(side).path().display().to_string())
        };
        let want = format!("{}|{}", dir(Side::Left, cx), dir(Side::Right, cx));
        assert!(want.ends_with("/a"), "the right side is in a: {want}");
        cx.simulate_keystrokes("ctrl-s s");
        assert_eq!(recorded(tmp.path(), cx), want);
        std::fs::remove_file(tmp.path().join("out")).unwrap();
        cx.simulate_keystrokes("tab");
        assert_eq!(commander.read_with(cx, |c, _| c.active()), Side::Right);
        cx.simulate_keystrokes("ctrl-s s");
        let right = commander.read_with(cx, |c, _| c.panel(Side::Right).path().to_owned());
        assert_eq!(
            recorded(&right, cx),
            want,
            "the same with the right side active"
        );
    }

    #[gpui_kit::test]
    fn the_fields_take_no_text_until_there_is_an_entry(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "icons = true\n", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-s enter");
        cx.run_until_parked();
        click(cx, "prompt-field", 1);
        cx.simulate_input("lost");
        let texts = |cx: &mut VisualTestContext| {
            file_manager(cx).read_with(cx, |this, cx| {
                this.hotlist_dialog
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .field_texts(cx)
            })
        };
        assert_eq!(texts(cx), (String::new(), String::new()));
        click(cx, "button-New", 1);
        cx.simulate_input("kept");
        assert_eq!(texts(cx), ("kept".to_owned(), String::new()));
    }

    #[gpui_kit::test]
    fn an_empty_command_is_not_saved(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        let file = use_config(cfg.path(), "icons = true\n", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-s enter");
        cx.run_until_parked();
        click(cx, "button-New", 1);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(box_text(cx), "Commands not saved\nEntry 1: Enter a command");
        assert!(saved(&file).commands.is_empty());
    }

    #[gpui_kit::test]
    fn a_broken_config_refuses_configure(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "not toml [", cx);
        activate(cx);
        cx.simulate_keystrokes("ctrl-s enter");
        cx.run_until_parked();
        assert!(box_text(cx).starts_with("Commands not saved"));
    }
}

mod select_group {
    use super::tab_order::{assert_focus, assert_order};
    use super::*;

    /// `open`, plus files `x.rs` and `y.rs`.
    fn with_rust(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
        let (tmp, commander, cx) = open(cx);
        for file in ["x.rs", "y.rs"] {
            std::fs::write(tmp.path().join(file), b"").unwrap();
        }
        cx.simulate_keystrokes("ctrl-r");
        (tmp, commander, cx)
    }

    fn last_mask(cx: &mut VisualTestContext) -> String {
        file_manager(cx).read_with(cx, |this, _| this.last_mask.clone())
    }

    #[gpui_kit::test]
    fn num_plus_selects_by_mask_and_num_minus_deselects(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = with_rust(cx);
        assert_eq!(last_mask(cx), "*");
        cx.simulate_keystrokes("add");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        // The mask is preselected: typing replaces it.
        cx.simulate_input("*.rs");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(selected(&commander, Side::Left, cx), ["x.rs", "y.rs"]);
        assert_eq!(last_mask(cx), "*.rs");
        // Folders by a trailing slash.
        cx.simulate_keystrokes("add");
        cx.run_until_parked();
        cx.simulate_input("*/");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            selected(&commander, Side::Left, cx),
            ["a", "b", "x.rs", "y.rs"]
        );
        // Num- starts with the last mask (`*/`).
        cx.simulate_keystrokes("subtract enter");
        cx.run_until_parked();
        assert_eq!(selected(&commander, Side::Left, cx), ["x.rs", "y.rs"]);
        // Focus is back on the panels.
        cx.simulate_keystrokes("home");
        assert_eq!(cursor(&commander, Side::Left, cx), 0);
    }

    #[gpui_kit::test]
    fn an_empty_mask_is_refused_in_the_prompt(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = with_rust(cx);
        cx.simulate_keystrokes("add");
        cx.run_until_parked();
        cx.simulate_input(" ");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(dialog_open(cx), "error box over the prompt");
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(selected(&commander, Side::Left, cx).is_empty());
        assert_eq!(last_mask(cx), "*");
    }

    #[gpui_kit::test]
    fn num_star_inverts_the_files(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = with_rust(cx);
        cx.simulate_keystrokes("down space end space multiply");
        assert_eq!(selected(&commander, Side::Left, cx), ["a", "f", "x.rs"]);
    }

    #[gpui_kit::test]
    fn alt_num_plus_and_minus_take_the_cursor_files_extension(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = with_rust(cx);
        cx.simulate_keystrokes("end alt-add");
        assert_eq!(selected(&commander, Side::Left, cx), ["x.rs", "y.rs"]);
        cx.simulate_keystrokes("space alt-subtract");
        assert!(selected(&commander, Side::Left, cx).is_empty());
    }

    #[gpui_kit::test]
    fn the_prompt_goes_field_cancel_ok(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = with_rust(cx);
        activate(cx);
        cx.simulate_keystrokes("add");
        assert_focus(cx, "Input", &[]);
        assert_order(
            cx,
            "tab",
            &["button:Cancel", "button:OK", "Input", "button:Cancel"],
            &[],
        );
        assert_order(
            cx,
            "shift-tab",
            &["Input", "button:OK", "button:Cancel", "Input"],
            &[],
        );
    }
}

mod folder_history {
    use super::*;

    fn open_side(cx: &mut VisualTestContext) -> Option<Side> {
        cx.run_until_parked();
        file_manager(cx).read_with(cx, |this, _| this.history.as_ref().map(|open| open.side))
    }

    fn highlight(cx: &mut VisualTestContext) -> usize {
        file_manager(cx).read_with(cx, |this, cx| {
            this.history.as_ref().unwrap().popup.read(cx).highlight()
        })
    }

    fn under_cursor(commander: &Entity<Commander>, cx: &VisualTestContext) -> String {
        commander.read_with(cx, |c, _| {
            c.panel(c.active()).cursor_entry().unwrap().label.clone()
        })
    }

    #[gpui_kit::test]
    fn alt_left_and_alt_right_go_back_and_forward(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("down enter");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
        cx.simulate_keystrokes("alt-left");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
        assert_eq!(under_cursor(&commander, cx), "a", "where it was");
        cx.simulate_keystrokes("alt-right");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
        // The other side has its own.
        cx.simulate_keystrokes("tab alt-left");
        assert_eq!(path(&commander, Side::Right, cx), tmp.path());
    }

    #[gpui_kit::test]
    fn alt_down_lists_the_history_newest_first_and_a_pick_goes_there(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        // tmp, a, tmp, b
        cx.simulate_keystrokes("down enter backspace down enter");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("b"));
        cx.simulate_keystrokes("alt-down");
        assert_eq!(open_side(cx), Some(Side::Left));
        assert!(bounds(cx, "history-title".into()).is_some());
        assert!(bounds(cx, "history-row-3".into()).is_some());
        assert!(bounds(cx, "history-row-4".into()).is_none());
        assert_eq!(highlight(cx), 0, "on the folder shown");
        cx.simulate_keystrokes("down down enter");
        assert_eq!(open_side(cx), None);
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
        // The places ahead stay: a pick is a move within the history.
        cx.simulate_keystrokes("alt-down");
        assert_eq!(highlight(cx), 2);
        cx.simulate_keystrokes("escape");
        assert_eq!(open_side(cx), None);
        cx.simulate_keystrokes("alt-right");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    }

    #[gpui_kit::test]
    fn a_click_picks_and_other_keys_are_ignored_while_it_is_open(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("down enter");
        cx.simulate_keystrokes("alt-down f7 tab x");
        assert_eq!(open_side(cx), Some(Side::Left));
        assert!(!dialog_open(cx), "F7 did nothing");
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
        assert_eq!(search(&commander, cx), None);
        click(cx, "history-row-1", 1);
        assert_eq!(open_side(cx), None);
        assert_eq!(path(&commander, Side::Left, cx), tmp.path());
    }
}

mod folder_sizes {
    use super::*;

    fn size_of(commander: &Entity<Commander>, label: &str, cx: &VisualTestContext) -> Option<u64> {
        commander.read_with(cx, |c, _| {
            c.panel(Side::Left)
                .entries()
                .iter()
                .find(|e| e.label == label)
                .unwrap()
                .size
        })
    }

    fn counting(cx: &mut VisualTestContext) -> bool {
        file_manager(cx).read_with(cx, |this, _| this.sizes.is_some())
    }

    /// `open` with 3 bytes in `a` and 1 in `b`.
    fn filled(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
        let (tmp, commander, cx) = open(cx);
        std::fs::write(tmp.path().join("a/x"), b"xxx").unwrap();
        std::fs::write(tmp.path().join("b/y"), b"y").unwrap();
        (tmp, commander, cx)
    }

    #[gpui_kit::test]
    fn alt_shift_enter_counts_every_folder_into_the_size_column(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = filled(cx);
        cx.simulate_keystrokes("alt-shift-enter");
        assert!(counting(cx));
        assert!(bounds(cx, "status-sizes".into()).is_some());
        wait_until(cx, |cx| !counting(cx));
        assert_eq!(size_of(&commander, "a", cx), Some(3));
        assert_eq!(size_of(&commander, "b", cx), Some(1));
        assert!(bounds(cx, "status-sizes".into()).is_none());
        let footer = commander.read_with(cx, |c, _| c.panel(Side::Left).summary().bytes);
        assert_eq!(footer, 4);
        // Sorted by size, the bigger folder first.
        cx.update(|window, cx| window.dispatch_action(Box::new(crate::actions::SortBySize), cx));
        let first = commander.read_with(cx, |c, _| c.panel(Side::Left).entries()[1].label.clone());
        assert_eq!(first, "a");
    }

    #[gpui_kit::test]
    fn escape_stops_the_count(cx: &mut TestAppContext) {
        let (_tmp, commander, cx) = filled(cx);
        cx.simulate_keystrokes("alt-shift-enter");
        let cancel =
            file_manager(cx).read_with(cx, |this, _| this.sizes.as_ref().map(|s| s.cancelled()));
        assert_eq!(cancel, Some(false));
        cx.simulate_keystrokes("escape");
        assert!(!counting(cx));
        wait_until(cx, |_| true);
        assert_eq!(size_of(&commander, "a", cx), None);
    }

    #[gpui_kit::test]
    fn leaving_the_folder_stops_the_count(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = filled(cx);
        cx.simulate_keystrokes("alt-shift-enter down enter");
        assert_eq!(path(&commander, Side::Left, cx), tmp.path().join("a"));
        wait_until(cx, |cx| !counting(cx));
        cx.simulate_keystrokes("backspace");
        assert_eq!(size_of(&commander, "a", cx), None);
    }

    #[gpui_kit::test]
    fn inside_an_archive_it_is_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        make_zip(&tmp.path().join("pkg.zip"), &[("d/x.txt", "x")]);
        cx.simulate_keystrokes("ctrl-r end enter alt-shift-enter");
        cx.run_until_parked();
        assert!(dialog_open(cx), "error box");
        assert!(!counting(cx));
    }
}

mod copy_here {
    use super::tab_order::{assert_focus, assert_order};
    use super::*;

    fn under_cursor(commander: &Entity<Commander>, cx: &VisualTestContext) -> String {
        commander.read_with(cx, |c, _| {
            c.panel(Side::Left).cursor_entry().unwrap().label.clone()
        })
    }

    #[gpui_kit::test]
    fn shift_f5_copies_the_cursor_entry_beside_it(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        std::fs::write(tmp.path().join("f"), b"data").unwrap();
        // A selection elsewhere is ignored, and stays.
        cx.simulate_keystrokes("down space end shift-f5");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        // The name is preselected: typing replaces it.
        cx.simulate_input("g");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("g")).unwrap(), b"data");
        assert_eq!(std::fs::read(tmp.path().join("f")).unwrap(), b"data");
        assert!(!tmp.path().join("a/f").exists());
        assert_eq!(under_cursor(&commander, cx), "g", "on the copy");
        assert_eq!(selected(&commander, Side::Left, cx), ["a"]);
    }

    #[gpui_kit::test]
    fn a_folder_is_copied_whole(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        std::fs::write(tmp.path().join("a/x"), b"x").unwrap();
        cx.simulate_keystrokes("down shift-f5");
        cx.run_until_parked();
        cx.simulate_input("c");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("c/x")).unwrap(), b"x");
    }

    #[gpui_kit::test]
    fn the_same_name_is_refused_and_the_parent_entry_does_nothing(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("shift-f5");
        cx.run_until_parked();
        assert!(!dialog_open(cx), "on ..");
        cx.simulate_keystrokes("end shift-f5 enter");
        cx.run_until_parked();
        assert!(dialog_open(cx), "error box");
        assert!(!job_running(cx));
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 4);
    }

    #[gpui_kit::test]
    fn inside_an_archive_it_is_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        make_zip(&tmp.path().join("pkg.zip"), &[("x.txt", "x")]);
        cx.simulate_keystrokes("ctrl-r end enter end shift-f5");
        cx.run_until_parked();
        assert!(dialog_open(cx), "error box");
        assert!(box_text(cx).starts_with("Inside an archive"));
    }

    #[gpui_kit::test]
    fn the_prompt_goes_field_cancel_ok(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        activate(cx);
        cx.simulate_keystrokes("end shift-f5");
        assert_focus(cx, "Input", &[]);
        assert_order(
            cx,
            "tab",
            &["button:Cancel", "button:OK", "Input", "button:Cancel"],
            &[],
        );
        assert_order(
            cx,
            "shift-tab",
            &["Input", "button:OK", "button:Cancel", "Input"],
            &[],
        );
    }
}

mod clipboard_files {
    use super::*;

    fn has_files(cx: &mut VisualTestContext) -> bool {
        let view = file_manager(cx);
        view.read_with(cx, |this, _| this.clipboard.is_some())
    }

    fn notice(cx: &mut VisualTestContext) -> Option<String> {
        let view = file_manager(cx);
        view.read_with(cx, |this, _| this.notice.as_ref().map(|n| n.to_string()))
    }

    fn status(cx: &mut VisualTestContext) -> Option<String> {
        let view = file_manager(cx);
        view.read_with(cx, |this, _| {
            this.clipboard_status().map(|text| text.to_string())
        })
    }

    #[gpui_kit::test]
    fn ctrl_c_then_ctrl_v_copies_into_the_active_panel(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open_with_target(cx);
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(
            clipboard_text(cx),
            Some(tmp.path().join("f").display().to_string()),
            "the path as text"
        );
        assert!(status(cx).unwrap().starts_with("Copied “f” · "));
        assert!(bounds(cx, "status-clipboard".into()).is_some());
        cx.simulate_keystrokes("tab ctrl-v");
        wait_until(cx, |cx| !job_running(cx));
        assert!(!dialog_open(cx), "no prompt");
        assert_eq!(std::fs::read(tmp.path().join("a/f")).unwrap(), b"new");
        assert!(tmp.path().join("f").exists());
        assert_eq!(labels(&commander, Side::Right, cx), ["..", "f"], "reloaded");
        assert!(has_files(cx), "a copy can be pasted again");
    }

    #[gpui_kit::test]
    fn ctrl_x_then_ctrl_v_moves_and_forgets_the_files(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        cx.simulate_keystrokes("ctrl-x");
        assert!(status(cx).unwrap().starts_with("Cut “f” · "));
        cx.simulate_keystrokes("tab ctrl-v");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("a/f")).unwrap(), b"new");
        assert!(!tmp.path().join("f").exists());
        assert!(!has_files(cx));
        assert!(bounds(cx, "status-clipboard".into()).is_none());
    }

    #[gpui_kit::test]
    fn the_selection_is_taken_and_cleared_after_a_complete_copy(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open_with_target(cx);
        // f and b selected; the cursor's entry alone doesn't count.
        cx.simulate_keystrokes("space up space ctrl-insert");
        let path = |name: &str| tmp.path().join(name).display().to_string();
        assert_eq!(
            clipboard_text(cx),
            Some(format!("{}\n{}", path("b"), path("f")))
        );
        assert!(status(cx).unwrap().starts_with("Copied 2 entries · "));
        cx.simulate_keystrokes("tab shift-insert");
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("a/b").is_dir());
        assert!(tmp.path().join("a/f").is_file());
        assert!(selected(&commander, Side::Left, cx).is_empty());
    }

    #[gpui_kit::test]
    fn other_text_on_the_clipboard_forgets_the_files(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        cx.simulate_keystrokes("ctrl-x");
        // Text that names a real file is still never pasted as one.
        let other = tmp.path().join("f").display().to_string() + "\n";
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(other));
        cx.simulate_keystrokes("tab ctrl-v");
        cx.run_until_parked();
        assert!(!job_running(cx));
        assert!(!dialog_open(cx));
        assert!(!has_files(cx));
        assert_eq!(notice(cx).as_deref(), Some("No files on the clipboard"));
        assert!(tmp.path().join("f").exists());
        assert!(!tmp.path().join("a/f").exists());
    }

    #[gpui_kit::test]
    fn copying_a_name_forgets_the_files(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open_with_target(cx);
        cx.simulate_keystrokes("ctrl-c ctrl-shift-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("f"));
        assert!(!has_files(cx));
    }

    #[gpui_kit::test]
    fn escape_forgets_the_files_but_keeps_the_text(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        let text = tmp.path().join("f").display().to_string();
        // The quick search goes first.
        cx.simulate_keystrokes("ctrl-x a escape");
        assert!(has_files(cx));
        cx.simulate_keystrokes("escape");
        assert!(!has_files(cx));
        assert_eq!(clipboard_text(cx), Some(text));
        cx.simulate_keystrokes("tab ctrl-v");
        cx.run_until_parked();
        assert!(!job_running(cx));
        assert!(tmp.path().join("f").exists());
    }

    #[gpui_kit::test]
    fn nothing_on_the_parent_entry_and_nothing_to_paste(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".into()));
        cx.simulate_keystrokes("ctrl-c");
        assert!(!has_files(cx));
        assert_eq!(clipboard_text(cx).as_deref(), Some("before"));
        cx.simulate_keystrokes("ctrl-v");
        assert_eq!(notice(cx).as_deref(), Some("No files on the clipboard"));
    }

    #[gpui_kit::test]
    fn a_cut_into_its_own_folder_is_refused(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        cx.simulate_keystrokes("end ctrl-x ctrl-v");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        assert_eq!(
            box_text(cx),
            "Cannot paste\nThe entries are already in this folder."
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!job_running(cx));
        assert!(tmp.path().join("f").exists());
        assert!(has_files(cx), "still there to paste elsewhere");
    }

    #[gpui_kit::test]
    fn a_copy_into_its_own_folder_asks_for_a_name_like_shift_f5(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open(cx);
        std::fs::write(tmp.path().join("f"), b"data").unwrap();
        cx.simulate_keystrokes("end ctrl-c ctrl-v");
        cx.run_until_parked();
        assert!(dialog_open(cx), "the name prompt");
        cx.simulate_input("g");
        cx.simulate_keystrokes("enter");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("g")).unwrap(), b"data");
        // Two entries can't be named: refused.
        cx.simulate_keystrokes("home down space down space ctrl-c ctrl-v");
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Cannot paste\nThe entries are already in this folder."
        );
    }

    #[gpui_kit::test]
    fn files_another_app_copied_are_copied(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_target(cx);
        let files = gpui_kit::ClipboardItem {
            entries: vec![gpui_kit::ClipboardEntry::ExternalPaths(
                gpui_kit::ExternalPaths(vec![tmp.path().join("f")].into()),
            )],
        };
        cx.write_to_clipboard(files);
        cx.simulate_keystrokes("tab ctrl-v");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("a/f")).unwrap(), b"new");
        assert!(tmp.path().join("f").exists(), "copied, never moved");
    }

    #[gpui_kit::test]
    fn archive_entries_are_extracted_and_nothing_is_pasted_inside(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = super::archive_browsing::inside_zip(cx);
        // README, the last entry.
        cx.simulate_keystrokes("end ctrl-c tab ctrl-v");
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("a/README")).unwrap(), b"r");
        cx.simulate_keystrokes("end ctrl-c tab ctrl-v");
        cx.run_until_parked();
        assert!(box_text(cx).starts_with("Inside an archive\n"));
        assert!(!job_running(cx));
    }

    #[gpui_kit::test]
    fn nothing_is_pasted_into_search_results(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open_with_target(cx);
        cx.simulate_keystrokes("ctrl-c");
        let results = yagni_commander_core::find::Results::new(
            tmp.path().to_path_buf(),
            "*".into(),
            std::sync::Arc::new(Vec::new()),
        );
        commander.update(cx, |c, cx| {
            c.feed(results);
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-v");
        cx.run_until_parked();
        assert!(box_text(cx).starts_with("In search results\n"));
        assert!(!job_running(cx));
    }
}

mod shared_clipboard {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    /// The main window with `shared_clipboard = "test-host"`, the items in
    /// `clip` inside a temporary folder (not made yet), from machine
    /// `testbox`. Returns that folder.
    fn with_host(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        std::path::PathBuf,
        tempfile::TempDir,
        &mut VisualTestContext,
    ) {
        super::remote_folders::use_local_server();
        let (tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "shared_clipboard = \"test-host\"\n", cx);
        activate(cx);
        let dir = tmp.path().join("clip");
        let bytes = dir.as_os_str().as_bytes().to_vec();
        file_manager(cx).update(cx, |this, _| {
            this.shared.dir = Some(bytes);
            this.shared.machine = Some("testbox".into());
        });
        (tmp, dir, cfg, cx)
    }

    fn items(dir: &std::path::Path) -> Vec<String> {
        let Ok(read) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = read
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    fn status(cx: &mut VisualTestContext) -> Option<String> {
        file_manager(cx).read_with(cx, |this, _| this.shared.status.clone().map(Into::into))
    }

    /// The dialog's rows, `None` while it is closed.
    fn rows(cx: &mut VisualTestContext) -> Option<usize> {
        let open = dialog_open(cx);
        file_manager(cx).read_with(cx, |this, cx| {
            this.shared
                .dialog
                .as_ref()
                .filter(|_| open)
                .map(|list| list.read(cx).len())
        })
    }

    fn highlight(cx: &mut VisualTestContext) -> usize {
        file_manager(cx).read_with(cx, |this, cx| {
            this.shared.dialog.as_ref().unwrap().read(cx).highlight()
        })
    }

    fn list_dialog(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("ctrl-k ctrl-v");
        wait_until(cx, |cx| rows(cx).is_some());
    }

    fn push(text: &str, count: usize, dir: &std::path::Path, cx: &mut VisualTestContext) {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.into()));
        cx.simulate_keystrokes("ctrl-k ctrl-c");
        wait_until(cx, |_| items(dir).len() == count);
        wait_until(cx, |cx| status(cx).is_some());
    }

    #[gpui_kit::test]
    fn without_a_host_both_keys_say_where_to_set_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        let cfg = tempfile::tempdir().unwrap();
        use_config(cfg.path(), "", cx);
        activate(cx);
        for keys in ["ctrl-k ctrl-c", "ctrl-k ctrl-v"] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            assert!(dialog_open(cx), "{keys}");
            let text = box_text(cx);
            assert!(
                text.contains("Set a host for the shared clipboard in Settings."),
                "{text}"
            );
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            assert!(!dialog_open(cx));
        }
    }

    #[gpui_kit::test]
    fn pushing_without_text_says_so(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        cx.simulate_keystrokes("ctrl-k ctrl-c");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        assert!(box_text(cx).contains("The clipboard holds no text."));
        assert!(items(&dir).is_empty());
    }

    #[gpui_kit::test]
    fn a_pushed_text_is_listed_and_picked_back(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        push("hello world", 1, &dir, cx);
        assert_eq!(status(cx).as_deref(), Some("Pushed clipboard to test-host"));
        assert!(cx.debug_bounds("status-shared").is_some());
        assert!(items(&dir)[0].contains("-testbox-"), "{:?}", items(&dir));
        // The next command clears the word.
        cx.simulate_keystrokes("down");
        assert_eq!(status(cx), None);

        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("other".into()));
        list_dialog(cx);
        assert_eq!(rows(cx), Some(1));
        assert!(cx.debug_bounds("shared-row-0").is_some());
        // A dialog, centered in the window, not tied to a panel.
        let list = cx.debug_bounds("shared-list").unwrap();
        let window = cx.update(|window, _| window.viewport_size());
        let middle = list.center().x;
        assert!(
            (middle - window.width / 2.0).abs() < gpui_kit::px(2.0),
            "{list:?} in {window:?}"
        );
        // Enter in the list copies.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(rows(cx), None);
        wait_until(cx, |cx| {
            clipboard_text(cx).as_deref() == Some("hello world")
        });
        assert_eq!(status(cx).as_deref(), Some("Copied from test-host"));
        let fm = file_manager(cx);
        let focused = cx.update(|window, cx| fm.read(cx).focus.is_focused(window));
        assert!(focused, "focus is back on the panels");
    }

    #[gpui_kit::test]
    fn many_items_scroll_with_a_scrollbar(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        push("one", 1, &dir, cx);
        let first = dir.join(&items(&dir)[0]);
        for n in 10..40 {
            let name = format!("17000000000{n}-testbox-000000{n}.txt");
            std::fs::copy(&first, dir.join(name)).unwrap();
        }
        list_dialog(cx);
        assert_eq!(rows(cx), Some(31));
        assert_scrollbar_at_edge(cx, "shared-row-0", "shared-rows", "shared-list");
        cx.simulate_keystrokes("end");
        assert!(shown_in(cx, "shared-row-30", "shared-rows"));
    }

    #[gpui_kit::test]
    fn the_copy_button_and_a_double_click_copy_too(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        push("one", 1, &dir, cx);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("other".into()));
        list_dialog(cx);
        click(cx, "button-Copy", 1);
        wait_until(cx, |cx| clipboard_text(cx).as_deref() == Some("one"));
        assert_eq!(rows(cx), None);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("other".into()));
        list_dialog(cx);
        click(cx, "shared-row-0", 2);
        wait_until(cx, |cx| clipboard_text(cx).as_deref() == Some("one"));
        assert_eq!(rows(cx), None);
    }

    #[gpui_kit::test]
    fn cut_copies_the_item_and_then_deletes_it(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        push("first", 1, &dir, cx);
        std::thread::sleep(std::time::Duration::from_millis(2));
        push("second", 2, &dir, cx);
        let oldest = items(&dir)[0].clone();
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("other".into()));
        list_dialog(cx);
        click(cx, "button-Cut", 1);
        assert_eq!(progress(cx).as_deref(), Some("Cutting from test-host..."));
        assert_eq!(rows(cx), None, "the dialog closed");
        wait_until(cx, |cx| status(cx).as_deref() == Some("Cut from test-host"));
        assert_eq!(clipboard_text(cx).as_deref(), Some("second"));
        assert_eq!(items(&dir), [oldest], "the newest is gone on the host");
        // Alt-T from the list.
        list_dialog(cx);
        cx.simulate_keystrokes("alt-t");
        wait_until(cx, |cx| clipboard_text(cx).as_deref() == Some("first"));
        assert!(items(&dir).is_empty());
        let fm = file_manager(cx);
        let focused = cx.update(|window, cx| fm.read(cx).focus.is_focused(window));
        assert!(focused, "focus is back on the panels");
    }

    #[gpui_kit::test]
    fn the_newest_comes_first_and_del_removes(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        push("first", 1, &dir, cx);
        std::thread::sleep(std::time::Duration::from_millis(2));
        push("second", 2, &dir, cx);
        list_dialog(cx);
        assert_eq!(rows(cx), Some(2));
        cx.simulate_keystrokes("down");
        assert_eq!(highlight(cx), 1);
        cx.simulate_keystrokes("down");
        assert_eq!(highlight(cx), 0, "wraps");
        cx.simulate_keystrokes("end");
        assert_eq!(highlight(cx), 1);
        cx.simulate_keystrokes("home");
        assert_eq!(highlight(cx), 0);
        // Del on the newest, "second": "first" stays.
        let newest = items(&dir)[1].clone();
        cx.simulate_keystrokes("delete");
        assert_eq!(rows(cx), Some(1));
        wait_until(cx, |_| items(&dir).len() == 1);
        assert!(!items(&dir).contains(&newest));
        // Alt-D, the Delete button, on the last one: the dialog stays,
        // empty, with Copy and Delete off.
        cx.simulate_keystrokes("alt-d");
        wait_until(cx, |_| items(&dir).is_empty());
        assert_eq!(rows(cx), Some(0));
        assert!(cx.debug_bounds("shared-empty").is_some());
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(rows(cx), Some(0), "Enter copies nothing");
        cx.simulate_keystrokes("f3");
        assert_eq!(progress(cx), None, "F3 views nothing");
        cx.simulate_keystrokes("alt-t");
        assert_eq!(progress(cx), None, "Alt-T cuts nothing");
        assert_eq!(rows(cx), Some(0));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(rows(cx), None);
    }

    fn progress(cx: &mut VisualTestContext) -> Option<String> {
        file_manager(cx).read_with(cx, |this, _| this.shared.progress.clone().map(Into::into))
    }

    #[gpui_kit::test]
    fn the_status_line_says_what_runs_on_the_host(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        // Each step shows its word at once (the host answers later, on the
        // test clock's polls), kept through other commands.
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("text".into()));
        cx.simulate_keystrokes("ctrl-k ctrl-c");
        assert_eq!(
            progress(cx).as_deref(),
            Some("Pushing clipboard to test-host...")
        );
        cx.simulate_keystrokes("down");
        assert_eq!(
            progress(cx).as_deref(),
            Some("Pushing clipboard to test-host...")
        );
        assert!(cx.debug_bounds("status-shared").is_some());
        wait_until(cx, |cx| status(cx).is_some());
        assert_eq!(progress(cx), None);
        assert_eq!(status(cx).as_deref(), Some("Pushed clipboard to test-host"));
        assert_eq!(items(&dir).len(), 1);

        cx.simulate_keystrokes("ctrl-k ctrl-v");
        assert_eq!(
            progress(cx).as_deref(),
            Some("Reading the shared clipboard on test-host...")
        );
        wait_until(cx, |cx| rows(cx).is_some());
        assert_eq!(progress(cx), None);

        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(progress(cx).as_deref(), Some("Copying from test-host..."));
        wait_until(cx, |cx| {
            status(cx).as_deref() == Some("Copied from test-host")
        });
        assert_eq!(progress(cx), None);
    }

    #[gpui_kit::test]
    fn a_failed_step_takes_its_word_away(cx: &mut TestAppContext) {
        let (_tmp, _dir, cfg, cx) = with_host(cx);
        use_config(cfg.path(), "shared_clipboard = \"nowhere\"\n", cx);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("text".into()));
        cx.simulate_keystrokes("ctrl-k ctrl-c");
        assert_eq!(
            progress(cx).as_deref(),
            Some("Pushing clipboard to nowhere...")
        );
        wait_until(cx, dialog_open);
        assert_eq!(progress(cx), None);
        assert_eq!(status(cx), None);
    }

    #[gpui_kit::test]
    fn the_words_come_before_waiting_files(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        cx.simulate_keystrokes("end ctrl-c"); // files wait for Ctrl-V
        assert!(cx.debug_bounds("status-clipboard").is_some());
        cx.simulate_keystrokes("ctrl-k ctrl-c");
        assert!(cx.debug_bounds("status-shared").is_some());
        wait_until(cx, |_| items(&dir).len() == 1);
        wait_until(cx, |cx| status(cx).is_some());
        assert!(cx.debug_bounds("status-shared").is_some());
    }

    /// The viewer windows' files.
    fn viewed(cx: &mut VisualTestContext) -> Vec<std::path::PathBuf> {
        let viewers: Vec<_> = cx
            .windows()
            .into_iter()
            .filter_map(|w| crate::viewer_view::tests::viewer_in(w, cx))
            .collect();
        viewers
            .into_iter()
            .map(|viewer| viewer.read_with(cx, |v, _| v.path().to_path_buf()))
            .collect()
    }

    #[gpui_kit::test]
    fn f3_and_view_open_the_item_in_the_viewer(cx: &mut TestAppContext) {
        let (tmp, dir, _cfg, cx) = with_host(cx);
        let temp = tmp.path().join("viewer-tmp");
        file_manager(cx).update(cx, |this, _| this.temp_dir = Some(temp.clone()));
        push("line one\nline two", 1, &dir, cx);
        list_dialog(cx);
        cx.simulate_keystrokes("f3");
        assert_eq!(progress(cx).as_deref(), Some("Fetching from test-host..."));
        wait_until(cx, |cx| viewed(cx).len() == 1);
        assert_eq!(progress(cx), None);
        let file = viewed(cx)[0].clone();
        assert!(file.starts_with(&temp), "{file:?}: a private copy");
        assert_eq!(
            file.file_name().unwrap().to_str(),
            Some(items(&dir)[0].as_str())
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "line one\nline two"
        );
        // The dialog stays, for the next pick; Alt-V is View.
        assert_eq!(rows(cx), Some(1));
        cx.simulate_keystrokes("alt-v");
        wait_until(cx, |cx| viewed(cx).len() == 2);
        assert_eq!(rows(cx), Some(1));
    }

    #[gpui_kit::test]
    fn view_without_a_temp_folder_says_so(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        push("x", 1, &dir, cx);
        list_dialog(cx);
        cx.simulate_keystrokes("f3");
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
        wait_until(cx, |cx| progress(cx).is_none());
        assert!(viewed(cx).is_empty());
        // The error box is on top of the list.
        assert!(box_text(cx).contains("no folder for temporary files"));
    }

    #[gpui_kit::test]
    fn an_empty_clipboard_says_so(cx: &mut TestAppContext) {
        let (_tmp, _dir, _cfg, cx) = with_host(cx);
        cx.simulate_keystrokes("ctrl-k ctrl-v");
        wait_until(cx, dialog_open);
        assert!(box_text(cx).contains("The shared clipboard is empty"));
    }

    #[gpui_kit::test]
    fn the_dialog_tabs_from_the_list_to_the_buttons(cx: &mut TestAppContext) {
        let (_tmp, dir, _cfg, cx) = with_host(cx);
        push("x", 1, &dir, cx);
        list_dialog(cx);
        let named = file_manager(cx).read_with(cx, |this, cx| {
            vec![(
                "list",
                this.shared.dialog.as_ref().unwrap().focus_handle(cx),
            )]
        });
        use super::tab_order::{assert_focus, assert_order};
        assert_focus(cx, "list", &named);
        let order = [
            "button:View",
            "button:Delete",
            "button:Cut",
            "button:Close",
            "button:Copy",
            "list",
        ];
        assert_order(cx, "tab", &order, &named);
        let back = [
            "button:Copy",
            "button:Close",
            "button:Cut",
            "button:Delete",
            "button:View",
            "list",
        ];
        assert_order(cx, "shift-tab", &back, &named);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(rows(cx), None);
        let fm = file_manager(cx);
        let focused = cx.update(|window, cx| fm.read(cx).focus.is_focused(window));
        assert!(focused, "focus is back on the panels");
    }

    #[gpui_kit::test]
    fn ctrl_k_ctrl_c_pushes_from_a_viewer_and_errors_show_there(cx: &mut TestAppContext) {
        let (_tmp, dir, cfg, cx) = with_host(cx);
        let mut viewer_cx = super::themes::open_viewer(cx);
        viewer_cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("from F3".into()));
        viewer_cx.simulate_keystrokes("ctrl-k ctrl-c");
        wait_until(cx, |_| items(&dir).len() == 1);
        wait_until(cx, |cx| status(cx).is_some());
        // Without a host: the box opens in the viewer, not behind it.
        use_config(cfg.path(), "", cx);
        viewer_cx.simulate_keystrokes("ctrl-k ctrl-c");
        viewer_cx.run_until_parked();
        assert!(!dialog_open(cx));
        let in_viewer = viewer_cx.update(|window, cx| {
            use gpui_kit::component::WindowExt;
            window.has_active_dialog(cx)
        });
        assert!(in_viewer);
    }

    #[gpui_kit::test]
    fn an_unreachable_host_shows_sshs_words(cx: &mut TestAppContext) {
        let (_tmp, _dir, cfg, cx) = with_host(cx);
        use_config(cfg.path(), "shared_clipboard = \"nowhere\"\n", cx);
        cx.simulate_keystrokes("ctrl-k ctrl-v");
        wait_until(cx, dialog_open);
        let text = box_text(cx);
        assert!(
            text.contains("Could not resolve hostname nowhere"),
            "{text}"
        );
    }
}

mod free_space {
    use super::*;

    /// No real disk has this.
    const SPACE: u64 = 1;

    fn space(commander: &Entity<Commander>, side: Side, cx: &VisualTestContext) -> Option<u64> {
        commander.read_with(cx, |c, _| c.panel(side).free_space())
    }

    /// Shows `SPACE` in every panel on `dir`.
    fn fake(commander: &Entity<Commander>, dir: &std::path::Path, cx: &mut VisualTestContext) {
        commander.update(cx, |c, cx| {
            assert!(c.set_free_space(dir, Some(SPACE)));
            cx.notify();
        });
        assert_eq!(space(commander, Side::Left, cx), Some(SPACE));
    }

    #[gpui_kit::test]
    fn both_footers_show_it_at_the_right(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open(cx);
        for side in ["left", "right"] {
            let space = bounds(cx, format!("space-{side}")).expect(side);
            let list = bounds(cx, format!("list-{side}")).unwrap();
            assert!(space.top() >= list.bottom(), "in the footer");
            assert_eq!(space.right(), list.right() - gpui_kit::px(10.0));
        }
    }

    #[gpui_kit::test]
    fn not_inside_an_archive(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = archive_browsing::inside_zip(cx);
        assert!(bounds(cx, "space-left".into()).is_none());
        assert!(bounds(cx, "space-right".into()).is_some());
        cx.simulate_keystrokes("backspace");
        assert!(bounds(cx, "space-left".into()).is_some(), "left it");
    }

    #[gpui_kit::test]
    fn not_on_a_remote_folder(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = remote_folders::on_remote(cx);
        assert!(bounds(cx, "space-left".into()).is_none());
        // Nor after a focus, which asks for the right side only.
        activate(cx);
        assert!(bounds(cx, "space-left".into()).is_none());
        assert!(bounds(cx, "space-right".into()).is_some());
    }

    #[gpui_kit::test]
    fn a_reload_and_a_file_operation_bring_it_up_to_date(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        use_fake_trash(cx);
        fake(&commander, tmp.path(), cx);
        cx.simulate_keystrokes("ctrl-r");
        assert_ne!(space(&commander, Side::Left, cx), Some(SPACE));
        fake(&commander, tmp.path(), cx);
        cx.simulate_keystrokes("end f8 enter");
        wait_until(cx, |cx| !job_running(cx));
        for side in [Side::Left, Side::Right] {
            assert!(space(&commander, side, cx).is_some_and(|s| s != SPACE));
        }
    }

    #[gpui_kit::test]
    fn activating_the_window_asks_again(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        fake(&commander, tmp.path(), cx);
        activate(cx);
        assert!(space(&commander, Side::Left, cx).is_some_and(|s| s != SPACE));
    }

    /// As in the app: on a thread, without reading the folder again.
    #[gpui_kit::test]
    fn the_thread_started_on_activation_reports_back(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        file_manager(cx).update(cx, |this, _| this.load = Some(loads::spawn_load));
        std::fs::write(tmp.path().join("new"), b"").unwrap();
        fake(&commander, tmp.path(), cx);
        activate(cx);
        wait_until(cx, |cx| {
            space(&commander, Side::Left, cx).is_some_and(|s| s != SPACE)
        });
        let names = labels(&commander, Side::Left, cx);
        assert!(!names.contains(&"new".to_owned()), "{names:?}");
        file_manager(cx).read_with(cx, |this, _| assert!(!this.space.is_polling()));
    }

    /// A lookup hanging on a dead mount gets no second thread, and holds up
    /// no other folder's.
    #[gpui_kit::test]
    fn a_hanging_lookup_is_not_started_again(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = open(cx);
        cx.simulate_keystrokes("tab down enter");
        let a = tmp.path().join("a");
        assert_eq!(path(&commander, Side::Right, cx), a);
        fake(&commander, tmp.path(), cx);
        commander.update(cx, |c, _| assert!(c.set_free_space(&a, Some(SPACE))));
        let hold = file_manager(cx).update(cx, |this, _| {
            this.load = Some(loads::spawn_load);
            this.space.hold(tmp.path().to_path_buf())
        });
        activate(cx);
        wait_until(cx, |cx| space(&commander, Side::Right, cx) != Some(SPACE));
        assert_eq!(space(&commander, Side::Left, cx), Some(SPACE), "hanging");
        let answer = 3;
        hold.send(Some(answer)).unwrap();
        wait_until(cx, |cx| space(&commander, Side::Left, cx) == Some(answer));
    }
}

mod drag_and_drop {
    use super::*;
    use gpui_kit::{ExternalPaths, FileDropEvent, Modifiers, MouseButton};

    /// `open`'s window with drag and drop on (macOS's), and a folder of
    /// another app's with files `x` and `y`.
    fn open_dnd(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        tempfile::TempDir,
        Entity<Commander>,
        &mut VisualTestContext,
    ) {
        let (tmp, commander, cx) = open(cx);
        file_manager(cx).update(cx, |this, cx| this.set_drag_and_drop(true, cx));
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("x"), b"x").unwrap();
        std::fs::write(outside.path().join("y"), b"y").unwrap();
        (tmp, outside, commander, cx)
    }

    /// Another app's files dragged over `selector`, not dropped yet.
    fn drag_over(cx: &mut VisualTestContext, selector: &str, paths: Vec<PathBuf>) {
        let position = center(cx, selector);
        cx.simulate_event(FileDropEvent::Entered {
            position,
            paths: ExternalPaths(paths.into()),
        });
        cx.simulate_event(FileDropEvent::Pending { position });
        cx.run_until_parked();
    }

    /// Another app's files dropped on `selector`.
    fn drop_on(cx: &mut VisualTestContext, selector: &str, paths: Vec<PathBuf>) {
        drag_over(cx, selector, paths);
        let position = center(cx, selector);
        cx.simulate_event(FileDropEvent::Submit { position });
        cx.run_until_parked();
    }

    fn drop_target(cx: &mut VisualTestContext, side: Side) -> (bool, Option<usize>) {
        let view = file_manager(cx);
        let panel = view.read_with(cx, |this, _| match side {
            Side::Left => this.left.clone(),
            Side::Right => this.right.clone(),
        });
        panel.read_with(cx, |panel, _| panel.drop_target())
    }

    #[gpui_kit::test]
    fn files_dropped_on_a_panel_are_copied_into_its_folder(cx: &mut TestAppContext) {
        let (tmp, outside, commander, cx) = open_dnd(cx);
        // On `f`, a file: the panel's folder.
        drop_on(
            cx,
            "row-right-3",
            vec![outside.path().join("x"), outside.path().join("y")],
        );
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("x")).unwrap(), b"x");
        assert_eq!(std::fs::read(tmp.path().join("y")).unwrap(), b"y");
        assert!(outside.path().join("x").exists(), "copied, never moved");
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Right));
        assert!(!dialog_open(cx));
    }

    #[gpui_kit::test]
    fn files_dropped_on_a_folder_row_go_into_that_folder(cx: &mut TestAppContext) {
        let (tmp, outside, _commander, cx) = open_dnd(cx);
        drop_on(cx, "row-left-2", vec![outside.path().join("x")]);
        wait_until(cx, |cx| !job_running(cx));
        assert_eq!(std::fs::read(tmp.path().join("b/x")).unwrap(), b"x");
        assert!(!tmp.path().join("x").exists());
    }

    #[gpui_kit::test]
    fn the_folder_row_or_else_the_panel_shows_where_files_go(cx: &mut TestAppContext) {
        let (_tmp, outside, _commander, cx) = open_dnd(cx);
        let paths = vec![outside.path().join("x")];
        drag_over(cx, "row-left-1", paths.clone());
        assert_eq!(drop_target(cx, Side::Left), (true, Some(1)));
        assert_eq!(drop_target(cx, Side::Right), (false, None));
        // A file row: the panel's folder.
        let position = center(cx, "row-right-3");
        cx.simulate_event(FileDropEvent::Pending { position });
        cx.run_until_parked();
        assert_eq!(drop_target(cx, Side::Left), (false, None));
        assert_eq!(drop_target(cx, Side::Right), (true, None));
        // Gone from the window: nothing lit.
        cx.simulate_event(FileDropEvent::Exited);
        cx.run_until_parked();
        assert_eq!(drop_target(cx, Side::Right), (false, None));
    }

    #[gpui_kit::test]
    fn nothing_is_dropped_under_a_dialog(cx: &mut TestAppContext) {
        let (tmp, outside, _commander, cx) = open_dnd(cx);
        cx.simulate_keystrokes("f7");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        drop_on(cx, "row-left-3", vec![outside.path().join("x")]);
        assert!(!job_running(cx));
        assert!(!tmp.path().join("x").exists());
    }

    #[gpui_kit::test]
    fn a_complete_drop_keeps_the_selection_there(cx: &mut TestAppContext) {
        let (tmp, outside, commander, cx) = open_dnd(cx);
        // Keys last: gpui's own drop handling would ignore the drop.
        cx.simulate_keystrokes("down space");
        drop_on(cx, "row-left-3", vec![outside.path().join("x")]);
        wait_until(cx, |cx| !job_running(cx));
        assert!(tmp.path().join("x").exists());
        assert_eq!(selected(&commander, Side::Left, cx), ["a"]);
    }

    #[gpui_kit::test]
    fn one_file_dropped_into_its_own_folder_asks_for_a_name(cx: &mut TestAppContext) {
        let (tmp, _outside, _commander, cx) = open_dnd(cx);
        drop_on(cx, "row-left-3", vec![tmp.path().join("f")]);
        assert!(dialog_open(cx), "Shift-F5's prompt");
        assert!(!job_running(cx));
    }

    #[gpui_kit::test]
    fn nothing_is_dropped_into_an_archive(cx: &mut TestAppContext) {
        let (tmp, commander, cx) = super::archive_browsing::inside_zip(cx);
        file_manager(cx).update(cx, |this, cx| this.set_drag_and_drop(true, cx));
        std::fs::write(tmp.path().join("x"), b"x").unwrap();
        // The right panel is in `a`: the zip is on the left.
        commander.update(cx, |c, _| c.execute(Command::Focus(Side::Right)));
        drop_on(cx, "row-left-0", vec![tmp.path().join("x")]);
        assert!(box_text(cx).starts_with("Inside an archive\n"));
        assert!(!job_running(cx));
        commander.read_with(cx, |c, _| assert_eq!(c.active(), Side::Left));
    }

    #[gpui_kit::test]
    fn without_drag_and_drop_a_drop_says_so(cx: &mut TestAppContext) {
        let (tmp, outside, _commander, cx) = open_dnd(cx);
        file_manager(cx).update(cx, |this, cx| this.set_drag_and_drop(false, cx));
        drag_over(cx, "row-left-1", vec![outside.path().join("x")]);
        let position = center(cx, "row-left-1");
        cx.simulate_event(FileDropEvent::Submit { position });
        cx.run_until_parked();
        assert_eq!(
            box_text(cx),
            "Drag and drop\nDrag and drop works only on macOS for now."
        );
        assert!(!job_running(cx));
        assert!(!tmp.path().join("a/x").exists());
    }

    fn has_drag(cx: &mut VisualTestContext) -> bool {
        cx.update(|_, cx| cx.has_active_drag())
    }

    /// Presses on `selector` and moves the mouse past the drag threshold.
    fn start_drag(cx: &mut VisualTestContext, selector: &str) {
        let start = center(cx, selector);
        let modifiers = Modifiers::default();
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        let moved = gpui_kit::point(start.x + gpui_kit::px(20.0), start.y);
        cx.simulate_mouse_move(moved, MouseButton::Left, modifiers);
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_row_drags_but_not_dot_dot_and_not_without_drag_and_drop(cx: &mut TestAppContext) {
        let (_tmp, _outside, _commander, cx) = open_dnd(cx);
        start_drag(cx, "row-left-3");
        assert!(has_drag(cx));
        // Released on the other panel: nothing between our own panels.
        let target = center(cx, "row-right-1");
        cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert!(!has_drag(cx));
        assert!(!job_running(cx));
        assert!(!dialog_open(cx));

        start_drag(cx, "row-left-0");
        assert!(!has_drag(cx), "..");
        let up = center(cx, "row-left-0");
        cx.simulate_mouse_up(up, MouseButton::Left, Modifiers::default());

        file_manager(cx).update(cx, |this, cx| this.set_drag_and_drop(false, cx));
        start_drag(cx, "row-left-3");
        assert!(!has_drag(cx));
    }

    #[gpui_kit::test]
    fn nothing_drags_out_of_an_archive(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = super::archive_browsing::inside_zip(cx);
        file_manager(cx).update(cx, |this, cx| this.set_drag_and_drop(true, cx));
        start_drag(cx, "row-left-1");
        assert!(!has_drag(cx));
    }
}

mod own_title_bar {
    use super::*;
    use crate::title_bar::{Act, Acts, Drawn};

    /// Ours, between the title bar and the tabs: on Linux only, where the
    /// app itself never draws both.
    const HEIGHT_OF_MENU_BAR: f32 = if cfg!(target_os = "macos") { 0.0 } else { 24.0 };

    fn open_with_bar(
        drawn: bool,
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Commander>, &mut VisualTestContext) {
        cx.update(|cx| cx.set_global(Drawn(drawn)));
        open(cx)
    }

    #[gpui_kit::test]
    fn the_panels_lie_below_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open_with_bar(false, cx);
        assert!(bounds(cx, "title-bar".into()).is_none());
        let before = bounds(cx, "tab-left-0".into()).unwrap().top();

        cx.update(|window, cx| {
            cx.set_global(Drawn(true));
            window.refresh();
        });
        cx.run_until_parked();
        let bar = bounds(cx, "title-bar".into()).unwrap();
        let window = cx.update(|window, _| window.viewport_size());
        assert_eq!((bar.top(), bar.size.height), (px(0.0), px(34.0)));
        assert_eq!(bar.size.width, window.width);
        // The tabs start right at its end (else 6 px and 4 px below the
        // top), so the traffic lights have the same room above and below.
        assert_eq!(before, px(HEIGHT_OF_MENU_BAR + 6.0 + 4.0));
        let after = bounds(cx, "tab-left-0".into()).unwrap().top();
        assert_eq!(after, px(HEIGHT_OF_MENU_BAR) + bar.bottom());

        // The traffic lights don't zoom, so neither does the bar.
        cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-= ctrl-=");
        let bar = bounds(cx, "title-bar".into()).unwrap();
        assert_eq!(bar.size.height, px(34.0));
        let zoomed = bounds(cx, "tab-left-0".into()).unwrap().top();
        assert_eq!(zoomed, px(HEIGHT_OF_MENU_BAR * 1.25) + bar.bottom());
    }

    #[gpui_kit::test]
    fn a_long_title_stays_clear_of_the_traffic_lights(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open_with_bar(true, cx);
        cx.simulate_resize(gpui_kit::size(px(220.0), px(400.0)));
        let bar = bounds(cx, "title-bar".into()).unwrap();
        let text = bounds(cx, "title-bar-text".into()).unwrap();
        assert!(text.left() >= bar.left() + px(80.0), "{text:?}");
        assert!(text.right() <= bar.right() - px(80.0), "{text:?}");
    }

    #[gpui_kit::test]
    fn a_long_popup_stays_below_it(cx: &mut TestAppContext) {
        let (tmp, _commander, cx) = open_with_bar(true, cx);
        let places: Vec<_> = (0..60)
            .map(|i| yagni_commander_core::mounts::Place {
                label: format!("m{i}"),
                path: tmp.path().join(format!("m{i}")),
            })
            .collect();
        file_manager(cx).update(cx, |this, _| this.places = Some(places));
        cx.simulate_resize(gpui_kit::size(px(1000.0), px(400.0)));
        cx.simulate_keystrokes("alt-f1");
        assert!(inside_window(cx, "mounts-popup"));
        let popup = bounds(cx, "mounts-popup".into()).unwrap();
        assert!(popup.top() >= px(34.0), "{popup:?}");
    }

    fn press(cx: &mut VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>, clicks: usize) {
        cx.simulate_event(gpui_kit::MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: clicks,
            first_mouse: false,
        });
    }

    fn acts(cx: &mut VisualTestContext) -> Vec<Act> {
        cx.update(|_, cx| std::mem::take(&mut cx.default_global::<Acts>().0))
    }

    /// Double click, drag, and a plain click with moves around it.
    fn check_mouse(cx: &mut VisualTestContext) {
        let (left, none) = (MouseButton::Left, Modifiers::none());
        let at = center(cx, "title-bar");
        let to = at + gpui_kit::point(px(5.0), px(60.0));
        press(cx, at, 1);
        cx.simulate_mouse_up(at, left, none);
        cx.simulate_mouse_move(to, None, none);
        assert_eq!(acts(cx), [], "a click");
        press(cx, at, 2);
        cx.simulate_mouse_move(to, left, none);
        cx.simulate_mouse_up(to, left, none);
        assert_eq!(acts(cx), [Act::DoubleClick]);
        press(cx, at, 1);
        cx.simulate_mouse_move(to, left, none);
        cx.simulate_mouse_move(at, left, none);
        cx.simulate_mouse_up(at, left, none);
        assert_eq!(acts(cx), [Act::Move], "one drag");
        // Down below the strip: not the window's, also when dragged onto it.
        press(cx, to, 2);
        cx.simulate_mouse_move(at, left, none);
        cx.simulate_mouse_up(at, left, none);
        assert_eq!(acts(cx), []);
    }

    #[gpui_kit::test]
    fn a_drag_moves_the_window_and_a_double_click_zooms_it(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open_with_bar(true, cx);
        check_mouse(cx);
    }

    #[gpui_kit::test]
    fn it_works_under_an_open_dialog_which_stays(cx: &mut TestAppContext) {
        let (_tmp, _commander, cx) = open_with_bar(true, cx);
        cx.simulate_keystrokes("f7");
        cx.run_until_parked();
        assert!(dialog_open(cx));
        let (at, none) = (center(cx, "title-bar"), Modifiers::none());
        press(cx, at, 2);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        assert_eq!(acts(cx), [Act::DoubleClick]);
        press(cx, at, 1);
        cx.simulate_mouse_move(
            at + gpui_kit::point(px(9.0), px(0.0)),
            MouseButton::Left,
            none,
        );
        assert_eq!(acts(cx), [Act::Move]);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        cx.run_until_parked();
        assert!(dialog_open(cx));
    }
}
