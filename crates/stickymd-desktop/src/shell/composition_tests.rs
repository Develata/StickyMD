//! Leaving a composition in the note keeps its text there, once, where it was, and the press that
//! ended it still does what a press does. Presses, focus and IME events go through the real
//! handlers.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#composition-kept

use stickymd_app::config::ViewMode;
use stickymd_app::execution::IoCompletion;
use stickymd_app::flow::window::state::WindowEffect;
use stickymd_app::instruction::AppIntent;
use stickymd_app::ports::AssetReconcileReport;
use stickymd_core::{Generation, Selection};
use stickymd_render::preview::PreviewSelection;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, Ime, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

use super::common_editing_tests::{clocked, drawn, over, press_at, release, split_with_preview};
use super::headless_tests::{HeadlessApp, offer_recovery, receipt_fixture, saves};
use super::keyboard_owner_tests::{commit_in_note, in_view, note, plain, press_key, shown};
use super::presentation::PendingRedraw;
use crate::scroll::ScrollPane;
use crate::testing::HostCall;

const COMPOSED: &str = "ni'hao";

fn compose(app: &mut HeadlessApp) {
    app.handle_ime(Ime::Enabled);
    app.handle_ime(Ime::Preedit(COMPOSED.into(), Some((6, 6))));
    assert!(app.app.editor.is_composing());
}

/// `text` in Source with its composition over `replaced`.
fn composing(text: &str, replaced: Selection) -> HeadlessApp {
    let mut app = drawn(in_view(text, ViewMode::Source));
    app.app.editor.selection = replaced;
    compose(&mut app);
    app
}

fn generation(app: &HeadlessApp) -> u64 {
    app.app.coordinator().view().generation.value()
}

fn discards(app: &HeadlessApp) -> usize {
    let calls = app.host.calls.borrow();
    calls
        .iter()
        .filter(|call| **call == HostCall::CompositionDiscarded)
        .count()
}

fn undo(app: &mut HeadlessApp) {
    press_key(app, ModifiersState::CONTROL, KeyCode::KeyZ, None);
}

/// What an input method may still send once it was told to give the composition up.
fn late_events(app: &mut HeadlessApp) {
    app.handle_ime(Ime::Preedit(String::new(), None));
    app.handle_ime(Ime::Commit(COMPOSED.into()));
    app.handle_ime(Ime::Disabled);
    app.handle_ime(Ime::Commit("你好".into()));
}

/// The window position just after the caret at `byte`, nearer to it than to the next boundary
/// whatever the width of the character there.
fn beside(app: &mut HeadlessApp, byte: usize) -> (f64, f64) {
    let (x, y) = over(app, byte);
    (x - 2.5, y)
}

/// The window position of `(x, y)` in the Source pane.
fn in_source(app: &HeadlessApp, x: f32, y: f32) -> (f64, f64) {
    let pane = app.view_geometry().unwrap().source.unwrap();
    (
        f64::from(pane.x) + f64::from(x),
        f64::from(pane.y) + f64::from(y),
    )
}

/// The window position over the first rendered character of `word` in Preview.
fn in_preview(app: &HeadlessApp, word: &str) -> PhysicalPosition<f64> {
    let pane = app.view_geometry().unwrap().preview.unwrap();
    let frame = app.preview_frame.as_ref().unwrap();
    let byte = note(app).find(word).unwrap();
    let rect = frame
        .index()
        .boxes()
        .iter()
        .find(|item| item.source_range.is_some_and(|range| range.start == byte))
        .unwrap()
        .rect;
    PhysicalPosition::new(
        f64::from(pane.x) + f64::from(rect.x) + 1.0,
        f64::from(pane.y) + f64::from(rect.y + rect.height * 0.5 - frame.scroll_y()),
    )
}

