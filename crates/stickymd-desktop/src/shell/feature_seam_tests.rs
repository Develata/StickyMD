//! Where two features meet: what one of them leaves behind is not disturbed by the next. Keys,
//! presses, IME and focus events go through the real handlers.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-find-replace
//! plan_ref: docs/plan/07_editor_and_ime.md#common-editing
//! plan_ref: docs/plan/06_markdown_math_rendering.md#reading-position

use stickymd_app::config::ViewMode;
use stickymd_app::instruction::AppIntent;
use stickymd_core::Selection;
use winit::dpi::PhysicalPosition;
use winit::event::Ime;
use winit::keyboard::{KeyCode, ModifiersState};

use super::common_editing_tests::{clocked, drawn, over, press_at, release, split_with_preview};
use super::headless_tests::HeadlessApp;
use super::keyboard_owner_tests::{
    commit_in_note, compose_in_note, in_view, note, plain, press_key,
};
use crate::controls::ControlId;
use crate::scroll::ScrollPane;
use crate::search::SearchHit;

const CTRL: ModifiersState = ModifiersState::CONTROL;

fn press_panel(app: &mut HeadlessApp, wanted: SearchHit) {
    let layout = app.search_layout().unwrap();
    let pane = app.view_geometry().unwrap().source.unwrap();
    let replace = app.app.search.replace_visible;
    let at = (0..pane.height.min(200))
        .step_by(4)
        .flat_map(|y| (0..pane.width).step_by(4).map(move |x| (x, y)))
        .map(|(x, y)| (f64::from(pane.x + x), f64::from(pane.y + y)))
        .find(|(x, y)| layout.hit(PhysicalPosition::new(*x, *y), replace) == Some(wanted))
        .expect("the button is drawn");
    press_at(app, at);
    release(app);
}

fn rows() -> String {
    (0..200).map(|row| format!("row {row} a\n")).collect()
}

/// The panel is open on "a" with its first match active; the user then pressed the note, selected
/// a word far below and took the keyboard back to the panel.
fn handed_back(replace: bool) -> (HeadlessApp, Selection) {
    let text = rows();
    let mut app = drawn(in_view(&text, ViewMode::Source));
    app.app.editor.selection = Selection::new(6, 7);
    let open = if replace {
        KeyCode::KeyH
    } else {
        KeyCode::KeyF
    };
    press_key(&mut app, CTRL, open, None);
    assert_eq!(app.app.search.query, "a");
    assert_eq!(app.app.search.match_summary().0, 1);
    app.yield_search_keyboard();
    app.scroll_pane_by(ScrollPane::Source, 1_500.0);
    let start = text.find("row 90").unwrap();
    let chosen = Selection::new(start, start + 3);
    app.app.editor.selection = chosen;
    press_key(&mut app, CTRL, KeyCode::KeyF, None);
    assert!(app.app.search.has_keyboard());
    assert_eq!(app.app.editor.selection, chosen);
    (app, chosen)
}

/// Only a search that ran again, or navigation, selects a match in the note: what merely moves
/// inside the panel leaves the note's selection and viewport alone.
#[test]
fn what_leaves_the_query_alone_leaves_the_note_alone() {
    type Step = fn(&mut HeadlessApp);
    let steps: [(&str, Step); 9] = [
        ("Tab", |app| plain(app, KeyCode::Tab, None)),
        ("Left", |app| plain(app, KeyCode::ArrowLeft, None)),
        ("Right", |app| plain(app, KeyCode::ArrowRight, None)),
        ("Backspace with nothing before it", |app| {
            plain(app, KeyCode::ArrowLeft, None);
            plain(app, KeyCode::Backspace, None);
        }),
        ("Delete with nothing after it", |app| {
            plain(app, KeyCode::ArrowRight, None);
            plain(app, KeyCode::Delete, None);
        }),
        ("IME on", |app| app.handle_ime(Ime::Enabled)),
        ("IME off", |app| app.handle_ime(Ime::Disabled)),
        ("a composition", |app| {
            app.handle_ime(Ime::Preedit("ni".into(), Some((0, 2))));
        }),
        ("a cancelled composition", |app| {
            app.handle_ime(Ime::Preedit("ni".into(), Some((0, 2))));
            app.handle_ime(Ime::Preedit(String::new(), None));
        }),
    ];
    for (name, step) in steps {
        let (mut app, chosen) = handed_back(false);
        let scroll = app.projection.as_ref().unwrap().scroll();
        assert!(scroll.line > 0);
        step(&mut app);
        assert_eq!(app.app.search.query, "a", "{name}");
        assert_eq!(app.app.editor.selection, chosen, "{name}");
        assert_eq!(app.projection.as_ref().unwrap().scroll(), scroll, "{name}");
    }
    // The replacement field is not the search either.
    let (mut app, chosen) = handed_back(true);
    plain(&mut app, KeyCode::KeyB, Some("b"));
    app.handle_ime(Ime::Commit("c".into()));
    assert_eq!(app.app.search.replacement, "bc");
    assert_eq!(app.app.editor.selection, chosen);
}

