//! The common editing operations through real key and pointer events (plan 07 #common-editing).
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#common-editing

use stickymd_app::config::ViewMode;
use stickymd_app::interaction::SearchField;
use stickymd_app::ports::PreviewCompletion;
use stickymd_core::Selection;
use stickymd_render::preview::PreviewPipeline;
use stickymd_render::source::SourceProjection;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

use super::headless_tests::{HeadlessApp, TestClock, clocked_fixture_with};
use super::keyboard_owner_tests::{
    commit_in_note, compose_in_note as compose, in_view, note, plain, press_key, shown,
};
use crate::input::Keymap;
use crate::scroll::ScrollPane;

const NONE: ModifiersState = ModifiersState::empty();
const SHIFT: ModifiersState = ModifiersState::SHIFT;
const CTRL: ModifiersState = ModifiersState::CONTROL;

pub(super) fn clocked(text: &str) -> (HeadlessApp, TestClock) {
    let (app, clock) = clocked_fixture_with(text);
    (drawn(shown(app, ViewMode::Source)), clock)
}

/// With the note laid out in its pane, which a hit test and a page need.
pub(super) fn drawn(mut app: HeadlessApp) -> HeadlessApp {
    let pane = app.view_geometry().unwrap().source.unwrap();
    app.projection = Some(SourceProjection::new(
        &app.app.coordinator().snapshot(),
        pane.width,
        pane.height,
        1.0,
    ));
    app
}

/// The window position over the middle of the character that starts at `byte`.
pub(super) fn over(app: &mut HeadlessApp, byte: usize) -> (f64, f64) {
    let pane = app.view_geometry().unwrap().source.unwrap();
    let projection = app.projection.as_mut().unwrap();
    let caret = projection.caret_rect(byte).unwrap();
    (
        f64::from(pane.x) + f64::from(caret.x) + 3.0,
        f64::from(pane.y) + f64::from(caret.y + caret.height * 0.5),
    )
}

pub(super) fn press_at(app: &mut HeadlessApp, at: (f64, f64)) {
    app.cursor_position = at.into();
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
}

pub(super) fn release(app: &mut HeadlessApp) {
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
}

fn click_at(app: &mut HeadlessApp, clock: &TestClock, now: u64, at: (f64, f64)) -> Selection {
    clock.set(now);
    press_at(app, at);
    release(app);
    app.app.editor.selection
}

/// Split with both panes laid out and Preview's frame current. Also Preview's last offset.
pub(super) fn split_with_preview(text: &str) -> (HeadlessApp, f32) {
    let mut app = drawn(in_view(text, ViewMode::Split));
    let viewport = app.preview_viewport().unwrap();
    let frame = PreviewPipeline::new()
        .build(
            &app.app.coordinator().snapshot(),
            viewport.width_px,
            viewport.height_px,
            viewport.scale,
            0.0,
            viewport.selection,
            viewport.theme,
        )
        .unwrap();
    let end = frame.end().max_scroll;
    let generation = app.app.coordinator().view().generation;
    app.handle_preview_completion(PreviewCompletion {
        generation,
        viewport,
        result: Ok(frame),
    });
    (app, end)
}

#[test]
fn two_presses_select_the_word_and_three_the_line() {
    let (mut app, clock) = clocked("one two\nthree");
    let at = over(&mut app, 5);
    click_at(&mut app, &clock, 1_000, at);
    assert!(app.app.editor.selection.is_collapsed());
    assert_eq!(
        click_at(&mut app, &clock, 1_200, at),
        Selection::new(4, 7),
        "word"
    );
    assert_eq!(
        click_at(&mut app, &clock, 1_400, at),
        Selection::new(0, 8),
        "line"
    );
    assert!(click_at(&mut app, &clock, 1_600, at).is_collapsed());
    // Too late, too far, or with Shift between: each press counts from one again.
    assert!(click_at(&mut app, &clock, 3_000, at).is_collapsed());
    let far = over(&mut app, 1);
    assert!(click_at(&mut app, &clock, 3_100, far).is_collapsed());
    app.modifiers = SHIFT;
    click_at(&mut app, &clock, 3_200, far);
    app.modifiers = NONE;
    assert!(click_at(&mut app, &clock, 3_300, far).is_collapsed());
}