#[test]
fn a_press_on_the_note_keeps_the_composition_where_it_was() {
    // Before the composition on its line, after it there, and on another line.
    for (aimed, caret) in [(1, 1), (20, 26), (26, 32)] {
        let text = "one two three four five\nsix";
        let mut app = composing(text, Selection::caret(4));
        let before = generation(&app);
        let at = beside(&mut app, aimed);
        press_at(&mut app, at);
        release(&mut app);
        assert_eq!(note(&app), "one ni'haotwo three four five\nsix", "{aimed}");
        assert_eq!(app.app.editor.selection, Selection::caret(caret), "{aimed}");
        assert_eq!(generation(&app), before + 1, "one edit");
        assert_eq!(discards(&app), 1, "the input method is told once");
        assert!(!app.app.editor.is_composing());
        assert!(app.projection.as_ref().unwrap().preedit().is_none());
        undo(&mut app);
        assert_eq!(note(&app), text, "one undo");
        assert_eq!(app.app.editor.selection, Selection::caret(4));
    }
}

#[test]
fn a_press_beside_the_composition_goes_to_its_near_side() {
    // Past the end of the line that ends with it, and below the note.
    for below in [0.0, 60.0] {
        let mut app = composing("one", Selection::caret(3));
        let box_ = app.projection.as_mut().unwrap().preedit_rect().unwrap();
        let at = in_source(&app, box_.x + box_.width + 40.0, box_.y + 3.0 + below);
        press_at(&mut app, at);
        assert_eq!(note(&app), "oneni'hao");
        assert_eq!(app.app.editor.selection, Selection::caret(9), "{below}");
    }
    // Past a composition that covers the end of its line, which a wider one shows as blank.
    let mut app = composing("ab\ncd", Selection::caret(1));
    let box_ = app.projection.as_mut().unwrap().preedit_rect().unwrap();
    let at = in_source(&app, box_.x + box_.width + 5.0, box_.y + 3.0);
    press_at(&mut app, at);
    assert_eq!(note(&app), "ani'haob\ncd");
    assert_eq!(app.app.editor.selection, Selection::caret(7));
    // With text to be seen after it, the blank past the line is the line's end as ever.
    let mut app = composing("ab two three four", Selection::caret(1));
    let end = app.projection.as_ref().unwrap().caret_rect(17).unwrap();
    let at = in_source(&app, end.x + 20.0, end.y + 3.0);
    press_at(&mut app, at);
    assert_eq!(app.app.editor.selection, Selection::caret(23));
    // The trailing half of the character before it.
    let mut app = composing("one two", Selection::caret(3));
    let caret = app.projection.as_ref().unwrap().caret_rect(3).unwrap();
    let at = in_source(&app, caret.x - 1.0, caret.y + 3.0);
    press_at(&mut app, at);
    assert_eq!(app.app.editor.selection, Selection::caret(3));
    // On it: a place inside the text that was composed.
    let mut app = composing("one two", Selection::caret(4));
    let box_ = app.projection.as_mut().unwrap().preedit_rect().unwrap();
    let at = in_source(&app, box_.x + box_.width * 0.5, box_.y + 3.0);
    press_at(&mut app, at);
    let caret = app.app.editor.selection;
    assert!(caret.is_collapsed());
    assert!((5..10).contains(&caret.active.byte), "{caret:?}");
}

#[test]
fn a_composition_over_a_selection_replaces_it() {
    // Before it, on the replaced text past the composition, and after it.
    for (aimed, caret) in [(1, 1), (17, 10), (22, 13)] {
        let text = "one two three four five six";
        let mut app = composing(text, Selection::new(4, 19));
        let at = beside(&mut app, aimed);
        press_at(&mut app, at);
        release(&mut app);
        assert_eq!(note(&app), "one ni'haofive six");
        assert_eq!(app.app.editor.selection, Selection::caret(caret), "{aimed}");
        undo(&mut app);
        assert_eq!(note(&app), text);
        assert_eq!(app.app.editor.selection, Selection::new(4, 19));
    }
}

