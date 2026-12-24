//! Non-authoritative editor session and IME composition state.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#ime-semantics

use std::ops::Range;

use stickymd_core::{EditKind, Generation, Selection};
use stickymd_render::source::PreeditVisual;

use super::navigation::{
    logical_line_end, logical_line_start, next_grapheme_boundary, previous_grapheme_boundary,
};
use super::words::{line_at, word_at, word_step};
use crate::instruction::AppIntent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImeCompositionState {
    Inactive,
    Enabled,
    Preediting {
        text: String,
        cursor: Option<Range<usize>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImeSignal {
    Enabled,
    Disabled,
    Preedit {
        text: String,
        cursor: Option<Range<usize>>,
    },
    Commit(String),
}

/// Whose the note's composition is (plan 07 #composition-kept).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CompositionOwner {
    /// The input method's: its events make and end the composition.
    #[default]
    InputMethod,
    /// The note's: the input method was told to give it up, and the text waits to be written.
    /// Nothing the input method still sends reaches it.
    Note,
    /// Nobody's: it was written or dropped after the input method was told to give it up. A
    /// `Commit` that still comes is late; the next composition starts with `Enabled` or a preedit.
    Ended,
}

/// What a press selects and a drag from it extends by: one, two or three clicks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SelectionUnit {
    #[default]
    Character,
    Word,
    Line,
}

#[derive(Debug, Clone)]
pub struct EditorSession {
    /// Also what a composition replaces, and the only record of it: the input method ends the
    /// composition with an empty preedit before it commits, so nothing kept with the composition
    /// would still be there. While one is shown only a change of the text moves it.
    pub selection: Selection,
    /// The column the last vertical movement aimed for, in pixels; any other selection drops it.
    preferred_x: Option<f32>,
    pub ime: ImeCompositionState,
    composition_owner: CompositionOwner,
    pub dragging_selection: bool,
    /// The unit of the drag in progress, and what its press selected in that unit.
    drag_unit: SelectionUnit,
    drag_origin: Range<usize>,
    pub caret_visible: bool,
    pub focused: bool,
}

impl Default for EditorSession {
    fn default() -> Self {
        Self {
            selection: Selection::caret(0),
            preferred_x: None,
            ime: ImeCompositionState::Inactive,
            composition_owner: CompositionOwner::InputMethod,
            dragging_selection: false,
            drag_unit: SelectionUnit::Character,
            drag_origin: 0..0,
            caret_visible: true,
            focused: false,
        }
    }
}

impl EditorSession {
    pub fn is_composing(&self) -> bool {
        matches!(self.ime, ImeCompositionState::Preediting { .. })
    }

    pub fn preedit_visual(&self) -> Option<PreeditVisual> {
        match &self.ime {
            ImeCompositionState::Preediting { text, cursor } => Some(PreeditVisual {
                text: text.clone(),
                cursor: cursor.clone(),
                replacement: self.selection,
            }),
            ImeCompositionState::Inactive | ImeCompositionState::Enabled => None,
        }
    }

    pub fn handle_ime(
        &mut self,
        signal: ImeSignal,
        generation: Generation,
        timestamp_ms: u64,
    ) -> Option<AppIntent> {
        match self.composition_owner {
            CompositionOwner::InputMethod => {}
            CompositionOwner::Note => return None,
            CompositionOwner::Ended => match &signal {
                ImeSignal::Enabled => self.composition_owner = CompositionOwner::InputMethod,
                ImeSignal::Preedit { text, .. } if !text.is_empty() => {
                    self.composition_owner = CompositionOwner::InputMethod;
                }
                ImeSignal::Commit(_) => return None,
                ImeSignal::Preedit { .. } | ImeSignal::Disabled => {}
            },
        }
        match signal {
            ImeSignal::Enabled => {
                self.ime = ImeCompositionState::Enabled;
                None
            }
            ImeSignal::Disabled => {
                self.ime = ImeCompositionState::Inactive;
                None
            }
            ImeSignal::Preedit { text, cursor } => {
                if text.is_empty() {
                    self.ime = ImeCompositionState::Enabled;
                    return None;
                }
                let cursor = valid_preedit_cursor(&text, cursor);
                self.ime = ImeCompositionState::Preediting { text, cursor };
                None
            }
            ImeSignal::Commit(text) => {
                self.ime = ImeCompositionState::Enabled;
                if text.is_empty() {
                    return None;
                }
                Some(edit_intent(
                    generation,
                    self.selection,
                    text,
                    EditKind::ImeCommit,
                    timestamp_ms,
                ))
            }
        }
    }