/// An edited query is a new search: its match is selected, looked for from the user's selection on.
#[test]
fn an_edited_query_selects_its_match_from_the_users_selection_on() {
    let edits: [fn(&mut HeadlessApp); 2] = [
        |app| plain(app, KeyCode::KeyR, Some("r")),
        |app| app.handle_ime(Ime::Commit("r".into())),
    ];
    for edit in edits {
        let (mut app, chosen) = handed_back(false);
        edit(&mut app);
        assert_eq!(app.app.search.query, "r", "the marked query is replaced");
        assert_eq!(
            app.app.editor.selection,
            Selection::new(chosen.start(), chosen.start() + 1)
        );
    }
}

/// The case button pressed while the note has the keyboard searches from the user's selection,
/// as the same switch does from the panel's keyboard.
#[test]
fn the_case_button_searches_from_where_the_user_is() {
    let ways: [fn(&mut HeadlessApp); 2] = [
        |app| {
            press_key(app, CTRL, KeyCode::KeyF, None);
            press_key(app, ModifiersState::ALT, KeyCode::KeyC, None);
        },
        |app| press_panel(app, SearchHit::ToggleCase),
    ];
    for (way, press) in ways.into_iter().enumerate() {
        let mut app = drawn(in_view("a b A b a", ViewMode::Source));
        app.app.editor.selection = Selection::new(0, 1);
        press_key(&mut app, CTRL, KeyCode::KeyF, None);
        assert_eq!(app.app.search.match_summary().1, 3);
        app.yield_search_keyboard();
        app.app.editor.selection = Selection::caret(6);
        press(&mut app);
        assert!(app.app.search.has_keyboard(), "{way}");
        assert_eq!(app.app.search.match_summary().1, 2, "{way}");
        assert_eq!(app.app.editor.selection, Selection::new(8, 9), "{way}");
    }
}

/// Losing and regaining the focus is no caret movement: the note stays where it was scrolled to,
/// and so does the other pane.
#[test]
fn a_focus_change_leaves_the_viewport_where_it_is() {
    for split in [false, true] {
        let mut app = if split {
            split_with_preview(&rows()).0
        } else {
            drawn(in_view(&rows(), ViewMode::Source))
        };
        app.app.editor.selection = Selection::caret(0);
        app.scroll_pane_by(ScrollPane::Source, 1_500.0);
        let source = app.projection.as_ref().unwrap().scroll();
        let preview = app.preview_scroll_y;
        assert!(source.line > 0);
        app.apply_focus_change(false);
        // macOS reports the IME off after the window lost the focus.
        app.handle_ime(Ime::Disabled);
        app.apply_focus_change(true);
        app.handle_ime(Ime::Enabled);
        assert_eq!(
            app.projection.as_ref().unwrap().scroll(),
            source,
            "split {split}"
        );
        assert_eq!(app.preview_scroll_y, preview, "split {split}");
        // What is composed or typed, and a caret movement, still bring the caret into view.
        let reveals: [fn(&mut HeadlessApp); 3] = [
            |app| {
                app.handle_ime(Ime::Preedit("ni".into(), Some((0, 2))));
                app.handle_ime(Ime::Preedit(String::new(), None));
            },
            |app| plain(app, KeyCode::ArrowRight, None),
            |app| plain(app, KeyCode::KeyZ, Some("z")),
        ];
        for reveal in reveals {
            app.scroll_pane_by(ScrollPane::Source, 1_500.0);
            assert!(app.projection.as_ref().unwrap().scroll().line > 0);
            reveal(&mut app);
            assert_eq!(app.projection.as_ref().unwrap().scroll().line, 0);
        }
    }
}