/// The write moves the text under the pointer, so a hand that trembles must not select what came
/// to lie there; a real drag selects, and Shift extends from the end of what was written.
#[test]
fn the_press_is_a_click_until_the_pointer_really_moves() {
    let text = "one two three four five six seven";
    let mut app = composing(text, Selection::caret(4));
    let at = beside(&mut app, 19);
    press_at(&mut app, at);
    app.handle_cursor_moved((at.0 + 1.0, at.1).into());
    app.handle_cursor_moved(at.into());
    assert_eq!(app.app.editor.selection, Selection::caret(25));
    let to = beside(&mut app, 30);
    app.handle_cursor_moved(to.into());
    assert_eq!(app.app.editor.selection, Selection::new(25, 30));
    // It is a drag from then on, back at its start too.
    app.handle_cursor_moved(at.into());
    assert!(app.app.editor.selection.active.byte < 25);
    release(&mut app);

    let mut app = composing(text, Selection::caret(4));
    let at = beside(&mut app, 19);
    app.modifiers = ModifiersState::SHIFT;
    press_at(&mut app, at);
    assert_eq!(app.app.editor.selection, Selection::new(10, 25));
}

#[test]
fn what_the_input_method_still_sends_is_written_nowhere() {
    let mut app = composing("one two", Selection::caret(4));
    let at = beside(&mut app, 1);
    press_at(&mut app, at);
    release(&mut app);
    late_events(&mut app);
    assert_eq!(note(&app), "one ni'haotwo");
    // The next composition is a new one, where the press put the caret. macOS starts it with a
    // preedit and Windows with `Enabled`.
    for enabled in [false, true] {
        if enabled {
            app.handle_ime(Ime::Enabled);
        }
        app.handle_ime(Ime::Preedit("hao".into(), Some((3, 3))));
        app.handle_ime(Ime::Preedit(String::new(), None));
        app.handle_ime(Ime::Commit("好".into()));
    }
    assert_eq!(note(&app), "o好好ne ni'haotwo");
}

/// The write reveals nothing: the view shows where the user pressed.
#[test]
fn neither_view_moves_to_what_was_written() {
    let text = (0..80).map(|n| format!("line {n}\n\n")).collect::<String>();
    let (mut app, _) = split_with_preview(&text);
    app.app.editor.selection = Selection::caret(0);
    compose(&mut app);
    app.projection.as_mut().unwrap().scroll_by(400.0);
    let scroll = app.projection.as_ref().unwrap().scroll();
    let at = in_source(&app, 30.0, 100.0);
    press_at(&mut app, at);
    release(&mut app);
    assert!(note(&app).starts_with("ni'haoline 0"));
    assert_eq!(app.projection.as_ref().unwrap().scroll(), scroll);
    assert!(app.app.preview_alignment().is_none(), "Preview follows");
    // Typing does follow.
    plain(&mut app, KeyCode::KeyX, Some("x"));
    assert!(app.app.preview_alignment().is_some());
}

/// Preview is pressed on the frame that is shown, so the write waits for the release: a drag
/// selects and a link opens as ever.
#[test]
fn a_press_on_preview_selects_first_and_keeps_the_text_on_release() {
    let (mut app, _) = split_with_preview("one two\n\nthree\n\nfour");
    app.app.editor.selection = Selection::caret(4);
    compose(&mut app);
    let before = generation(&app);
    let from = in_preview(&app, "three");
    let to = in_preview(&app, "four");
    app.handle_cursor_moved(from);
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    assert_eq!(discards(&app), 1);
    late_events(&mut app);
    assert_eq!(generation(&app), before, "nothing is written yet");
    assert!(app.app.editor.is_composing(), "the text is still shown");
    assert!(app.window_guards().ime_composing);
    app.handle_cursor_moved(to);
    let selected = app.preview_selection;
    assert!(!selected.is_collapsed());
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    assert_eq!(note(&app), "one ni'haotwo\n\nthree\n\nfour");
    assert_eq!(generation(&app), before + 1);
    assert_eq!(discards(&app), 1);
    assert!(!app.app.editor.is_composing());
    assert!(!app.window_guards().ime_composing);
    assert!(app.preview_focused);
    assert_eq!(app.preview_selection, selected, "and can still be copied");
    late_events(&mut app);
    assert_eq!(generation(&app), before + 1);
}

#[test]
fn a_link_pressed_during_a_composition_opens() {
    let (mut app, _) = split_with_preview("one two\n\n[site](https://example.com)");
    app.app.editor.selection = Selection::caret(4);
    compose(&mut app);
    let at = in_preview(&app, "site");
    app.handle_cursor_moved(at);
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    let opened = app.host.calls.borrow().iter().any(
        |call| matches!(call, HostCall::OpenTarget(target, _) if target == "https://example.com"),
    );
    assert!(opened);
    assert!(note(&app).starts_with("one ni'haotwo"));
}