/// A pointer that trembles after a double press keeps the word; a real drag extends by words on
/// either side of it.
#[test]
fn a_drag_from_a_double_press_extends_by_words() {
    let (mut app, clock) = clocked("one two three");
    let at = over(&mut app, 5);
    click_at(&mut app, &clock, 1_000, at);
    clock.set(1_100);
    press_at(&mut app, at);
    assert_eq!(app.app.editor.selection, Selection::new(4, 7));
    app.extend_source_selection((at.0 - 2.0, at.1).into());
    assert_eq!(app.app.editor.selection, Selection::new(4, 7));
    let right = over(&mut app, 9);
    app.extend_source_selection(right.into());
    assert_eq!(app.app.editor.selection, Selection::new(4, 13));
    let left = over(&mut app, 1);
    app.extend_source_selection(left.into());
    assert_eq!(app.app.editor.selection, Selection::new(7, 0));
    release(&mut app);
}

/// Typing while the button is still held changes the text under the drag: it goes on from the new
/// caret, never from the old word's place.
#[test]
fn typing_during_a_word_drag_leaves_no_old_range_behind() {
    let (mut app, clock) = clocked("alpha bravo charlie");
    let at = over(&mut app, 7);
    click_at(&mut app, &clock, 1_000, at);
    clock.set(1_100);
    press_at(&mut app, at);
    assert_eq!(app.app.editor.selection, Selection::new(6, 11));
    plain(&mut app, KeyCode::KeyX, Some("X"));
    assert_eq!(note(&app), "alpha X charlie");
    let mut app = drawn(app);
    let at = over(&mut app, 10);
    app.extend_source_selection(at.into());
    assert_eq!(app.app.editor.selection, Selection::new(7, 10));
}

/// Two presses are a double one only when nothing came between them.
#[test]
fn anything_between_two_presses_starts_them_over() {
    type Between = fn(&mut HeadlessApp);
    let cases: [(&str, Between); 5] = [
        ("nothing", |_| {}),
        ("another button", |app| {
            app.handle_mouse_button(ElementState::Pressed, MouseButton::Right);
            app.handle_mouse_button(ElementState::Released, MouseButton::Right);
        }),
        ("focus loss", |app| app.end_view_focus()),
        ("resize", |app| {
            let (size, dpi) = app.shell_view().unwrap();
            app.headless_view = Some(((size.width + 20, size.height).into(), dpi));
            app.resize((size.width + 20, size.height).into());
        }),
        ("DPI", |app| {
            let (size, _) = app.shell_view().unwrap();
            app.headless_view = Some((size, 1.25));
            app.resize(size);
        }),
    ];
    for (name, between) in cases {
        let (mut app, clock) = clocked("one two");
        let at = over(&mut app, 5);
        click_at(&mut app, &clock, 1_000, at);
        between(&mut app);
        let mut app = drawn(app);
        let single = click_at(&mut app, &clock, 1_100, at).is_collapsed();
        assert_eq!(single, name != "nothing", "{name}");
    }
    // A press on the toolbar in between counts as well.
    let (mut app, clock) = clocked("one two");
    let at = over(&mut app, 5);
    click_at(&mut app, &clock, 1_000, at);
    click_at(&mut app, &clock, 1_050, (300.0, 4.0));
    assert!(click_at(&mut app, &clock, 1_100, at).is_collapsed());
}

/// The press that ends a composition is a single one, however soon it follows another.
#[test]
fn a_press_that_ends_a_composition_is_no_double_press() {
    let (mut app, clock) = clocked("one two");
    let at = over(&mut app, 5);
    click_at(&mut app, &clock, 1_000, at);
    compose(&mut app);
    assert!(click_at(&mut app, &clock, 1_100, at).is_collapsed());
    assert!(!app.app.editor.is_composing());
}