/// The column Up and Down aim for belongs to the last vertical movement: a match or Select All
/// starts a new one. Digits share one width, so a column is one place on every line.
#[test]
fn a_new_selection_forgets_the_column_of_the_last_vertical_move() {
    let text = "0000000000\n0000000000\n1000000000\n0000000000\n0000000000";
    // Down from column 9 remembers that column; `select` then puts the selection elsewhere.
    let after = |select: fn(&mut HeadlessApp), key: KeyCode| {
        let mut app = drawn(in_view(text, ViewMode::Source));
        app.app.editor.selection = Selection::caret(9);
        plain(&mut app, KeyCode::ArrowDown, None);
        assert_eq!(app.app.editor.selection, Selection::caret(20));
        select(&mut app);
        plain(&mut app, key, None);
        app.app.editor.selection.active.byte
    };
    let opened = |app: &mut HeadlessApp| {
        press_key(app, CTRL, KeyCode::KeyF, None);
        plain(app, KeyCode::Digit1, Some("1"));
        app.close_search();
        assert_eq!(app.app.editor.selection, Selection::new(22, 23));
    };
    // "1" ends one column in, and so does the caret on the line below.
    assert_eq!(after(opened, KeyCode::ArrowDown), 34);
    let navigated = |app: &mut HeadlessApp| {
        press_key(app, CTRL, KeyCode::KeyF, None);
        plain(app, KeyCode::Digit1, Some("1"));
        app.yield_search_keyboard();
        app.app.editor.selection = Selection::caret(9);
        plain(app, KeyCode::ArrowDown, None);
        plain(app, KeyCode::F3, None);
        assert_eq!(app.app.editor.selection, Selection::new(22, 23));
    };
    assert_eq!(after(navigated, KeyCode::ArrowDown), 34);
    // Select All ends at column 10 of the last line.
    let all = |app: &mut HeadlessApp| press_key(app, CTRL, KeyCode::KeyA, None);
    assert_eq!(after(all, KeyCode::ArrowUp), 43);
}

/// A drag starts a new column as well, even one that goes on after a vertical key.
#[test]
fn a_drag_forgets_the_column_too() {
    let mut app = drawn(in_view("0000000000\n0000000000", ViewMode::Source));
    let at = |app: &mut HeadlessApp, byte| super::common_editing_tests::over(app, byte);
    let start = at(&mut app, 9);
    press_at(&mut app, start);
    plain(&mut app, KeyCode::ArrowDown, None);
    assert!(app.app.editor.preferred_x().is_some());
    let to = at(&mut app, 3);
    app.extend_source_selection(to.into());
    assert_eq!(app.app.editor.preferred_x(), None);
    release(&mut app);
}