/// A press on a copy rail is released on a path of its own.
#[test]
fn a_copy_rail_pressed_during_a_composition_keeps_the_text() {
    let (mut app, _) = split_with_preview("one two\n\n$$\nx\n$$\n");
    app.app.editor.selection = Selection::caret(4);
    compose(&mut app);
    app.pointer_inside_window = true;
    let pane = app.view_geometry().unwrap().preview.unwrap();
    let rail = app.preview_frame.as_ref().unwrap().copy_rails()[0].rect();
    app.handle_cursor_moved(PhysicalPosition::new(
        f64::from(pane.x) + f64::from(rail.x + rail.width * 0.5),
        f64::from(pane.y) + f64::from(rail.y + rail.height * 0.5),
    ));
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    assert!(app.copy_rail.press.is_some());
    assert_eq!(note(&app), "one two\n\n$$\nx\n$$\n");
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    assert_eq!(note(&app), "one ni'haotwo\n\n$$\nx\n$$\n");
}

/// What ends the press early decides about the text it held.
#[test]
fn a_press_on_preview_cut_short_keeps_or_drops_the_text() {
    type End = fn(&mut HeadlessApp);
    let ends: [(&str, End, bool); 6] = [
        ("focus loss", |app| app.apply_focus_change(false), true),
        ("resize", |app| app.resize((700, 500).into()), true),
        (
            "view change",
            |app| press_key(app, ModifiersState::CONTROL, KeyCode::Digit1, None),
            true,
        ),
        ("Esc", |app| plain(app, KeyCode::Escape, None), false),
        (
            "hide",
            |app| app.apply_window_effect(WindowEffect::CancelImePreedit),
            false,
        ),
        (
            "quit",
            |app| app.apply_window_effect(WindowEffect::SetEditorInputEnabled(false)),
            false,
        ),
    ];
    for (name, end, kept) in ends {
        let (mut app, _) = split_with_preview("one two\n\nthree");
        app.app.editor.selection = Selection::caret(4);
        compose(&mut app);
        let at = in_preview(&app, "three");
        app.handle_cursor_moved(at);
        app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
        end(&mut app);
        let expected = if kept {
            "one ni'haotwo\n\nthree"
        } else {
            "one two\n\nthree"
        };
        assert_eq!(note(&app), expected, "{name}");
        assert!(!app.app.editor.is_composing(), "{name}");
        app.handle_mouse_button(ElementState::Released, MouseButton::Left);
        late_events(&mut app);
        assert_eq!(note(&app), expected, "{name}, after the release");
    }
}

/// Focus loss keeps the text and then saves it.
#[test]
fn losing_the_focus_keeps_the_composition_and_saves_it() {
    let (app, _receipts) = receipt_fixture("one two");
    let mut app = drawn(shown(app, ViewMode::Source));
    app.app.editor.selection = Selection::caret(4);
    compose(&mut app);
    let before = saves(&app);
    app.apply_focus_change(false);
    assert_eq!(note(&app), "one ni'haotwo");
    assert_eq!(saves(&app), before + 1);
    assert_eq!(discards(&app), 1);
    assert!(!app.window_guards().ime_composing);
    late_events(&mut app);
    app.apply_focus_change(true);
    late_events(&mut app);
    assert_eq!(note(&app), "one ni'haotwo");
    undo(&mut app);
    assert_eq!(note(&app), "one two");
}

#[test]
fn a_view_change_keeps_the_composition() {
    for key in [KeyCode::Digit2, KeyCode::Digit3] {
        let mut app = composing("one two", Selection::caret(4));
        press_key(&mut app, ModifiersState::CONTROL, key, None);
        assert_ne!(app.app.config().current().view_mode, ViewMode::Source);
        assert_eq!(note(&app), "one ni'haotwo");
        assert_eq!(discards(&app), 1);
        late_events(&mut app);
        assert_eq!(note(&app), "one ni'haotwo");
    }
}

