//! Who gets a key: the open Search panel or the pane that was pressed, and what a key that edits
//! lines or holds an unbound modifier does. Presses and keys go through the real handlers.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-find-replace
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

use stickymd_app::config::ViewMode;
use stickymd_app::interaction::{ImeSignal, SearchField};
use stickymd_core::Selection;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use super::headless_tests::{HeadlessApp, fixture};
use super::input::ShellKey;
use crate::input::Keymap;

const SIZE: PhysicalSize<u32> = PhysicalSize::new(900, 600);

pub(super) fn press_key(
    app: &mut HeadlessApp,
    modifiers: ModifiersState,
    code: KeyCode,
    text: Option<&'static str>,
) {
    app.modifiers = modifiers;
    app.apply_key(
        ShellKey {
            physical_key: PhysicalKey::Code(code),
            state: ElementState::Pressed,
            repeat: false,
            ime_owned: false,
            text,
        },
        false,
    );
    app.modifiers = ModifiersState::empty();
}

pub(super) fn plain(app: &mut HeadlessApp, code: KeyCode, text: Option<&'static str>) {
    press_key(app, ModifiersState::empty(), code, text);
}

fn click(app: &mut HeadlessApp, x: f64, y: f64) {
    app.cursor_position = PhysicalPosition::new(x, y);
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
}

fn click_query(app: &mut HeadlessApp) {
    let field = app
        .search_layout()
        .unwrap()
        .field_spec(SearchField::Query, 1.0);
    click(app, f64::from(field.x) + 2.0, f64::from(field.y) + 5.0);
}

pub(super) fn note(app: &HeadlessApp) -> &str {
    app.app.coordinator().view().text
}

pub(super) fn in_view(text: &str, mode: ViewMode) -> HeadlessApp {
    shown(fixture(text), mode)
}

pub(super) fn shown(mut app: HeadlessApp, mode: ViewMode) -> HeadlessApp {
    app.headless_view = Some((SIZE, 1.0));
    app.app.config.update(|c| c.view_mode = mode).unwrap();
    app.app.editor.focused = true;
    app.sync_control_layout();
    app
}

/// Search open on "a" in "a b a", its first match active.
fn searching(mode: ViewMode) -> HeadlessApp {
    let mut app = in_view("a b a", mode);
    app.app.editor.selection = Selection::new(0, 1);
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
    assert!(app.app.search.has_keyboard());
    app
}

pub(super) fn compose_in_note(app: &mut HeadlessApp) {
    let generation = app.app.coordinator().view().generation;
    app.app.editor.handle_ime(ImeSignal::Enabled, generation, 1);
    app.app.editor.handle_ime(
        ImeSignal::Preedit {
            text: "ni".into(),
            cursor: Some(0..2),
        },
        generation,
        2,
    );
    assert!(app.app.editor.is_composing());
}

/// The input method commits `text`: first the empty preedit that winit sends on every desktop.
pub(super) fn commit_in_note(app: &mut HeadlessApp, text: &str) {
    app.handle_ime(Ime::Preedit(String::new(), None));
    app.handle_ime(Ime::Commit(text.into()));
}

/// A press on the note gives it the keys and the IME while the panel stays open; F3 still
/// navigates, a press on the panel or Ctrl+F gives the keyboard back, and Ctrl+F then closes it.
#[test]
fn a_press_on_the_note_gives_it_the_keyboard_and_the_panel_stays_open() {
    let mut app = searching(ViewMode::Source);
    let pane = app.view_geometry().unwrap().source.unwrap();
    let note_at = (f64::from(pane.x) + 40.0, f64::from(pane.y) + 300.0);
    assert!(!app.caret_animation_active());
    click(&mut app, note_at.0, note_at.1);
    assert!(app.app.search.open);
    assert!(!app.app.search.has_keyboard());
    assert!(app.caret_animation_active(), "the note shows its caret");

    app.app.editor.selection = Selection::caret(5);
    plain(&mut app, KeyCode::KeyZ, Some("z"));
    app.handle_ime(Ime::Commit("中".into()));
    assert_eq!(note(&app), "a b az中");
    assert_eq!(app.app.search.query, "a");
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyZ, None);
    assert_eq!(note(&app), "a b az", "undo reaches the note");

    assert_eq!(app.app.search.match_summary(), (1, 2, false));
    plain(&mut app, KeyCode::F3, None);
    assert_eq!(app.app.editor.selection, Selection::new(4, 5));
    assert!(!app.app.search.has_keyboard(), "navigating leaves it");

    app.app.editor.selection = Selection::caret(3);
    click_query(&mut app);
    assert!(app.app.search.has_keyboard());
    assert_eq!(app.app.editor.selection, Selection::caret(3));

    click(&mut app, note_at.0, note_at.1);
    let selection = app.app.editor.selection;
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
    assert!(app.app.search.has_keyboard());
    assert_eq!(app.app.editor.selection, selection);
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
    assert!(!app.app.search.open);
}