/// Consecutive Backspaces are one undo step, as typing is, and undoing them leaves the caret where
/// it was rather than the restored text selected (plan 07 #undo-grouping).
#[test]
fn deleted_characters_come_back_together_and_unselected() {
    for (key, caret) in [(KeyCode::Backspace, 6), (KeyCode::Delete, 3)] {
        let (mut app, clock) = clocked("abcdefghi");
        app.app.editor.selection = Selection::caret(caret);
        for step in 0..3 {
            clock.set(1_000 + step * 100);
            plain(&mut app, key, None);
        }
        assert_eq!(note(&app), "abcghi", "{key:?}");
        app.dispatch(AppIntent::Undo);
        assert_eq!(note(&app), "abcdefghi", "{key:?}");
        assert_eq!(app.app.editor.selection, Selection::caret(caret), "{key:?}");
        app.dispatch(AppIntent::Redo);
        assert_eq!(note(&app), "abcghi", "{key:?}");
        assert_eq!(app.app.editor.selection, Selection::caret(3), "{key:?}");
    }
    // A deleted word is a step of its own, and comes back unselected too.
    let (mut app, _) = clocked("one two");
    app.app.editor.selection = Selection::caret(7);
    press_key(&mut app, CTRL, KeyCode::Backspace, None);
    assert_eq!(note(&app), "one ");
    app.dispatch(AppIntent::Undo);
    assert_eq!(note(&app), "one two");
    assert_eq!(app.app.editor.selection, Selection::caret(7));
    // Text the user had selected comes back selected.
    let (mut app, _) = clocked("one two");
    app.app.editor.selection = Selection::new(4, 7);
    plain(&mut app, KeyCode::Backspace, None);
    app.dispatch(AppIntent::Undo);
    assert_eq!(app.app.editor.selection, Selection::new(4, 7));
}

/// The math button changes the note under a composition: the commit lands at the caret and replaces
/// nothing, though the composition had begun over selected text.
#[test]
fn a_composition_commits_at_the_caret_the_change_left() {
    for (selected, committed) in [
        (Selection::caret(6), "$x$ 你abc"),
        (Selection::new(0, 9), "$x$ abc你"),
    ] {
        let mut app = drawn(in_view(r"\(x\) abc", ViewMode::Source));
        app.app.editor.selection = selected;
        compose_in_note(&mut app);
        let button = app
            .control_layout
            .as_ref()
            .unwrap()
            .rect(ControlId::ConvertMath);
        press_at(
            &mut app,
            (
                button.x + button.width / 2.0,
                button.y + button.height / 2.0,
            ),
        );
        release(&mut app);
        assert_eq!(note(&app), "$x$ abc");
        assert!(app.app.editor.is_composing());
        commit_in_note(&mut app, "你");
        assert_eq!(note(&app), committed);
        app.dispatch(AppIntent::Undo);
        assert_eq!(note(&app), "$x$ abc");
    }
}

/// Select all is a caret key like the others: a composition keeps it, and the commit replaces what
/// was selected when it began.
#[test]
fn select_all_during_a_composition_does_not_widen_what_it_replaces() {
    for (selected, committed) in [
        (Selection::new(4, 7), "one 你 three"),
        (Selection::caret(4), "one 你two three"),
    ] {
        let mut app = drawn(in_view("one two three", ViewMode::Source));
        app.app.editor.selection = selected;
        compose_in_note(&mut app);
        press_key(&mut app, CTRL, KeyCode::KeyA, None);
        assert!(app.app.editor.is_composing());
        commit_in_note(&mut app, "你");
        assert_eq!(note(&app), committed);
        app.dispatch(AppIntent::Undo);
        assert_eq!(note(&app), "one two three");
        // Without a composition the key selects the note again.
        press_key(&mut app, CTRL, KeyCode::KeyA, None);
        assert_eq!(app.app.editor.selection, Selection::new(0, 13));
    }
}

/// A drag still held when a composition begins selects nothing more until it ends, so the commit
/// replaces what was selected when it began.
#[test]
fn a_drag_held_into_a_composition_does_not_widen_what_it_replaces() {
    let (mut app, _clock) = clocked("one two three");
    let start = over(&mut app, 4);
    press_at(&mut app, (start.0 - 2.5, start.1));
    let end = over(&mut app, 7);
    app.handle_cursor_moved((end.0 - 2.5, end.1).into());
    assert_eq!(app.app.editor.selection, Selection::new(4, 7));
    compose_in_note(&mut app);
    let further = over(&mut app, 11);
    app.handle_cursor_moved(further.into());
    commit_in_note(&mut app, "你");
    assert_eq!(note(&app), "one 你 three");
    release(&mut app);
    app.dispatch(AppIntent::Undo);
    assert_eq!(note(&app), "one two three");
}