    pub fn handle_keyboard_text(
        &mut self,
        text: &str,
        generation: Generation,
        timestamp_ms: u64,
    ) -> Option<AppIntent> {
        if self.is_composing() || text.is_empty() {
            return None;
        }
        Some(edit_intent(
            generation,
            self.selection,
            text.to_owned(),
            EditKind::Typing,
            timestamp_ms,
        ))
    }

    pub fn insert(
        &self,
        generation: Generation,
        text: impl Into<String>,
        kind: EditKind,
        timestamp_ms: u64,
    ) -> AppIntent {
        edit_intent(generation, self.selection, text.into(), kind, timestamp_ms)
    }

    pub fn backspace(
        &self,
        text: &str,
        generation: Generation,
        timestamp_ms: u64,
    ) -> Option<AppIntent> {
        self.delete(EditKind::Backspace, generation, timestamp_ms, |caret| {
            previous_grapheme_boundary(text, caret)..caret
        })
    }

    pub fn delete_forward(
        &self,
        text: &str,
        generation: Generation,
        timestamp_ms: u64,
    ) -> Option<AppIntent> {
        self.delete(EditKind::DeleteForward, generation, timestamp_ms, |caret| {
            caret..next_grapheme_boundary(text, caret)
        })
    }

    /// Every deletion key: the selection goes, or what `beside` finds next to a caret, which undo
    /// then records as `kind`. Nothing to delete is no edit.
    fn delete(
        &self,
        kind: EditKind,
        expected_generation: Generation,
        timestamp_ms: u64,
        beside: impl FnOnce(usize) -> Range<usize>,
    ) -> Option<AppIntent> {
        if self.is_composing() {
            return None;
        }
        let (range, kind) = if self.selection.is_collapsed() {
            (beside(self.selection.active.byte), kind)
        } else {
            (
                self.selection.normalized_range(),
                EditKind::SelectionReplace,
            )
        };
        (!range.is_empty()).then_some(AppIntent::Delete {
            expected_generation,
            range,
            selection: self.selection,
            kind,
            timestamp_ms,
        })
    }

    pub fn move_horizontal(&mut self, text: &str, direction: i32, extend: bool) {
        let target = if !extend && !self.selection.is_collapsed() {
            if direction < 0 {
                self.selection.start()
            } else {
                self.selection.end()
            }
        } else if direction < 0 {
            previous_grapheme_boundary(text, self.selection.active.byte)
        } else {
            next_grapheme_boundary(text, self.selection.active.byte)
        };
        self.move_to(target, extend);
    }

    /// One word-wise step (plan 07 #common-editing), from the active end even with a selection.
    pub fn move_word(&mut self, text: &str, forward: bool, extend: bool) {
        let step = word_step(text, self.selection.active.byte, forward);
        if extend && self.selection.is_collapsed() {
            self.select(Selection::caret(step.anchor.byte));
        }
        self.move_to(step.active.byte, extend);
    }

    /// Deletes the selection, or without one what a word-wise step would cross. Each is an undo
    /// step of its own, hence not a groupable kind.
    pub fn delete_word(
        &self,
        text: &str,
        forward: bool,
        generation: Generation,
        timestamp_ms: u64,
    ) -> Option<AppIntent> {
        self.delete(EditKind::Other, generation, timestamp_ms, |caret| {
            word_step(text, caret, forward).normalized_range()
        })
    }

    /// A press on the note starts a selection drag. `hit` is the boundary nearest the pointer,
    /// where a caret goes; `under` starts the character below it, which names the word or line.
    /// `extend` (Shift) moves only the active end.
    pub fn press_selection(
        &mut self,
        text: &str,
        (hit, under): (usize, usize),
        unit: SelectionUnit,
        extend: bool,
    ) {
        self.drag_unit = if extend {
            SelectionUnit::Character
        } else {
            unit
        };
        self.dragging_selection = true;
        if self.drag_unit == SelectionUnit::Character {
            self.move_to(hit, extend);
            return;
        }
        self.drag_origin = unit_at(text, under, self.drag_unit);
        self.select(Selection::new(self.drag_origin.start, self.drag_origin.end));
    }