/// A note that takes no edit drops the text, and the press still puts the caret.
#[test]
fn a_frozen_note_takes_no_composition() {
    let mut app = composing("one two", Selection::caret(4));
    offer_recovery(&mut app, Some("start"), None);
    let before = generation(&app);
    let at = beside(&mut app, 6);
    press_at(&mut app, at);
    release(&mut app);
    assert_eq!(generation(&app), before);
    assert_eq!(app.app.editor.selection, Selection::caret(6));
    assert!(!app.app.editor.is_composing());
    assert!(app.projection.as_ref().unwrap().preedit().is_none());
}

/// Every way the app itself drops a composition: nothing of it stays, the input method is told
/// once, and what it still commits is written nowhere, whatever is selected by then. The next
/// composition is written, with or without a new `Enabled`, and one undo takes it back.
#[test]
fn a_dropped_composition_is_written_nowhere_and_the_next_one_is() {
    type Drop = fn(&mut HeadlessApp);
    let drops: [(&str, Drop, &str); 7] = [
        (
            "Esc",
            |app| press_key(app, ModifiersState::empty(), KeyCode::Escape, None),
            "one two three",
        ),
        ("undo", undo, "one two three"),
        (
            "redo",
            |app| press_key(app, ModifiersState::CONTROL, KeyCode::KeyY, None),
            "one two three",
        ),
        (
            "cut",
            |app| press_key(app, ModifiersState::CONTROL, KeyCode::KeyX, None),
            "one  three",
        ),
        (
            "paste",
            |app| press_key(app, ModifiersState::CONTROL, KeyCode::KeyV, None),
            "one two three",
        ),
        (
            "collapse",
            |app| app.apply_window_effect(WindowEffect::CancelImePreedit),
            "one two three",
        ),
        (
            "a cancelled quit",
            |app| {
                app.apply_window_effect(WindowEffect::SetEditorInputEnabled(false));
                app.apply_window_effect(WindowEffect::SetEditorInputEnabled(true));
            },
            "one two three",
        ),
    ];
    for (name, drop, left) in drops {
        for enabled in [true, false] {
            let mut app = composing("one two three", Selection::new(4, 7));
            drop(&mut app);
            assert_eq!(note(&app), left, "{name}");
            assert!(!app.app.editor.is_composing(), "{name}");
            press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyA, None);
            commit_in_note(&mut app, "你");
            assert_eq!(note(&app), left, "{name}: the late commit");
            assert_eq!(discards(&app), 1, "{name}");
            if enabled {
                app.handle_ime(Ime::Enabled);
            }
            app.handle_ime(Ime::Preedit("hao".into(), Some((3, 3))));
            assert!(app.app.editor.is_composing(), "{name}");
            commit_in_note(&mut app, "好");
            assert_eq!(note(&app), "好", "{name}: the next one");
            app.dispatch(AppIntent::Undo);
            assert_eq!(note(&app), left, "{name}");
        }
    }
}

/// The input method's own end of a composition is no news to it.
#[test]
fn a_composition_the_input_method_ends_is_not_discarded() {
    for ended in [Ime::Preedit(String::new(), None), Ime::Disabled] {
        for frozen in [false, true] {
            let mut app = composing("one two", Selection::caret(4));
            app.shell_input_enabled = !frozen;
            app.handle_ime(ended.clone());
            assert!(!app.app.editor.is_composing());
            assert!(app.projection.as_ref().unwrap().preedit().is_none());
            assert_eq!(discards(&app), 0, "{ended:?}");
            for code in [KeyCode::Escape, KeyCode::KeyZ] {
                press_key(&mut app, ModifiersState::CONTROL, code, None);
            }
            assert_eq!(discards(&app), 0, "{ended:?}");
        }
    }
}