/// A press on Preview in Split takes the keyboard from the panel as well: it composes nothing, so
/// the IME goes off, and closing or refocusing the panel brings the keyboard back to Source.
#[test]
fn a_press_on_preview_takes_the_keyboard_from_the_panel() {
    let mut app = searching(ViewMode::Split);
    let pane = app.view_geometry().unwrap().preview.unwrap();
    click(
        &mut app,
        f64::from(pane.x) + 40.0,
        f64::from(pane.y) + 300.0,
    );
    assert!(app.preview_focused);
    assert!(app.app.search.open);
    assert!(!app.app.search.has_keyboard());
    plain(&mut app, KeyCode::KeyZ, Some("z"));
    assert_eq!(note(&app), "a b a");
    assert_eq!(app.app.search.query, "a");
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
    assert!(app.app.search.has_keyboard());
    assert!(!app.preview_focused);
}

/// A composition keeps the keyboard where it is: the panel's field drops a press on the note, and
/// the note refuses a press on the panel and the shortcut, each with a notice.
#[test]
fn a_composition_keeps_the_keyboard() {
    let mut app = searching(ViewMode::Source);
    let pane = app.view_geometry().unwrap().source.unwrap();
    let note_at = (f64::from(pane.x) + 40.0, f64::from(pane.y) + 300.0);
    app.app.search.set_preedit("zh".into(), Some((0, 2)));
    click(&mut app, note_at.0, note_at.1);
    assert!(app.app.search.has_keyboard());
    assert!(app.app.search.is_composing());
    app.app.search.set_preedit(String::new(), None);

    click(&mut app, note_at.0, note_at.1);
    compose_in_note(&mut app);
    click_query(&mut app);
    assert!(!app.app.search.has_keyboard());
    assert!(app.app.editor.is_composing());
    assert_eq!(
        app.notice_text().as_deref(),
        Some("请先完成当前输入法组合，再打开查找。")
    );
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
    plain(&mut app, KeyCode::F3, None);
    assert!(!app.app.search.has_keyboard());
    assert!(app.app.editor.is_composing());
}

/// Tab never replaces selected text: it indents the touched lines, Shift+Tab takes the indent
/// back, and only a caret inserts four spaces. A composition keeps its Tab.
#[test]
fn tab_shifts_selected_lines_and_inserts_spaces_at_a_caret() {
    let mut app = in_view("one\ntwo", ViewMode::Source);
    app.app.editor.selection = Selection::new(0, 5);
    plain(&mut app, KeyCode::Tab, Some("\t"));
    assert_eq!(note(&app), "    one\n    two");
    assert_eq!(app.app.editor.selection, Selection::new(0, 13));
    press_key(&mut app, ModifiersState::SHIFT, KeyCode::Tab, Some("\t"));
    assert_eq!(note(&app), "one\ntwo");
    app.app.editor.selection = Selection::caret(1);
    plain(&mut app, KeyCode::Tab, Some("\t"));
    assert_eq!(note(&app), "o    ne\ntwo");
    compose_in_note(&mut app);
    press_key(&mut app, ModifiersState::SHIFT, KeyCode::Tab, Some("\t"));
    plain(&mut app, KeyCode::Tab, Some("\t"));
    assert_eq!(note(&app), "o    ne\ntwo");
}

/// On macOS a key held with Ctrl types and edits nothing, in the note or in Search; Windows'
/// AltGr, which is Ctrl+Alt, still types.
#[test]
fn an_unbound_modifier_types_nothing() {
    let mut app = in_view("text", ViewMode::Source);
    app.host.keymap = Keymap::cmd_standard();
    app.app.editor.selection = Selection::new(0, 4);
    for (code, text) in [
        (KeyCode::KeyA, Some("a")),
        (KeyCode::KeyE, Some("e")),
        (KeyCode::Backspace, None),
        (KeyCode::Enter, None),
        (KeyCode::Tab, None),
    ] {
        press_key(&mut app, ModifiersState::CONTROL, code, text);
    }
    assert_eq!(note(&app), "text");
    press_key(&mut app, ModifiersState::SUPER, KeyCode::KeyF, Some("f"));
    assert_eq!(app.app.search.query, "text");
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyA, Some("a"));
    assert_eq!(app.app.search.query, "text");

    let mut app = in_view("", ViewMode::Source);
    let alt_gr = ModifiersState::CONTROL | ModifiersState::ALT;
    press_key(&mut app, alt_gr, KeyCode::KeyE, Some("€"));
    assert_eq!(note(&app), "€");
}

