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

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollState {
    pub line: usize,
    pub vertical_px: f32,
    pub horizontal_px: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImeCompositionState {
    Inactive,
    Enabled,
    Preediting {
        text: String,
        cursor: Option<Range<usize>>,
        replacement: Selection,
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
    pub selection: Selection,
    pub scroll: ScrollState,
    pub preferred_x: Option<f32>,
    pub ime: ImeCompositionState,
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
            scroll: ScrollState::default(),
            preferred_x: None,
            ime: ImeCompositionState::Inactive,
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
            ImeCompositionState::Preediting {
                text,
                cursor,
                replacement,
            } => Some(PreeditVisual {
                text: text.clone(),
                cursor: cursor.clone(),
                replacement: *replacement,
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
                let replacement = match &self.ime {
                    ImeCompositionState::Preediting { replacement, .. } => *replacement,
                    ImeCompositionState::Inactive | ImeCompositionState::Enabled => self.selection,
                };
                let cursor = valid_preedit_cursor(&text, cursor);
                self.ime = ImeCompositionState::Preediting {
                    text,
                    cursor,
                    replacement,
                };
                None
            }
            ImeSignal::Commit(text) => {
                let replacement = match &self.ime {
                    ImeCompositionState::Preediting { replacement, .. } => *replacement,
                    ImeCompositionState::Inactive | ImeCompositionState::Enabled => self.selection,
                };
                self.ime = ImeCompositionState::Enabled;
                if text.is_empty() {
                    return None;
                }
                Some(edit_intent(
                    generation,
                    replacement,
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
        if self.is_composing() {
            return None;
        }
        let selection = if self.selection.is_collapsed() {
            let active = self.selection.active.byte;
            if active == 0 {
                return None;
            }
            Selection::new(previous_grapheme_boundary(text, active), active)
        } else {
            self.selection
        };
        Some(edit_intent(
            generation,
            selection,
            String::new(),
            if self.selection.is_collapsed() {
                EditKind::Backspace
            } else {
                EditKind::SelectionReplace
            },
            timestamp_ms,
        ))
    }

    pub fn delete_forward(
        &self,
        text: &str,
        generation: Generation,
        timestamp_ms: u64,
    ) -> Option<AppIntent> {
        if self.is_composing() {
            return None;
        }
        let selection = if self.selection.is_collapsed() {
            let active = self.selection.active.byte;
            let next = next_grapheme_boundary(text, active);
            if next == active {
                return None;
            }
            Selection::new(active, next)
        } else {
            self.selection
        };
        Some(edit_intent(
            generation,
            selection,
            String::new(),
            if self.selection.is_collapsed() {
                EditKind::DeleteForward
            } else {
                EditKind::SelectionReplace
            },
            timestamp_ms,
        ))
    }

    pub fn move_horizontal(&mut self, text: &str, direction: i32, extend: bool) {
        if self.is_composing() {
            return;
        }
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
        if !self.is_composing() {
            let step = word_step(text, self.selection.active.byte, forward);
            if extend && self.selection.is_collapsed() {
                self.selection = Selection::caret(step.anchor.byte);
            }
            self.move_to(step.active.byte, extend);
        }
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
        if self.is_composing() {
            return None;
        }
        let (selection, kind) = if self.selection.is_collapsed() {
            let step = word_step(text, self.selection.active.byte, forward);
            if step.is_collapsed() {
                return None;
            }
            (
                Selection::new(step.active.byte, step.anchor.byte),
                EditKind::Other,
            )
        } else {
            (self.selection, EditKind::SelectionReplace)
        };
        Some(edit_intent(
            generation,
            selection,
            String::new(),
            kind,
            timestamp_ms,
        ))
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
        self.selection = Selection::new(self.drag_origin.start, self.drag_origin.end);
        self.preferred_x = None;
        self.caret_visible = true;
    }

    /// The drag reached `hit`/`under` (as in `press_selection`). By word or line, the selection
    /// always holds what the press selected, so a pointer that trembles cannot shrink it.
    pub fn drag_selection(&mut self, text: &str, (hit, under): (usize, usize)) {
        if self.drag_unit == SelectionUnit::Character {
            self.selection = Selection::new(self.selection.anchor.byte, hit);
            return;
        }
        let origin = &self.drag_origin;
        let reached = unit_at(text, under, self.drag_unit);
        self.selection = if reached.start < origin.start {
            Selection::new(origin.end, reached.start)
        } else {
            Selection::new(origin.start, reached.end.max(origin.end))
        };
    }

    pub fn move_line_boundary(&mut self, text: &str, end: bool, extend: bool) {
        if self.is_composing() {
            return;
        }
        let active = self.selection.active.byte;
        let target = if end {
            logical_line_end(text, active)
        } else {
            logical_line_start(text, active)
        };
        self.move_to(target, extend);
    }

    pub fn move_document_boundary(&mut self, text_len: usize, end: bool, extend: bool) {
        if !self.is_composing() {
            self.move_to(if end { text_len } else { 0 }, extend);
        }
    }

    pub fn move_to(&mut self, byte: usize, extend: bool) {
        self.selection = if extend {
            Selection::new(self.selection.anchor.byte, byte)
        } else {
            Selection::caret(byte)
        };
        self.preferred_x = None;
        self.caret_visible = true;
    }

    pub fn cancel_preedit(&mut self) {
        self.ime = match self.ime {
            ImeCompositionState::Inactive => ImeCompositionState::Inactive,
            ImeCompositionState::Enabled | ImeCompositionState::Preediting { .. } => {
                ImeCompositionState::Enabled
            }
        };
    }

    /// A word or line drag resumes from the new caret after the text changes.
    pub fn accept_document_selection(&mut self, selection: Selection) {
        self.selection = if self.dragging_selection && self.drag_unit != SelectionUnit::Character {
            Selection::caret(selection.active.byte)
        } else {
            selection
        };
        self.drag_unit = SelectionUnit::Character;
        self.preferred_x = None;
        self.caret_visible = true;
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
                AppIntent::Edit { selection, .. }
                    if selection.normalized_range() == (0..grapheme.len())
            ));

            let delete = EditorSession::default()
                .delete_forward(grapheme, Generation::initial(), 0)
                .unwrap();
            assert!(matches!(
                delete,
                AppIntent::Edit { selection, .. }
                    if selection.normalized_range() == (0..grapheme.len())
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