/// While the note takes no edit no composition lives on unseen: each one is given up, shown before
/// or not, so what it commits after the freeze replaces nothing selected meanwhile. The input
/// method going on or off is no composition. The next one is written.
#[test]
fn a_composition_in_a_frozen_note_is_written_nowhere_once_it_thaws() {
    for shown in [false, true] {
        let mut app = drawn(in_view("one two three", ViewMode::Source));
        app.app.editor.selection = Selection::new(0, 3);
        if shown {
            compose(&mut app);
        }
        app.sync_assets_after_recovery();
        assert!(app.app.assets.reconcile_pending);
        if !shown {
            app.handle_ime(Ime::Enabled);
            assert_eq!(discards(&app), 0);
        }
        // An input method that goes on all the same is told again.
        for _ in 0..2 {
            app.handle_ime(Ime::Preedit("ni".into(), Some((2, 2))));
            assert!(!app.app.editor.is_composing());
            assert!(app.projection.as_ref().unwrap().preedit().is_none());
        }
        let (from, to) = (beside(&mut app, 4), beside(&mut app, 7));
        press_at(&mut app, from);
        app.handle_cursor_moved(to.into());
        release(&mut app);
        assert_eq!(app.app.editor.selection, Selection::new(4, 7));
        let request_id = app.app.assets.sync_request_id.unwrap();
        app.handle_io_completion(IoCompletion::AssetSync {
            request_id,
            generation: Generation::initial(),
            result: Ok(AssetReconcileReport::default()),
        });
        assert!(!app.app.assets.reconcile_pending);
        commit_in_note(&mut app, "你");
        assert_eq!(note(&app), "one two three", "shown before: {shown}");
        assert_eq!(discards(&app), 2, "shown before: {shown}");
        app.handle_ime(Ime::Preedit("hao".into(), Some((3, 3))));
        commit_in_note(&mut app, "好");
        assert_eq!(note(&app), "one 好 three");
        app.dispatch(AppIntent::Undo);
        assert_eq!(note(&app), "one two three");
    }
}

/// A composition that goes while the note is frozen leaves the screen: the whole frame is drawn
/// again, and the viewport stays where the user scrolled it.
#[test]
fn a_composition_that_goes_in_a_frozen_note_leaves_the_screen() {
    for event in [
        Ime::Preedit("nih".into(), Some((3, 3))),
        Ime::Preedit(String::new(), None),
        Ime::Disabled,
    ] {
        let mut app = composing(&"line\n".repeat(200), Selection::caret(0));
        app.scroll_pane_by(ScrollPane::Source, 1_500.0);
        let view = app.projection.as_ref().unwrap().scroll();
        app.shell_input_enabled = false;
        app.pending_redraw = PendingRedraw::None;
        app.handle_ime(event.clone());
        assert!(app.projection.as_ref().unwrap().preedit().is_none());
        assert_eq!(app.pending_redraw, PendingRedraw::Full, "{event:?}");
        assert_eq!(app.projection.as_ref().unwrap().scroll(), view);
    }
}

/// Presses that do not leave the note leave the composition alone.
#[test]
fn the_toolbar_and_a_scrollbar_leave_the_composition_alone() {
    let (app, _clock) = clocked("one two");
    let mut app = app;
    app.app.editor.selection = Selection::caret(4);
    compose(&mut app);
    let theme = app
        .control_layout
        .as_ref()
        .unwrap()
        .rect(crate::controls::ControlId::Theme);
    press_at(
        &mut app,
        (theme.x + theme.width / 2.0, theme.y + theme.height / 2.0),
    );
    release(&mut app);
    assert!(app.app.editor.is_composing());
    assert_eq!(note(&app), "one two");
    assert_eq!(discards(&app), 0);
}

/// Text that changed while Preview was pressed (a reload, a pasted image) is not replaced: the
/// composition goes in at the caret the change left.
#[test]
fn a_change_under_a_held_composition_loses_nothing() {
    let (mut app, _) = split_with_preview("one two\n\nthree");
    app.app.editor.selection = Selection::new(4, 7);
    compose(&mut app);
    let at = in_preview(&app, "three");
    app.handle_cursor_moved(at);
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    let generation = app.app.coordinator().view().generation;
    app.dispatch(AppIntent::Edit {
        expected_generation: generation,
        selection: Selection::caret(0),
        inserted: "# ".into(),
        kind: stickymd_core::EditKind::Other,
        timestamp_ms: 1,
    });
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    assert_eq!(note(&app), "# ni'haoone two\n\nthree");
    assert_eq!(
        app.preview_selection,
        PreviewSelection::caret(app.preview_selection.active)
    );
}