/// Replace All from the keyboard leaves the caret where the edit put it, as the button does, even
/// when the replacement holds the query and so is a match itself.
#[test]
fn replace_all_from_the_keyboard_leaves_a_caret() {
    let mut app = in_view("a a", ViewMode::Source);
    app.app.editor.selection = Selection::new(0, 1);
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyH, None);
    plain(&mut app, KeyCode::KeyA, Some("a"));
    plain(&mut app, KeyCode::KeyA, Some("a"));
    assert_eq!(app.app.search.replacement, "aa");
    press_key(
        &mut app,
        ModifiersState::CONTROL | ModifiersState::SHIFT,
        KeyCode::Enter,
        None,
    );
    assert_eq!(note(&app), "aa aa");
    assert_eq!(app.app.editor.selection, Selection::caret(2));
}

/// Tab without a selection is an undo step of its own, not part of the typing before it.
#[test]
fn undoing_tab_keeps_the_text_typed_before_it() {
    let mut app = in_view("", ViewMode::Source);
    plain(&mut app, KeyCode::KeyZ, Some("z"));
    plain(&mut app, KeyCode::Tab, None);
    assert_eq!(note(&app), "z    ");
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyZ, None);
    assert_eq!(note(&app), "z");
}

/// With the keyboard in the note an open panel changes no key's meaning: each does what it does
/// with no panel at all, and the query stays.
#[test]
fn an_open_panel_leaves_the_notes_keys_as_they_are() {
    let text = format!("- item one\n{}", "line\n".repeat(100));
    for (modifiers, code, typed) in [
        (ModifiersState::empty(), KeyCode::Enter, None),
        (ModifiersState::empty(), KeyCode::Tab, None),
        (ModifiersState::empty(), KeyCode::Backspace, None),
        (ModifiersState::empty(), KeyCode::ArrowDown, None),
        (ModifiersState::empty(), KeyCode::PageDown, None),
        (ModifiersState::empty(), KeyCode::KeyZ, Some("z")),
        (ModifiersState::CONTROL, KeyCode::ArrowRight, None),
        (ModifiersState::CONTROL, KeyCode::Backspace, None),
        (ModifiersState::CONTROL, KeyCode::KeyA, None),
    ] {
        let run = |panel: bool| {
            let mut app = super::common_editing_tests::drawn(in_view(&text, ViewMode::Source));
            if panel {
                app.app.editor.selection = Selection::new(2, 6);
                press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
                app.yield_search_keyboard();
                assert_eq!(app.app.search.query, "item");
            }
            app.app.editor.selection = Selection::caret(10);
            press_key(&mut app, modifiers, code, typed);
            assert_eq!(app.app.search.open, panel);
            (note(&app).to_owned(), app.app.editor.selection)
        };
        assert_eq!(run(true), run(false), "{code:?}");
    }
}

/// Typing in the note while the panel is open rescans the matches and leaves the caret where the
/// typing put it.
#[test]
fn typing_in_the_note_rescans_and_moves_no_selection() {
    let mut app = searching(ViewMode::Source);
    app.yield_search_keyboard();
    app.app.editor.selection = Selection::caret(5);
    plain(&mut app, KeyCode::KeyA, Some("a"));
    assert_eq!(note(&app), "a b aa");
    assert_eq!(app.app.search.match_summary(), (1, 3, false));
    assert_eq!(app.app.editor.selection, Selection::caret(6));
}