#[test]
fn word_keys_move_extend_and_delete() {
    let mut app = in_view("one 中文字 two", ViewMode::Source);
    app.app.editor.selection = Selection::caret(0);
    press_key(&mut app, CTRL, KeyCode::ArrowRight, None);
    assert_eq!(app.app.editor.selection, Selection::caret(3));
    press_key(&mut app, CTRL | SHIFT, KeyCode::ArrowRight, None);
    assert_eq!(app.app.editor.selection, Selection::new(3, 13));
    press_key(&mut app, CTRL, KeyCode::Backspace, None);
    assert_eq!(note(&app), "one two");
    app.app.editor.selection = Selection::caret(7);
    press_key(&mut app, CTRL, KeyCode::Backspace, None);
    press_key(&mut app, CTRL, KeyCode::Backspace, None);
    assert_eq!(note(&app), "");
    // Nothing left to delete is no change and no undo step; each word was one.
    let generation = app.app.coordinator().view().generation;
    press_key(&mut app, CTRL, KeyCode::Backspace, None);
    press_key(&mut app, CTRL, KeyCode::Delete, None);
    assert_eq!(app.app.coordinator().view().generation, generation);
    press_key(&mut app, CTRL, KeyCode::KeyZ, None);
    assert_eq!(note(&app), "one ");
    press_key(&mut app, CTRL, KeyCode::KeyZ, None);
    assert_eq!(note(&app), "one two");
}

#[test]
fn word_delete_preserves_graphemes_and_undo_restores_them() {
    let mut app = in_view("a\u{1f1e6}\u{200d}\u{1f1e7}\u{1f1e8}b", ViewMode::Source);
    app.app.editor.selection = Selection::caret(1);
    press_key(&mut app, CTRL, KeyCode::Delete, None);
    assert_eq!(note(&app), "ab");
    press_key(&mut app, CTRL, KeyCode::KeyZ, None);
    assert_eq!(note(&app), "a\u{1f1e6}\u{200d}\u{1f1e7}\u{1f1e8}b");
}

#[test]
fn word_backspace_from_inside_a_new_grapheme_deletes_that_grapheme() {
    let mut app = in_view("\u{301}b", ViewMode::Source);
    plain(&mut app, KeyCode::Space, Some(" "));
    assert_eq!(note(&app), " \u{301}b");
    assert_eq!(app.app.editor.selection, Selection::caret(1));
    press_key(&mut app, CTRL, KeyCode::Backspace, None);
    assert_eq!(note(&app), "b");
    press_key(&mut app, CTRL, KeyCode::KeyZ, None);
    assert_eq!(note(&app), " \u{301}b");
}

#[test]
fn enter_above_list_content_inserts_only_a_break() {
    let mut app = in_view("- \n      [x]", ViewMode::Source);
    app.app.editor.selection = Selection::caret(2);
    plain(&mut app, KeyCode::Enter, None);
    assert_eq!(note(&app), "- \n\n      [x]");
    press_key(&mut app, CTRL, KeyCode::KeyZ, None);
    assert_eq!(note(&app), "- \n      [x]");
}

/// Option on macOS moves by words; Windows' AltGr is not Ctrl, and a composition keeps its keys.
#[test]
fn word_keys_belong_to_their_table() {
    let mut app = in_view("one two", ViewMode::Source);
    app.app.editor.selection = Selection::caret(7);
    let alt_gr = CTRL | ModifiersState::ALT;
    press_key(&mut app, alt_gr, KeyCode::ArrowLeft, None);
    assert_ne!(app.app.editor.selection, Selection::caret(4));
    app.host.keymap = Keymap::cmd_standard();
    app.app.editor.selection = Selection::caret(7);
    // Whatever text the system gives a command key, none of it is typed.
    press_key(&mut app, ModifiersState::ALT, KeyCode::ArrowLeft, Some("x"));
    assert_eq!(app.app.editor.selection, Selection::caret(4));
    assert_eq!(note(&app), "one two");
    press_key(&mut app, ModifiersState::ALT, KeyCode::Backspace, Some("x"));
    assert_eq!(note(&app), "two");
    press_key(&mut app, ModifiersState::SUPER, KeyCode::KeyZ, None);
    assert_eq!(note(&app), "one two");
    app.app.editor.selection = Selection::caret(4);
    compose(&mut app);
    press_key(&mut app, ModifiersState::ALT, KeyCode::ArrowLeft, None);
    press_key(&mut app, ModifiersState::ALT, KeyCode::Backspace, None);
    press_key(&mut app, NONE, KeyCode::PageDown, None);
    assert_eq!(app.app.editor.selection, Selection::caret(4));
    assert_eq!(note(&app), "one two");
}