/// Text that is the same as what it replaces changes nothing, but it is no longer selected: what
/// is typed next goes after it.
#[test]
fn a_composition_of_the_very_text_it_replaces_ends_the_selection() {
    let text = "one ni'hao two three four";
    let selected = Selection::new(4, 10);
    let mut app = composing(text, selected);
    let before = generation(&app);
    app.apply_focus_change(false);
    assert_eq!(generation(&app), before);
    assert_eq!(app.app.editor.selection, Selection::caret(10));
    app.apply_focus_change(true);
    plain(&mut app, KeyCode::KeyX, Some("x"));
    assert_eq!(note(&app), "one ni'haox two three four");
    // A Shift press extends from its end, as after a write.
    let mut app = composing(text, selected);
    let at = beside(&mut app, 16);
    app.modifiers = ModifiersState::SHIFT;
    press_at(&mut app, at);
    assert_eq!(app.app.editor.selection, Selection::new(10, 16));
    // Held by a press on Preview, nothing of it stays painted.
    let (mut app, _) = split_with_preview("one ni'hao\n\nthree");
    app.app.editor.selection = selected;
    compose(&mut app);
    let at = in_preview(&app, "three");
    app.handle_cursor_moved(at);
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    late_events(&mut app);
    assert!(app.projection.as_ref().unwrap().preedit().is_some());
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    assert!(app.projection.as_ref().unwrap().preedit().is_none());
    assert_eq!(note(&app), "one ni'hao\n\nthree");
}

/// The user did not commit the text, so it never replaces what no undo could bring back.
#[test]
fn a_composition_over_more_than_undo_holds_is_dropped() {
    let line = format!("{}\n", "x".repeat(1023));
    let text = line.repeat(4 * 1024);
    let mut app = drawn(in_view("one", ViewMode::Source));
    let generation_ = app.app.coordinator().view().generation;
    app.dispatch(AppIntent::Edit {
        expected_generation: generation_,
        selection: Selection::new(0, 3),
        inserted: text.clone(),
        kind: stickymd_core::EditKind::Paste,
        timestamp_ms: 1,
    });
    app.app.editor.selection = Selection::new(0, text.len());
    compose(&mut app);
    let before = generation(&app);
    app.apply_focus_change(false);
    assert_eq!(generation(&app), before);
    assert!(note(&app) == text);
    assert!(!app.app.editor.is_composing());
    assert_eq!(discards(&app), 1);
}

/// While Preview is pressed the keys that end a composition in the note end the held one.
#[test]
fn the_keys_that_cancel_a_composition_drop_a_held_one() {
    for (code, kept) in [
        (KeyCode::KeyZ, false),
        (KeyCode::KeyY, false),
        (KeyCode::KeyX, false),
        (KeyCode::KeyV, false),
        (KeyCode::KeyC, true),
    ] {
        let (mut app, _) = split_with_preview("one two\n\nthree");
        app.app.editor.selection = Selection::caret(4);
        compose(&mut app);
        let at = in_preview(&app, "three");
        app.handle_cursor_moved(at);
        app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
        press_key(&mut app, ModifiersState::CONTROL, code, None);
        assert_eq!(app.app.editor.is_composing(), kept, "{code:?}");
        app.handle_mouse_button(ElementState::Released, MouseButton::Left);
        late_events(&mut app);
        let expected = if kept {
            "one ni'haotwo\n\nthree"
        } else {
            "one two\n\nthree"
        };
        assert_eq!(note(&app), expected, "{code:?}");
    }
}

/// A quit drops the composition, so one that is cancelled leaves nothing for a later focus loss.
#[test]
fn a_cancelled_quit_brings_no_composition_back() {
    let mut app = composing("one two", Selection::caret(4));
    app.apply_window_effect(WindowEffect::SetEditorInputEnabled(false));
    assert!(!app.app.editor.is_composing());
    assert!(app.projection.as_ref().unwrap().preedit().is_none());
    app.apply_window_effect(WindowEffect::SetEditorInputEnabled(true));
    app.apply_focus_change(false);
    assert_eq!(note(&app), "one two");
}