    /// The drag reached `hit`/`under` (as in `press_selection`). By word or line, the selection
    /// always holds what the press selected, so a pointer that trembles cannot shrink it.
    pub fn drag_selection(&mut self, text: &str, (hit, under): (usize, usize)) {
        if self.drag_unit == SelectionUnit::Character {
            self.select(Selection::new(self.selection.anchor.byte, hit));
            return;
        }
        let origin = self.drag_origin.clone();
        let reached = unit_at(text, under, self.drag_unit);
        self.select(if reached.start < origin.start {
            Selection::new(origin.end, reached.start)
        } else {
            Selection::new(origin.start, reached.end.max(origin.end))
        });
    }

    pub fn move_line_boundary(&mut self, text: &str, end: bool, extend: bool) {
        let active = self.selection.active.byte;
        let target = if end {
            logical_line_end(text, active)
        } else {
            logical_line_start(text, active)
        };
        self.move_to(target, extend);
    }

    pub fn move_document_boundary(&mut self, text_len: usize, end: bool, extend: bool) {
        self.move_to(if end { text_len } else { 0 }, extend);
    }

    pub fn move_to(&mut self, byte: usize, extend: bool) {
        self.select(if extend {
            Selection::new(self.selection.anchor.byte, byte)
        } else {
            Selection::caret(byte)
        });
    }

    /// Up, Down and the page keys: to `byte`, still aiming for the column at `x`.
    pub fn move_to_column(&mut self, byte: usize, x: f32, extend: bool) {
        self.move_to(byte, extend);
        self.preferred_x = Some(x);
    }

    /// The column a vertical movement started from; `None` aims for the caret's own.
    pub const fn preferred_x(&self) -> Option<f32> {
        self.preferred_x
    }

    /// Every key, press and search that puts a selection somewhere comes through here. A
    /// composition keeps the one it began over (plan 07 #ime-semantics).
    pub fn select(&mut self, selection: Selection) {
        if !self.is_composing() {
            self.place(selection);
        }
    }

    /// Nothing of the last selection stays behind.
    fn place(&mut self, selection: Selection) {
        self.selection = selection;
        self.preferred_x = None;
        self.caret_visible = true;
    }

    /// The input method no longer owns the composition; its text stays shown until
    /// `take_composition` or `cancel_preedit`. `true` when the input method has to be told.
    pub(crate) fn hold_composition(&mut self) -> bool {
        let taken_over =
            self.is_composing() && self.composition_owner == CompositionOwner::InputMethod;
        if taken_over {
            self.composition_owner = CompositionOwner::Note;
        }
        taken_over
    }

    /// Whether the composition waits to be written, out of the input method's reach.
    pub fn holds_composition(&self) -> bool {
        self.composition_owner == CompositionOwner::Note
    }

    /// Ends a held composition and hands over its text and what it replaces.
    pub(crate) fn take_composition(&mut self) -> Option<(String, Selection)> {
        if !self.holds_composition() {
            return None;
        }
        self.composition_owner = CompositionOwner::Ended;
        match std::mem::replace(&mut self.ime, ImeCompositionState::Enabled) {
            ImeCompositionState::Preediting { text, .. } => Some((text, self.selection)),
            ImeCompositionState::Inactive | ImeCompositionState::Enabled => None,
        }
    }

    /// Drops the composition while it is the input method's, whose events the note does not take
    /// now. A held one is out of the input method's reach and stays.
    pub fn cancel_input_method_preedit(&mut self) {
        if !self.holds_composition() {
            self.cancel_preedit();
        }
    }

    /// Drops the composition, a held one too.
    pub fn cancel_preedit(&mut self) {
        if self.holds_composition() {
            self.composition_owner = CompositionOwner::Ended;
        }
        self.ime = match self.ime {
            ImeCompositionState::Inactive => ImeCompositionState::Inactive,
            ImeCompositionState::Enabled | ImeCompositionState::Preediting { .. } => {
                ImeCompositionState::Enabled
            }
        };
    }