#[test]
fn enter_continues_a_list_and_leaves_it_from_an_empty_item() {
    let mut app = in_view("1. one", ViewMode::Source);
    app.app.editor.selection = Selection::caret(6);
    plain(&mut app, KeyCode::Enter, None);
    assert_eq!(note(&app), "1. one\n2. ");
    assert_eq!(app.app.editor.selection, Selection::caret(10));
    plain(&mut app, KeyCode::Enter, None);
    assert_eq!(note(&app), "1. one\n");
    assert_eq!(app.app.editor.selection, Selection::caret(7));
    plain(&mut app, KeyCode::Enter, None);
    assert_eq!(note(&app), "1. one\n\n");
    for expected in ["1. one\n", "1. one\n2. ", "1. one"] {
        press_key(&mut app, CTRL, KeyCode::KeyZ, None);
        assert_eq!(note(&app), expected);
    }
    // A selection is replaced by a plain break.
    app.app.editor.selection = Selection::new(3, 6);
    plain(&mut app, KeyCode::Enter, None);
    assert_eq!(note(&app), "1. \n");
}

/// The view and the caret page together; at the end of the scroll the caret goes to the end.
#[test]
fn page_keys_move_the_view_and_the_caret() {
    let text = (0..200).map(|n| format!("line {n}\n")).collect::<String>();
    let mut app = drawn(in_view(&text, ViewMode::Source));
    app.app.editor.selection = Selection::caret(2);
    let top = |app: &HeadlessApp| app.projection.as_ref().unwrap().scroll().line;
    plain(&mut app, KeyCode::PageDown, None);
    let paged = app.app.editor.selection.active.byte;
    let line = text[..paged].matches('\n').count();
    assert!(top(&app) > 5, "the view moved");
    assert!(line > 5 && line < 100, "one page, not more: {line}");
    let start = text[..paged].rfind('\n').unwrap() + 1;
    assert_eq!(paged - start, 2, "the column stays");

    press_key(&mut app, SHIFT, KeyCode::PageDown, None);
    assert_eq!(app.app.editor.selection.anchor.byte, paged);
    assert!(app.app.editor.selection.active.byte > paged);
    for _ in 0..40 {
        plain(&mut app, KeyCode::PageDown, None);
    }
    assert_eq!(app.app.editor.selection, Selection::caret(text.len()));
    for _ in 0..40 {
        plain(&mut app, KeyCode::PageUp, None);
    }
    assert_eq!(app.app.editor.selection, Selection::caret(0));
}

/// A page is 90 % of the pane, and a caret that is out of view is shown first; Split's Preview
/// follows even when no page is left to turn after that.
#[test]
fn a_page_is_nine_tenths_and_split_follows_a_caret_out_of_view() {
    let text = "paragraph\n\n".repeat(200);
    let mut app = drawn(in_view(&text, ViewMode::Source));
    let height = app.view_geometry().unwrap().source.unwrap().height as f32;
    app.app.editor.selection = Selection::caret(0);
    plain(&mut app, KeyCode::PageDown, None);
    let paged = app.app.editor.selection.active.byte;
    let line = |byte: usize| text[..byte].matches('\n').count() as f32;
    let row_height = app
        .projection
        .as_ref()
        .unwrap()
        .caret_rect(paged)
        .unwrap()
        .height;
    assert!(
        (line(paged) * row_height - height * 0.9).abs() <= row_height,
        "{} rows of {row_height} in {height}",
        line(paged)
    );

    let (mut app, _) = split_with_preview(&text);
    app.app.editor.selection = Selection::caret(0);
    app.scroll_pane_by(ScrollPane::Source, 1_500.0);
    assert!(app.preview_scroll_y > 100.0);
    plain(&mut app, KeyCode::PageUp, None);
    assert_eq!(app.projection.as_ref().unwrap().scroll().line, 0);
    // The first paragraph is at the top, with or without the padding above it.
    assert!(app.preview_scroll_y < 48.0, "{}", app.preview_scroll_y);
}