/// From the note Esc closes the panel and Shift+F3 goes to the match before; a press anywhere on
/// the panel gives it the keyboard back.
#[test]
fn the_panel_answers_esc_shift_f3_and_a_press_from_the_note() {
    let mut app = in_view("a b a", ViewMode::Source);
    app.app.editor.selection = Selection::new(0, 1);
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
    app.yield_search_keyboard();
    app.app.editor.selection = Selection::caret(5);
    plain(&mut app, KeyCode::KeyA, Some("a"));
    assert_eq!(app.app.search.match_summary(), (1, 3, false));
    press_key(&mut app, ModifiersState::SHIFT, KeyCode::F3, None);
    assert_eq!(app.app.editor.selection, Selection::new(5, 6));
    press_key(&mut app, ModifiersState::SHIFT, KeyCode::F3, None);
    assert_eq!(app.app.editor.selection, Selection::new(4, 5));
    assert!(!app.app.search.has_keyboard());
    // The panel's own edge, above the field.
    let layout = app.search_layout().unwrap();
    let field = layout.field_spec(SearchField::Query, 1.0);
    let edge = (0..40)
        .map(|up| (f64::from(field.x), f64::from(field.y) - f64::from(up)))
        .take_while(|at| layout.hit((*at).into(), false).is_some())
        .last()
        .unwrap();
    assert!(
        f64::from(field.y) - edge.1 > 4.0,
        "the panel reaches past it"
    );
    click(&mut app, edge.0, edge.1);
    assert!(app.app.search.has_keyboard());
    assert_eq!(app.app.editor.selection, Selection::new(4, 5));
    app.yield_search_keyboard();
    plain(&mut app, KeyCode::Escape, None);
    assert!(!app.app.search.open);
    assert_eq!(app.app.editor.selection, Selection::new(4, 5));
}

/// What replaces a marked field whole: a paste and Delete, as typing and Backspace do; Ctrl+H
/// marks a replacement that is already there.
#[test]
fn a_marked_field_is_replaced_whole() {
    let mut app = searching(ViewMode::Source);
    app.dispatch(stickymd_app::instruction::AppIntent::WriteClipboard { text: "b".into() });
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyV, None);
    assert_eq!(app.app.search.query, "b");
    let mut app = searching(ViewMode::Source);
    plain(&mut app, KeyCode::Delete, None);
    assert_eq!(app.app.search.query, "");
    let mut app = searching(ViewMode::Source);
    app.app.search.replacement = "old".into();
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyH, None);
    assert!(app.app.search.field_is_marked(SearchField::Replacement));
    plain(&mut app, KeyCode::KeyN, Some("n"));
    assert_eq!(app.app.search.replacement, "n");
    assert_eq!(app.app.search.query, "a");
}

/// Everything that only takes the mark away: what is typed next joins the text that was marked.
#[test]
fn what_takes_the_mark_away_keeps_the_text() {
    type Step = fn(&mut HeadlessApp);
    let steps: [(&str, Step); 5] = [
        ("a press on the field", click_query),
        ("Tab to the other field and back", |app| {
            app.app.search.replace_visible = true;
            plain(app, KeyCode::Tab, None);
            plain(app, KeyCode::Tab, None);
        }),
        ("the next match", |app| plain(app, KeyCode::Enter, None)),
        ("the keyboard to the note and back", |app| {
            app.yield_search_keyboard();
            app.with_session(|app, _, out| app.focus_search(out));
        }),
        ("Preview and back", |app| {
            for mode in [ViewMode::Preview, ViewMode::Source] {
                app.dispatch_preview_intent(stickymd_app::instruction::PreviewIntent::SetViewMode(
                    mode,
                ));
            }
        }),
    ];
    for (name, step) in steps {
        let mut app = searching(ViewMode::Source);
        assert!(app.app.search.field_is_marked(SearchField::Query));
        step(&mut app);
        assert!(app.app.search.has_keyboard(), "{name}");
        assert!(
            !app.app.search.field_is_marked(SearchField::Query),
            "{name}"
        );
        plain(&mut app, KeyCode::KeyB, Some("b"));
        let query = &app.app.search.query;
        assert!(["ab", "ba"].contains(&query.as_str()), "{name}: {query}");
    }
}

/// Ctrl held on macOS takes away only what types and edits: Esc still closes the panel and F6/F7
/// still answer a waiting choice.
#[test]
fn an_unbound_modifier_keeps_esc_and_the_choices() {
    let mut app = searching(ViewMode::Source);
    app.host.keymap = Keymap::cmd_standard();
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::Escape, None);
    assert!(!app.app.search.open);
    for code in [KeyCode::F6, KeyCode::F7] {
        let mut app = in_view("text", ViewMode::Source);
        app.host.keymap = Keymap::cmd_standard();
        super::headless_tests::offer_recovery(&mut app, Some("disk"), None);
        let waiting = app.notice_text();
        assert!(waiting.is_some());
        press_key(&mut app, ModifiersState::CONTROL, code, None);
        assert_ne!(app.notice_text(), waiting, "{code:?} was taken");
    }
}