    /// The text changed. A word or line drag resumes from the new caret; a composition commits
    /// there and replaces nothing, since what it stood for may be other text by now.
    pub fn accept_document_selection(&mut self, selection: Selection) {
        let by_unit = self.dragging_selection && self.drag_unit != SelectionUnit::Character;
        self.drag_unit = SelectionUnit::Character;
        self.place(if by_unit || self.is_composing() {
            Selection::caret(selection.active.byte)
        } else {
            selection
        });
    }
}

fn unit_at(text: &str, byte: usize, unit: SelectionUnit) -> Range<usize> {
    match unit {
        SelectionUnit::Character => byte..byte,
        SelectionUnit::Word => word_at(text, byte),
        SelectionUnit::Line => line_at(text, byte),
    }
}

fn edit_intent(
    generation: Generation,
    selection: Selection,
    inserted: String,
    kind: EditKind,
    timestamp_ms: u64,
) -> AppIntent {
    AppIntent::Edit {
        expected_generation: generation,
        selection,
        inserted,
        kind,
        timestamp_ms,
    }
}

fn valid_preedit_cursor(text: &str, cursor: Option<Range<usize>>) -> Option<Range<usize>> {
    cursor.filter(|range| {
        range.start <= range.end
            && range.end <= text.len()
            && text.is_char_boundary(range.start)
            && text.is_char_boundary(range.end)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preedit_updates_only_session_and_commit_emits_one_intent() {
        let generation = Generation::initial();
        let mut session = EditorSession {
            selection: Selection::new(0, 3),
            ..EditorSession::default()
        };
        assert_eq!(session.handle_ime(ImeSignal::Enabled, generation, 0), None);
        assert_eq!(
            session.handle_ime(
                ImeSignal::Preedit {
                    text: "nihao".to_owned(),
                    cursor: Some(5..5),
                },
                generation,
                1,
            ),
            None
        );
        let intent = session
            .handle_ime(ImeSignal::Commit("你好".to_owned()), generation, 2)
            .unwrap();
        assert!(matches!(
            intent,
            AppIntent::Edit {
                selection,
                kind: EditKind::ImeCommit,
                ..
            } if selection == Selection::new(0, 3)
        ));
        assert!(!session.is_composing());
    }

    #[test]
    fn keyboard_text_after_commit_is_not_guessed_to_be_a_duplicate() {
        let generation = Generation::initial();
        let mut session = EditorSession::default();
        session.handle_ime(ImeSignal::Enabled, generation, 0);
        session.handle_ime(
            ImeSignal::Preedit {
                text: "nihao".to_owned(),
                cursor: None,
            },
            generation,
            1,
        );
        assert!(
            session
                .handle_keyboard_text("nihao", generation, 2)
                .is_none()
        );
        assert!(
            session
                .handle_ime(ImeSignal::Commit("你好".to_owned()), generation, 3)
                .is_some()
        );
        assert!(
            session
                .handle_keyboard_text("你好", generation, 4)
                .is_some()
        );
    }

    /// A held composition is the note's: only the note writes or drops it, and what the input
    /// method sends about it is late from then on.
    #[test]
    fn a_held_composition_is_out_of_the_input_methods_reach() {
        let generation = Generation::initial();
        let preedit = |text: &str| ImeSignal::Preedit {
            text: text.to_owned(),
            cursor: None,
        };
        let sent = || {
            [
                preedit(""),
                ImeSignal::Commit("你好".to_owned()),
                preedit("hao"),
                ImeSignal::Disabled,
                ImeSignal::Enabled,
            ]
        };
        let mut session = EditorSession {
            selection: Selection::new(2, 5),
            ..EditorSession::default()
        };
        assert!(!session.hold_composition(), "nothing to hold");
        session.handle_ime(preedit("ni"), generation, 0);
        assert!(session.hold_composition());
        assert!(!session.hold_composition(), "the input method is told once");
        for signal in sent() {
            assert_eq!(session.handle_ime(signal, generation, 1), None);
            session.cancel_input_method_preedit();
            assert!(session.is_composing());
        }
        assert_eq!(
            session.take_composition(),
            Some(("ni".to_owned(), Selection::new(2, 5)))
        );
        assert_eq!(session.take_composition(), None);
        // Dropped instead of taken, it leaves the same guard behind.
        session.handle_ime(preedit("ni"), generation, 2);
        session.hold_composition();
        session.cancel_preedit();
        assert!(!session.is_composing());
        for signal in sent().into_iter().take(2) {
            assert_eq!(session.handle_ime(signal, generation, 3), None);
        }
        // `Enabled` alone starts the next one: its text may come without a preedit.
        session.handle_ime(ImeSignal::Enabled, generation, 3);
        let next = session.handle_ime(ImeSignal::Commit("好".to_owned()), generation, 3);
        assert!(next.is_some());
        // The input method's own composition does go.
        session.handle_ime(preedit("hao"), generation, 4);
        session.cancel_input_method_preedit();
        assert!(!session.is_composing());
    }

    #[test]
    fn empty_preedit_cancels_without_intent() {
        let generation = Generation::initial();
        let mut session = EditorSession::default();
        session.handle_ime(ImeSignal::Enabled, generation, 0);
        session.handle_ime(
            ImeSignal::Preedit {
                text: "x".to_owned(),
                cursor: None,
            },
            generation,
            1,
        );
        assert_eq!(
            session.handle_ime(
                ImeSignal::Preedit {
                    text: String::new(),
                    cursor: None,
                },
                generation,
                2,
            ),
            None
        );
        assert_eq!(session.ime, ImeCompositionState::Enabled);
    }

    /// With nothing else going on, the selection is what a commit replaces: after the empty
    /// preedit that ends its composition, after a cancelled one, and without any.
    #[test]
    fn a_commit_replaces_the_selection() {
        let generation = Generation::initial();
        let preedit = |text: &str| ImeSignal::Preedit {
            text: text.to_owned(),
            cursor: None,
        };
        let selected = Selection::new(2, 5);
        for before in [
            vec![
                ImeSignal::Enabled,
                preedit("ni"),
                preedit("nihao"),
                preedit(""),
            ],
            vec![ImeSignal::Enabled, preedit("ni"), preedit(""), preedit("")],
            vec![],
        ] {
            let mut session = EditorSession {
                selection: selected,
                ..EditorSession::default()
            };
            for signal in before {
                assert_eq!(session.handle_ime(signal, generation, 0), None);
                assert_eq!(session.selection, selected);
            }
            let commit = session.handle_ime(ImeSignal::Commit("你好".to_owned()), generation, 1);
            assert!(matches!(
                commit,
                Some(AppIntent::Edit { selection, .. }) if selection == selected
            ));
        }
    }

    #[test]
    fn backspace_and_delete_remove_complete_graphemes() {
        for grapheme in ["a", "中", "é", "e\u{301}", "🙂", "👨‍👩‍👧‍👦", "🇨🇳"]
        {
            let backspace = EditorSession {
                selection: Selection::caret(grapheme.len()),
                ..EditorSession::default()
            }
            .backspace(grapheme, Generation::initial(), 0)
            .unwrap();
            assert!(matches!(
                backspace,
                AppIntent::Delete { range, selection, .. }
                    if range == (0..grapheme.len())
                        && selection == Selection::caret(grapheme.len())
            ));

            let delete = EditorSession::default()
                .delete_forward(grapheme, Generation::initial(), 0)
                .unwrap();
            assert!(matches!(
                delete,
                AppIntent::Delete { range, selection, .. }
                    if range == (0..grapheme.len()) && selection == Selection::caret(0)
            ));
        }
    }

    #[test]
    fn movement_preserves_or_extends_selection_direction() {
        let text = "a中🙂";
        let mut session = EditorSession {
            selection: Selection::caret(text.len()),
            ..EditorSession::default()
        };
        session.move_horizontal(text, -1, true);
        assert_eq!(session.selection, Selection::new(text.len(), 4));
        session.move_horizontal(text, -1, true);
        assert_eq!(session.selection, Selection::new(text.len(), 1));
        session.move_horizontal(text, -1, false);
        assert_eq!(session.selection, Selection::caret(1));
    }
}