/// Opening on the fourth match keeps the fourth, a refined query looks on from there, and the old
/// query is replaced by what is typed.
#[test]
fn find_starts_at_the_selection_and_replaces_the_old_query() {
    let mut app = in_view("ab ab ab ab ax", ViewMode::Source);
    app.app.editor.selection = Selection::new(9, 11);
    press_key(&mut app, CTRL, KeyCode::KeyF, None);
    assert_eq!(app.app.search.query, "ab");
    assert_eq!(app.app.search.match_summary(), (4, 4, false));
    assert_eq!(app.app.editor.selection, Selection::new(9, 11));
    plain(&mut app, KeyCode::KeyA, Some("a"));
    assert_eq!(app.app.search.query, "a", "typed over the old query");
    assert_eq!(app.app.search.match_summary(), (4, 5, false));
    plain(&mut app, KeyCode::KeyX, Some("x"));
    assert_eq!(app.app.search.query, "ax", "the mark is gone");
    assert_eq!(app.app.search.match_summary(), (1, 1, false));
    plain(&mut app, KeyCode::Escape, None);

    // A caret inside the fourth match opens on it as well.
    app.app.editor.selection = Selection::new(9, 11);
    press_key(&mut app, CTRL, KeyCode::KeyF, None);
    plain(&mut app, KeyCode::Escape, None);
    app.app.editor.selection = Selection::caret(10);
    press_key(&mut app, CTRL, KeyCode::KeyF, None);
    assert_eq!(app.app.search.match_summary(), (4, 4, false));
}

/// An arrow or a press on the field only takes the mark away; Backspace empties the field; a
/// cancelled composition brings the text and its mark back.
#[test]
fn the_mark_goes_with_the_cursor_and_survives_a_cancelled_composition() {
    let open = || {
        let mut app = in_view("ab ab", ViewMode::Source);
        app.app.editor.selection = Selection::new(0, 2);
        press_key(&mut app, CTRL, KeyCode::KeyF, None);
        app
    };
    let mut app = open();
    plain(&mut app, KeyCode::ArrowRight, None);
    plain(&mut app, KeyCode::KeyC, Some("c"));
    assert_eq!(app.app.search.query, "abc");
    let mut app = open();
    plain(&mut app, KeyCode::ArrowLeft, None);
    plain(&mut app, KeyCode::KeyC, Some("c"));
    assert_eq!(app.app.search.query, "cab");
    let mut app = open();
    plain(&mut app, KeyCode::Backspace, None);
    assert_eq!(app.app.search.query, "");

    let mut app = open();
    app.app.search.set_preedit("zh".into(), Some((0, 2)));
    let field = SearchField::Query;
    assert_eq!(app.app.search.composed_field(field).0, "zh");
    app.app.search.set_preedit(String::new(), None);
    assert_eq!(app.app.search.composed_field(field).0, "ab");
    assert!(app.app.search.field_is_marked(field));
    app.handle_ime(winit::event::Ime::Commit("中".into()));
    assert_eq!(app.app.search.query, "中");
}

/// The keys scroll Preview through the shared path: the same amounts as the wheel and the track,
/// the document's own end, and Source follows with sync on. Source keeps its caret.
#[test]
fn keys_scroll_the_preview() {
    let (mut app, end) = split_with_preview(&"paragraph\n\n".repeat(200));
    let page = app.preview_viewport().unwrap().height_px as f32 * 0.9;
    app.preview_focused = true;
    for (modifiers, code, expected) in [
        (NONE, KeyCode::ArrowDown, 48.0),
        (NONE, KeyCode::PageDown, 48.0 + page),
        (SHIFT, KeyCode::Space, 48.0),
        (NONE, KeyCode::ArrowUp, 0.0),
        (NONE, KeyCode::End, end),
        (CTRL, KeyCode::Home, 0.0),
        (NONE, KeyCode::Space, page),
    ] {
        press_key(&mut app, modifiers, code, None);
        assert!(
            (app.preview_scroll_y - expected).abs() < 1.0,
            "{code:?}: {} is not {expected}",
            app.preview_scroll_y
        );
    }
    assert!(
        app.projection.as_ref().unwrap().scroll().line > 0,
        "Source followed"
    );
    assert_eq!(app.app.editor.selection, Selection::caret(0));
}

/// Without Shift a word step starts from the selection's active end, whichever end that is.
#[test]
fn a_word_step_leaves_a_selection_from_its_active_end() {
    let text = "one two three four";
    for (anchor, active, back, on) in [(4, 13, 8, 18), (13, 4, 0, 7)] {
        for (code, expected) in [(KeyCode::ArrowLeft, back), (KeyCode::ArrowRight, on)] {
            let mut app = in_view(text, ViewMode::Source);
            app.app.editor.selection = Selection::new(anchor, active);
            press_key(&mut app, CTRL, code, None);
            assert_eq!(
                app.app.editor.selection,
                Selection::caret(expected),
                "{code:?} from {anchor}..{active}"
            );
        }
    }
}

/// Between two words a double press takes the blanks, and in Preview it selects no word of the
/// note.
#[test]
fn a_double_press_takes_blanks_and_leaves_the_note_alone_in_preview() {
    let (mut app, clock) = clocked("one   two");
    let at = over(&mut app, 4);
    click_at(&mut app, &clock, 1_000, at);
    assert_eq!(click_at(&mut app, &clock, 1_100, at), Selection::new(3, 6));
    let (mut app, _) = split_with_preview("one two\n\nthree four\n");
    app.app.editor.selection = Selection::caret(5);
    let pane = app.view_geometry().unwrap().preview.unwrap();
    for _ in 0..2 {
        press_at(
            &mut app,
            (f64::from(pane.x) + 40.0, f64::from(pane.y) + 30.0),
        );
        release(&mut app);
    }
    assert!(app.preview_focused);
    assert_eq!(app.app.editor.selection, Selection::caret(5));
}

/// A drag from a triple press extends by whole lines on either side of the first one.
#[test]
fn a_drag_from_a_triple_press_extends_by_lines() {
    let text = "one\ntwo\nthree\nfour";
    let (mut app, clock) = clocked(text);
    let at = over(&mut app, 9);
    click_at(&mut app, &clock, 1_000, at);
    click_at(&mut app, &clock, 1_100, at);
    clock.set(1_200);
    press_at(&mut app, at);
    assert_eq!(app.app.editor.selection, Selection::new(8, 14));
    for (byte, expected) in [
        (1, Selection::new(14, 0)),
        (5, Selection::new(14, 4)),
        (9, Selection::new(8, 14)),
        (15, Selection::new(8, 18)),
    ] {
        let to = over(&mut app, byte);
        app.extend_source_selection(to.into());
        assert_eq!(app.app.editor.selection, expected, "at {byte}");
    }
    release(&mut app);
}

/// A caret scrolled out of view is shown first: the page is the one from the caret, not from what
/// the window showed.
#[test]
fn a_page_starts_at_a_caret_that_is_out_of_view() {
    let text = "paragraph\n\n".repeat(200);
    let paged = |scrolled: bool| {
        let (mut app, _) = split_with_preview(&text);
        app.app.editor.selection = Selection::caret(0);
        if scrolled {
            app.scroll_pane_by(ScrollPane::Source, 3_000.0);
        }
        plain(&mut app, KeyCode::PageDown, None);
        let source = app.projection.as_ref().unwrap().scroll();
        assert!(source.line > 5);
        // Split followed the page itself, not only the caret shown before it.
        assert!(app.preview_scroll_y > 100.0, "{}", app.preview_scroll_y);
        (app.app.editor.selection, source.line, app.preview_scroll_y)
    };
    let (near, from_view) = (paged(false), paged(true));
    assert_eq!(near, from_view);
}

/// The next item is numbered; the ones below it keep the numbers the user gave them.
#[test]
fn enter_in_a_numbered_list_renumbers_nothing_below() {
    let mut app = in_view("1. a\n2. b\n3. c", ViewMode::Source);
    app.app.editor.selection = Selection::caret(4);
    plain(&mut app, KeyCode::Enter, None);
    assert_eq!(note(&app), "1. a\n2. \n2. b\n3. c");
}

/// A composition keeps every editing key: none of them changes the note, the caret or the view,
/// also when the caret was scrolled out of it.
#[test]
fn a_composition_keeps_the_editing_keys() {
    let text = format!("- item one\n{}", "line\n".repeat(200));
    for (modifiers, code) in [
        (NONE, KeyCode::Enter),
        (NONE, KeyCode::Backspace),
        (NONE, KeyCode::Delete),
        (NONE, KeyCode::Tab),
        (SHIFT, KeyCode::Tab),
        (CTRL, KeyCode::Backspace),
        (CTRL, KeyCode::Delete),
        (CTRL, KeyCode::ArrowLeft),
        (CTRL | SHIFT, KeyCode::ArrowRight),
        (NONE, KeyCode::PageDown),
        (NONE, KeyCode::PageUp),
        (SHIFT, KeyCode::PageDown),
        (NONE, KeyCode::ArrowDown),
        (NONE, KeyCode::ArrowUp),
        (NONE, KeyCode::ArrowLeft),
        (SHIFT, KeyCode::ArrowRight),
        (NONE, KeyCode::Home),
        (NONE, KeyCode::End),
        (CTRL, KeyCode::Home),
        (CTRL, KeyCode::End),
        (CTRL, KeyCode::KeyA),
    ] {
        let mut app = drawn(in_view(&text, ViewMode::Source));
        app.app.editor.selection = Selection::caret(6);
        compose(&mut app);
        app.scroll_pane_by(ScrollPane::Source, 1_500.0);
        let view = app.projection.as_ref().unwrap().scroll();
        assert!(view.line > 10);
        press_key(&mut app, modifiers, code, None);
        assert_eq!(note(&app), text, "{code:?}");
        assert_eq!(app.app.editor.selection, Selection::caret(6), "{code:?}");
        assert_eq!(app.projection.as_ref().unwrap().scroll(), view, "{code:?}");
        assert!(app.app.editor.is_composing(), "{code:?}");
        commit_in_note(&mut app, "你");
        assert_eq!(
            note(&app),
            format!("- item你 one\n{}", "line\n".repeat(200))
        );
        app.dispatch(stickymd_app::instruction::AppIntent::Undo);
        assert_eq!(note(&app), text, "{code:?}");
    }
}

/// The scroll keys leave the text selected in Preview selected.
#[test]
fn keys_that_scroll_the_preview_keep_its_selection() {
    let (mut app, _) = split_with_preview(&"paragraph\n\n".repeat(200));
    app.preview_focused = true;
    app.preview_selection = stickymd_render::preview::PreviewSelection {
        anchor: 2,
        active: 7,
    };
    let selected = app.preview_selection;
    for (modifiers, code) in [
        (NONE, KeyCode::ArrowDown),
        (NONE, KeyCode::PageDown),
        (SHIFT, KeyCode::Space),
        (NONE, KeyCode::End),
        (NONE, KeyCode::Home),
        (CTRL, KeyCode::End),
    ] {
        press_key(&mut app, modifiers, code, None);
        assert_eq!(app.preview_selection, selected, "{code:?}");
    }
}
