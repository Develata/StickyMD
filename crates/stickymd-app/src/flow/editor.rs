//! The sole interaction-to-document mutation coordinator.
//!
//! plan_ref: docs/plan/03_system_architecture.md#flow-coordination

use std::cell::Cell;
use std::ops::Range;

use stickymd_core::{
    AssetEffect, CursorSnapshot, DocumentError, DocumentSnapshot, DocumentState, EditKind,
    EditMeta, EditRequest, ExternalFileFact, Generation, Hash32, MAX_NOTE_BYTES, Selection,
    TextDelta,
};
use stickymd_render::list_continuation::{ListEnter, list_enter};
use stickymd_render::math_action::run_math_action;
use stickymd_render::preview::SemanticConversionError;
use thiserror::Error;

use super::{ClipboardError, ClipboardPaste, ClipboardPort, PendingAssetPaste};
use crate::instruction::AppIntent;
use crate::line_shift::shift_lines;
use crate::source_search::{ReplacementTooLong, literal_range_matches, replace_all_literal};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEffect {
    DocumentChanged {
        generation: Generation,
        selection: Selection,
        delta: TextDelta,
        asset_effects: Vec<AssetEffect>,
        /// What a Replace All or a delimiter conversion changed, for the notice that says so.
        count: Option<ChangeCount>,
    },
    AssetPasteRequested(PendingAssetPaste),
    /// A durable external fact replaced canonical text. The shell must fully
    /// resync disposable projections and request runtime asset convergence;
    /// neither follow-up is optional at this boundary.
    ExternalDocumentReconciled {
        generation: Generation,
    },
    ClipboardWritten,
    NoOp,
}

/// How many places a Replace All or a delimiter conversion changed (plan 09 #notices: the
/// replacement and conversion counts are success notices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeCount {
    Replaced(usize),
    Converted(usize),
}

impl AppEffect {
    /// This change with the count that reports it; any other effect is left as it is.
    fn counted(self, count: ChangeCount) -> Self {
        match self {
            Self::DocumentChanged {
                generation,
                selection,
                delta,
                asset_effects,
                ..
            } => Self::DocumentChanged {
                generation,
                selection,
                delta,
                asset_effects,
                count: Some(count),
            },
            other => other,
        }
    }
}

/// Borrowed, immutable observation of the canonical document.
///
/// It cannot outlive the coordinator borrow and cannot mutate or become a
/// second text authority. Owned snapshots remain explicit O(n) boundaries.
#[derive(Debug, Clone, Copy)]
pub struct EditorDocumentView<'a> {
    pub text: &'a str,
    pub generation: Generation,
    pub dirty: bool,
    pub base_disk_hash: Option<Hash32>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditorFlowError {
    #[error(transparent)]
    Document(#[from] DocumentError),
    #[error(transparent)]
    Clipboard(#[from] ClipboardError),
    #[error(transparent)]
    SemanticConversion(#[from] SemanticConversionError),
    #[error("literal search range no longer matches the current canonical document")]
    SearchRangeMismatch,
}

pub struct EditorCoordinator<C> {
    document: DocumentState,
    clipboard: C,
    /// O(n) snapshots taken, for the Phase 15 hot-path gate (plan 10).
    snapshots_taken: Cell<u64>,
}

impl<C: ClipboardPort> EditorCoordinator<C> {
    pub fn new(document: DocumentState, clipboard: C) -> Self {
        Self {
            document,
            clipboard,
            snapshots_taken: Cell::new(0),
        }
    }

    pub fn empty(clipboard: C) -> Self {
        Self::new(
            DocumentState::empty(stickymd_core::LineEnding::Crlf),
            clipboard,
        )
    }

    pub fn snapshot(&self) -> DocumentSnapshot {
        self.snapshots_taken.set(self.snapshots_taken.get() + 1);
        self.document.snapshot()
    }

    /// How many O(n) snapshots this coordinator has taken.
    pub fn snapshots_taken(&self) -> u64 {
        self.snapshots_taken.get()
    }

    pub fn managed_ref_counts(
        &self,
    ) -> std::collections::HashMap<stickymd_core::ManagedAssetName, usize> {
        self.document.managed_ref_counts().clone()
    }

    pub fn view(&self) -> EditorDocumentView<'_> {
        EditorDocumentView {
            text: self.document.text(),
            generation: self.document.generation(),
            dirty: self.document.is_dirty(),
            base_disk_hash: self.document.base_disk_hash(),
        }
    }

    /// Whether one undo would take back replacing `selection` by `inserted`.
    pub fn can_undo_replacing(&self, selection: Selection, inserted: &str) -> bool {
        self.document
            .can_undo_replacing(selection.normalized_range(), inserted)
    }

    /// Reads text for transient shell inputs without exposing clipboard
    /// ownership or bypassing the execution-domain port.
    pub fn read_clipboard_text(&mut self) -> Result<Option<String>, EditorFlowError> {
        self.clipboard.read_text().map_err(Into::into)
    }

    pub fn acknowledge_persisted(
        &mut self,
        generation: Generation,
        fingerprint: Hash32,
    ) -> Result<(), EditorFlowError> {
        self.document
            .acknowledge_persisted(generation, fingerprint)
            .map_err(Into::into)
    }

    pub fn reconcile_external(
        &mut self,
        fact: &ExternalFileFact,
    ) -> Result<Generation, EditorFlowError> {
        self.document
            .replace_from_reconciliation(&fact.text, fact.line_ending, fact.fingerprint)
            .map_err(Into::into)
    }

    pub fn reconcile_external_for_runtime(
        &mut self,
        fact: &ExternalFileFact,
    ) -> Result<AppEffect, EditorFlowError> {
        let generation = self.reconcile_external(fact)?;
        Ok(AppEffect::ExternalDocumentReconciled { generation })
    }

    pub fn load_unpersisted_recovery(
        &mut self,
        text: &str,
        line_ending: stickymd_core::LineEnding,
    ) -> Result<Generation, EditorFlowError> {
        self.document
            .replace_from_unpersisted_recovery(text, line_ending)
            .map_err(Into::into)
    }

    pub fn reset_to_missing_document(
        &mut self,
        new_note: stickymd_core::LineEnding,
    ) -> Result<Generation, EditorFlowError> {
        self.document
            .reset_to_missing_document(new_note)
            .map_err(Into::into)
    }

    pub fn dispatch(&mut self, intent: AppIntent) -> Result<AppEffect, EditorFlowError> {
        match intent {
            AppIntent::Edit {
                expected_generation,
                selection,
                inserted,
                kind,
                timestamp_ms,
            } => self.replace(expected_generation, selection, inserted, kind, timestamp_ms),
            AppIntent::Delete {
                expected_generation,
                range,
                selection,
                kind,
                timestamp_ms,
            } => {
                let caret = CursorSnapshot::caret(range.start);
                self.commit(EditRequest::new(
                    expected_generation,
                    range,
                    String::new(),
                    CursorSnapshot::new(selection),
                    caret,
                    EditMeta::new(kind, timestamp_ms),
                ))
            }
            // With nothing to undo or redo the key does nothing (plan 07 #source-editor).
            AppIntent::Undo => {
                let outcome = match self.document.undo() {
                    Err(DocumentError::UndoUnavailable) => return Ok(AppEffect::NoOp),
                    outcome => outcome?,
                };
                Ok(AppEffect::DocumentChanged {
                    generation: outcome.generation,
                    selection: outcome.cursor.selection,
                    delta: outcome.delta,
                    asset_effects: outcome.asset_effects,
                    count: None,
                })
            }
            AppIntent::Redo => {
                let outcome = match self.document.redo() {
                    Err(DocumentError::RedoUnavailable) => return Ok(AppEffect::NoOp),
                    outcome => outcome?,
                };
                Ok(AppEffect::DocumentChanged {
                    generation: outcome.generation,
                    selection: outcome.cursor.selection,
                    delta: outcome.delta,
                    asset_effects: outcome.asset_effects,
                    count: None,
                })
            }
            AppIntent::CopySelection {
                expected_generation,
                selection,
            } => self.copy(expected_generation, selection),
            AppIntent::CutSelection {
                expected_generation,
                selection,
                timestamp_ms,
            } => self.cut(expected_generation, selection, timestamp_ms),
            AppIntent::PasteClipboard {
                expected_generation,
                selection,
                timestamp_ms,
            } => self.paste_clipboard(expected_generation, selection, timestamp_ms),
            AppIntent::ConvertLatexMathDelimiters {
                expected_generation,
                selection,
                scope_to_selection,
                timestamp_ms,
            } => self.convert_math_delimiters(
                expected_generation,
                selection,
                scope_to_selection,
                timestamp_ms,
            ),
            AppIntent::ReplaceLiteralMatch {
                expected_generation,
                range,
                query,
                replacement,
                options,
                timestamp_ms,
            } => {
                self.require_generation(expected_generation)?;
                if !literal_range_matches(self.document.text(), range.clone(), &query, options) {
                    return Err(EditorFlowError::SearchRangeMismatch);
                }
                self.replace(
                    expected_generation,
                    Selection::new(range.start, range.end),
                    replacement,
                    EditKind::SelectionReplace,
                    timestamp_ms,
                )
            }
            AppIntent::ReplaceAllLiteral {
                expected_generation,
                selection,
                query,
                replacement,
                options,
                timestamp_ms,
            } => {
                self.require_generation(expected_generation)?;
                // One delta covers every match, but the undo step keeps the user's own selection:
                // restoring the replaced range would leave it all selected, and the next key would
                // replace it.
                let text = self.document.text();
                let replaced = replace_all_literal(
                    text,
                    &query,
                    &normalize_runtime_newlines(replacement),
                    options,
                    selection.normalized_range().end,
                    // A longer one makes a note that the document refuses anyway.
                    text.len().max(MAX_NOTE_BYTES as usize),
                )
                .map_err(|ReplacementTooLong| DocumentError::TooLarge)?;
                let Some(replaced) = replaced else {
                    return Ok(AppEffect::NoOp);
                };
                self.commit(EditRequest::new(
                    expected_generation,
                    replaced.range,
                    replaced.text,
                    CursorSnapshot::new(selection),
                    CursorSnapshot::caret(replaced.caret),
                    EditMeta::new(EditKind::Other, timestamp_ms),
                ))
                .map(|effect| effect.counted(ChangeCount::Replaced(replaced.count)))
            }
            AppIntent::ShiftLines {
                expected_generation,
                selection,
                shift,
                timestamp_ms,
            } => {
                self.require_generation(expected_generation)?;
                self.require_selection(selection)?;
                let Some(shifted) = shift_lines(self.document.text(), selection, shift) else {
                    return Ok(AppEffect::NoOp);
                };
                self.commit(EditRequest::new(
                    expected_generation,
                    shifted.range,
                    shifted.text,
                    CursorSnapshot::new(selection),
                    CursorSnapshot::new(shifted.selection),
                    EditMeta::new(EditKind::Other, timestamp_ms),
                ))
            }
            AppIntent::InsertNewline {
                expected_generation,
                selection,
                timestamp_ms,
            } => {
                self.require_generation(expected_generation)?;
                self.require_selection(selection)?;
                let special = selection
                    .is_collapsed()
                    .then(|| list_enter(self.document.text(), selection.active.byte))
                    .flatten();
                let (range, inserted) = match special {
                    Some(ListEnter::End(marker)) => (marker, String::new()),
                    Some(ListEnter::Continue(next)) => (selection.normalized_range(), next),
                    None => (selection.normalized_range(), "\n".to_owned()),
                };
                let caret = Selection::caret(range.start + inserted.len());
                self.commit(EditRequest::new(
                    expected_generation,
                    range,
                    inserted,
                    CursorSnapshot::new(selection),
                    CursorSnapshot::new(caret),
                    EditMeta::new(EditKind::Newline, timestamp_ms),
                ))
            }
            AppIntent::WriteClipboard { text } => {
                if text.is_empty() {
                    Ok(AppEffect::NoOp)
                } else {
                    self.clipboard.write_text(&text)?;
                    Ok(AppEffect::ClipboardWritten)
                }
            }
        }
    }

    pub fn commit_prepared_paste(
        &mut self,
        expected_generation: Generation,
        selection: Selection,
        markdown: String,
        timestamp_ms: u64,
    ) -> Result<AppEffect, EditorFlowError> {
        self.replace(
            expected_generation,
            selection,
            markdown,
            EditKind::Paste,
            timestamp_ms,
        )
    }

    fn replace(
        &mut self,
        expected_generation: Generation,
        selection: Selection,
        inserted: String,
        kind: EditKind,
        timestamp_ms: u64,
    ) -> Result<AppEffect, EditorFlowError> {
        let inserted = normalize_runtime_newlines(inserted);
        let range = selection.normalized_range();
        let effective_kind = if !selection.is_collapsed() && kind == EditKind::Typing {
            EditKind::SelectionReplace
        } else {
            kind
        };
        let cursor_after = CursorSnapshot::caret(range.start + inserted.len());
        self.commit(EditRequest::new(
            expected_generation,
            range,
            inserted,
            CursorSnapshot::new(selection),
            cursor_after,
            EditMeta::new(effective_kind, timestamp_ms),
        ))
    }

    /// Applies one edit; the selection after it is the request's `cursor_after`.
    fn commit(&mut self, request: EditRequest) -> Result<AppEffect, EditorFlowError> {
        let cursor_after = request.cursor_after;
        let outcome = self.document.edit(request)?;
        let Some(delta) = outcome.delta else {
            return Ok(AppEffect::NoOp);
        };
        Ok(AppEffect::DocumentChanged {
            generation: outcome.generation,
            selection: cursor_after.selection,
            delta,
            asset_effects: outcome.asset_effects,
            count: None,
        })
    }

    fn convert_math_delimiters(
        &mut self,
        expected_generation: Generation,
        selection: Selection,
        scope_to_selection: bool,
        timestamp_ms: u64,
    ) -> Result<AppEffect, EditorFlowError> {
        self.require_generation(expected_generation)?;
        let snapshot = self.document.snapshot();
        // Step 1 joins equals lines first: a lone `=` line would otherwise make
        // the line above a Setext heading and hide the formula from step 2.
        let scope = scope_to_selection.then(|| selection.normalized_range());
        let Some(pass) = run_math_action(&snapshot, scope)? else {
            return Ok(AppEffect::NoOp);
        };
        let selection_after = Selection::new(
            pass.map_position(selection.anchor.byte),
            pass.map_position(selection.active.byte),
        );
        let changed = pass.change_count();
        let text = pass.into_text();
        // A result the action would change again (an unclosed `$$` pairing
        // with one step 2 wrote, or a closer step 2 left behind) is refused
        // whole, so a second click stays a no-op. The check parses an
        // uncommitted projection of this generation, never a document state.
        let result = DocumentSnapshot {
            text: text.as_str().into(),
            generation: snapshot.generation,
            line_ending: snapshot.line_ending,
        };
        let scope = scope_to_selection.then(|| selection_after.normalized_range());
        if run_math_action(&result, scope)?.is_some() {
            return Ok(AppEffect::NoOp);
        }
        let cursor_after = CursorSnapshot::new(selection_after);
        // One delta from the first change to the last, as Replace All records it: the undo
        // budget counts this span, not the note.
        let (replaced, kept) = changed_span(&snapshot.text, &text);
        let request = EditRequest::new(
            expected_generation,
            replaced,
            &text[kept],
            CursorSnapshot::new(selection),
            cursor_after,
            EditMeta::new(EditKind::Other, timestamp_ms),
        );
        let outcome = self.document.edit(request)?;
        let Some(delta) = outcome.delta else {
            return Ok(AppEffect::NoOp);
        };
        Ok(AppEffect::DocumentChanged {
            generation: outcome.generation,
            selection: cursor_after.selection,
            delta,
            asset_effects: outcome.asset_effects,
            count: Some(ChangeCount::Converted(changed)),
        })
    }

    fn copy(
        &mut self,
        expected_generation: Generation,
        selection: Selection,
    ) -> Result<AppEffect, EditorFlowError> {
        let selected = self
            .selected_text(expected_generation, selection)?
            .to_owned();
        if selected.is_empty() {
            return Ok(AppEffect::NoOp);
        }
        self.clipboard.write_text(&selected)?;
        Ok(AppEffect::ClipboardWritten)
    }

    fn cut(
        &mut self,
        expected_generation: Generation,
        selection: Selection,
        timestamp_ms: u64,
    ) -> Result<AppEffect, EditorFlowError> {
        let selected = self
            .selected_text(expected_generation, selection)?
            .to_owned();
        if selected.is_empty() {
            return Ok(AppEffect::NoOp);
        }

        // Clipboard write deliberately precedes deletion. Failure must leave the
        // canonical document, generation, and history unchanged.
        self.clipboard.write_text(&selected)?;
        self.replace(
            expected_generation,
            selection,
            String::new(),
            EditKind::SelectionReplace,
            timestamp_ms,
        )
    }

    fn paste_clipboard(
        &mut self,
        expected_generation: Generation,
        selection: Selection,
        timestamp_ms: u64,
    ) -> Result<AppEffect, EditorFlowError> {
        self.require_generation(expected_generation)?;
        let Some(payload) = self.clipboard.read_paste()? else {
            return Ok(AppEffect::NoOp);
        };
        match payload {
            ClipboardPaste::Text(text) => {
                if text.is_empty() {
                    Ok(AppEffect::NoOp)
                } else {
                    self.replace(
                        expected_generation,
                        selection,
                        text,
                        EditKind::Paste,
                        timestamp_ms,
                    )
                }
            }
            payload => Ok(AppEffect::AssetPasteRequested(PendingAssetPaste {
                expected_generation,
                selection,
                timestamp_ms,
                payload,
            })),
        }
    }

    fn selected_text(
        &self,
        expected_generation: Generation,
        selection: Selection,
    ) -> Result<&str, EditorFlowError> {
        self.require_generation(expected_generation)?;
        let range = selection.normalized_range();
        self.document
            .text()
            .get(range)
            .ok_or(DocumentError::InvalidTextPosition.into())
    }

    /// For the intents that read the text at the selection to decide what to edit.
    fn require_selection(&self, selection: Selection) -> Result<(), EditorFlowError> {
        if !CursorSnapshot::new(selection).is_valid_for(self.document.text()) {
            return Err(DocumentError::InvalidTextPosition.into());
        }
        Ok(())
    }

    fn require_generation(&self, expected: Generation) -> Result<(), EditorFlowError> {
        if expected != self.document.generation() {
            return Err(DocumentError::StaleEdit {
                expected,
                current: self.document.generation(),
            }
            .into());
        }
        Ok(())
    }
}

/// The one replacement that turns `before` into `after`, without what stays the same at both
/// ends: the range of `before` it replaces and the range of `after` it puts there.
fn changed_span(before: &str, after: &str) -> (Range<usize>, Range<usize>) {
    let mut start = before
        .bytes()
        .zip(after.bytes())
        .take_while(|(old, new)| old == new)
        .count();
    while !before.is_char_boundary(start) {
        start -= 1;
    }
    let mut suffix = before[start..]
        .bytes()
        .rev()
        .zip(after[start..].bytes().rev())
        .take_while(|(old, new)| old == new)
        .count();
    // The kept bytes are the same in both, so a boundary of one is a boundary of the other.
    while !before.is_char_boundary(before.len() - suffix) {
        suffix -= 1;
    }
    (start..before.len() - suffix, start..after.len() - suffix)
}

fn normalize_runtime_newlines(text: String) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line_shift::LineShift;

    #[derive(Default)]
    struct MockClipboard {
        text: Option<String>,
        paste: Option<ClipboardPaste>,
        fail_read: bool,
        fail_write: bool,
    }

    impl ClipboardPort for MockClipboard {
        fn read_text(&mut self) -> Result<Option<String>, ClipboardError> {
            if self.fail_read {
                Err(ClipboardError::Unavailable("read failed".to_owned()))
            } else {
                Ok(self.text.clone())
            }
        }

        fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
            if self.fail_write {
                Err(ClipboardError::Unavailable("write failed".to_owned()))
            } else {
                self.text = Some(text.to_owned());
                Ok(())
            }
        }

        fn read_paste(&mut self) -> Result<Option<ClipboardPaste>, ClipboardError> {
            if self.fail_read {
                Err(ClipboardError::Unavailable("read failed".to_owned()))
            } else if self.paste.is_some() {
                Ok(self.paste.clone())
            } else {
                Ok(self.text.clone().map(ClipboardPaste::Text))
            }
        }
    }

    fn edit(coordinator: &mut EditorCoordinator<MockClipboard>, text: &str) -> AppEffect {
        coordinator
            .dispatch(AppIntent::Edit {
                expected_generation: coordinator.view().generation,
                selection: Selection::caret(0),
                inserted: text.to_owned(),
                kind: EditKind::Paste,
                timestamp_ms: 0,
            })
            .unwrap()
    }

    #[test]
    fn typed_edit_flows_through_coordinator_and_normalizes_newlines() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        let effect = edit(&mut coordinator, "a\r\nb\rc");
        assert!(matches!(effect, AppEffect::DocumentChanged { .. }));
        assert_eq!(&*coordinator.snapshot().text, "a\nb\nc");
    }

    /// Plan 05 #text-encoding-newlines: a lone CR of the file is content that no edit elsewhere
    /// changes; the text an edit puts in gets LFs.
    #[test]
    fn a_lone_cr_of_the_note_stays_while_inserted_text_gets_line_feeds() {
        let note = "a\rb x x";
        let mut coordinator = EditorCoordinator::new(
            DocumentState::loaded(note, stickymd_core::LineEnding::Lf, None),
            MockClipboard::default(),
        );
        let end = Selection::caret(note.len());
        coordinator
            .commit_prepared_paste(coordinator.view().generation, end, "\rp\r\n".into(), 1)
            .unwrap();
        assert_eq!(coordinator.view().text, "a\rb x x\np\n");
        coordinator
            .dispatch(AppIntent::ReplaceAllLiteral {
                expected_generation: coordinator.view().generation,
                selection: Selection::caret(0),
                query: "x".into(),
                replacement: "\r".into(),
                options: crate::instruction::LiteralSearchOptions::default(),
                timestamp_ms: 2,
            })
            .unwrap();
        assert_eq!(coordinator.view().text, "a\rb \n \n\np\n");
        coordinator
            .dispatch(AppIntent::ShiftLines {
                expected_generation: coordinator.view().generation,
                selection: Selection::caret(0),
                shift: LineShift::Indent,
                timestamp_ms: 3,
            })
            .unwrap();
        assert_eq!(coordinator.view().text, "    a\rb \n \n\np\n");

        // Typed over, the CR is gone; undo gives back the CR and not a line feed.
        coordinator
            .dispatch(AppIntent::Edit {
                expected_generation: coordinator.view().generation,
                selection: Selection::new(5, 6),
                inserted: "-".into(),
                kind: EditKind::Typing,
                timestamp_ms: 4,
            })
            .unwrap();
        assert_eq!(coordinator.view().text, "    a-b \n \n\np\n");
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, "    a\rb \n \n\np\n");
    }

    #[test]
    fn copy_reads_canonical_selection() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "这是 Rust 测试");
        let generation = coordinator.view().generation;
        let effect = coordinator
            .dispatch(AppIntent::CopySelection {
                expected_generation: generation,
                selection: Selection::new(3, 11),
            })
            .unwrap();
        assert_eq!(effect, AppEffect::ClipboardWritten);
        assert_eq!(coordinator.clipboard.text.as_deref(), Some("是 Rust"));
    }

    #[test]
    fn copy_failure_leaves_canonical_state_unchanged() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "secret");
        coordinator.clipboard.fail_write = true;
        let before = coordinator.snapshot();
        let result = coordinator.dispatch(AppIntent::CopySelection {
            expected_generation: before.generation,
            selection: Selection::new(0, 6),
        });
        assert!(matches!(result, Err(EditorFlowError::Clipboard(_))));
        assert_eq!(coordinator.snapshot(), before);
    }

    #[test]
    fn cut_clipboard_failure_is_state_atomic() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "secret");
        coordinator.clipboard.fail_write = true;
        let before = coordinator.snapshot();
        let result = coordinator.dispatch(AppIntent::CutSelection {
            expected_generation: before.generation,
            selection: Selection::new(0, 6),
            timestamp_ms: 1,
        });
        assert!(matches!(result, Err(EditorFlowError::Clipboard(_))));
        assert_eq!(coordinator.snapshot(), before);
    }

    #[test]
    fn paste_empty_is_noop_and_paste_text_replaces_selection() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "hello world");
        let generation = coordinator.view().generation;
        assert_eq!(
            coordinator
                .dispatch(AppIntent::PasteClipboard {
                    expected_generation: generation,
                    selection: Selection::caret(0),
                    timestamp_ms: 1,
                })
                .unwrap(),
            AppEffect::NoOp
        );
        coordinator.clipboard.text = Some("数学".to_owned());
        coordinator
            .dispatch(AppIntent::PasteClipboard {
                expected_generation: generation,
                selection: Selection::new(6, 11),
                timestamp_ms: 2,
            })
            .unwrap();
        assert_eq!(&*coordinator.snapshot().text, "hello 数学");
    }

    #[test]
    fn undo_and_redo_return_incremental_deltas() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "你好");
        let undo = coordinator.dispatch(AppIntent::Undo).unwrap();
        assert!(matches!(
            undo,
            AppEffect::DocumentChanged { ref delta, .. }
                if delta.deleted() == "你好" && delta.inserted().is_empty()
        ));
        let redo = coordinator.dispatch(AppIntent::Redo).unwrap();
        assert!(matches!(
            redo,
            AppEffect::DocumentChanged { ref delta, .. }
                if delta.deleted().is_empty() && delta.inserted() == "你好"
        ));
    }

    #[test]
    fn cut_success_copies_then_deletes_and_can_be_undone() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "alpha 中文 omega");
        let generation = coordinator.view().generation;
        coordinator
            .dispatch(AppIntent::CutSelection {
                expected_generation: generation,
                selection: Selection::new(6, 12),
                timestamp_ms: 1,
            })
            .unwrap();
        assert_eq!(coordinator.clipboard.text.as_deref(), Some("中文"));
        assert_eq!(&*coordinator.snapshot().text, "alpha  omega");
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(&*coordinator.snapshot().text, "alpha 中文 omega");
    }

    #[test]
    fn paste_read_failure_is_state_atomic() {
        let clipboard = MockClipboard {
            fail_read: true,
            ..MockClipboard::default()
        };
        let mut coordinator = EditorCoordinator::empty(clipboard);
        edit(&mut coordinator, "keep");
        let before = coordinator.snapshot();
        let result = coordinator.dispatch(AppIntent::PasteClipboard {
            expected_generation: before.generation,
            selection: Selection::new(0, 4),
            timestamp_ms: 1,
        });
        assert!(matches!(result, Err(EditorFlowError::Clipboard(_))));
        assert_eq!(coordinator.snapshot(), before);
    }

    #[test]
    fn stale_copy_is_rejected_before_clipboard_access() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        let stale = coordinator.view().generation;
        edit(&mut coordinator, "new");
        let result = coordinator.dispatch(AppIntent::CopySelection {
            expected_generation: stale,
            selection: Selection::new(0, 3),
        });
        assert!(matches!(
            result,
            Err(EditorFlowError::Document(DocumentError::StaleEdit { .. }))
        ));
        assert!(coordinator.clipboard.text.is_none());
    }

    #[test]
    fn phase7_image_paste_is_deferred_and_stale_commit_is_rejected() {
        let clipboard = MockClipboard {
            paste: Some(ClipboardPaste::EncodedImage(vec![1, 2, 3])),
            ..MockClipboard::default()
        };
        let mut coordinator = EditorCoordinator::empty(clipboard);
        let captured = coordinator.view().generation;
        let effect = coordinator
            .dispatch(AppIntent::PasteClipboard {
                expected_generation: captured,
                selection: Selection::caret(0),
                timestamp_ms: 1,
            })
            .unwrap();
        assert!(matches!(effect, AppEffect::AssetPasteRequested(_)));
        edit(&mut coordinator, "newer");
        let before = coordinator.snapshot();
        let result = coordinator.commit_prepared_paste(
            captured,
            Selection::caret(0),
            "![](images/stickymd-0123456789abcdef0123.png)".into(),
            2,
        );
        assert!(matches!(
            result,
            Err(EditorFlowError::Document(DocumentError::StaleEdit { .. }))
        ));
        assert_eq!(coordinator.snapshot(), before);
    }

    #[test]
    fn external_runtime_reload_emits_projection_and_asset_reconcile_effect() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "local dirty text");
        let external = "![](images/stickymd-0123456789abcdef0123.png)";
        let fact = ExternalFileFact {
            fingerprint: stickymd_core::hash_bytes(external.as_bytes()),
            text: external.into(),
            line_ending: stickymd_core::LineEnding::Lf,
            durable_len: external.len(),
        };

        let effect = coordinator.reconcile_external_for_runtime(&fact).unwrap();
        assert_eq!(
            effect,
            AppEffect::ExternalDocumentReconciled {
                generation: coordinator.view().generation,
            }
        );
        assert_eq!(
            coordinator
                .managed_ref_counts()
                .values()
                .copied()
                .sum::<usize>(),
            1
        );
        assert!(!coordinator.view().dirty);
    }

    #[test]
    fn phase11b_math_delimiter_batch_is_one_generation_and_one_undo_step() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        let source = "前 \\(x\\) 中 \\[y\\] 后";
        edit(&mut coordinator, source);
        let before_generation = coordinator.view().generation;

        let effect = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before_generation,
                selection: Selection::caret(source.len()),
                scope_to_selection: false,
                timestamp_ms: 10,
            })
            .unwrap();
        assert!(matches!(effect, AppEffect::DocumentChanged { .. }));
        assert_eq!(
            coordinator.view().generation.value(),
            before_generation.value() + 1
        );
        assert_eq!(&*coordinator.snapshot().text, "前 $x$ 中 $$y$$ 后");

        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(&*coordinator.snapshot().text, source);
        coordinator.dispatch(AppIntent::Redo).unwrap();
        assert_eq!(&*coordinator.snapshot().text, "前 $x$ 中 $$y$$ 后");
    }

    #[test]
    fn phase11b_math_delimiter_selection_scope_and_no_match_are_transactional() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        let source = "\\(a\\) xx \\(b\\) yy";
        edit(&mut coordinator, source);
        let start = source.find("\\(b").unwrap();
        let end = start + "\\(b\\)".len();
        coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: coordinator.view().generation,
                selection: Selection::new(end, start),
                scope_to_selection: true,
                timestamp_ms: 20,
            })
            .unwrap();
        assert_eq!(&*coordinator.snapshot().text, "\\(a\\) xx $b$ yy");

        let before = coordinator.snapshot();
        let outcome = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before.generation,
                selection: Selection::caret(0),
                scope_to_selection: true,
                timestamp_ms: 21,
            })
            .unwrap();
        assert_eq!(outcome, AppEffect::NoOp);
        assert_eq!(coordinator.snapshot(), before);
    }

    #[test]
    fn phase11b_math_button_composes_both_steps_in_one_undo_and_is_idempotent() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        // The indented equals lines are already valid Comrak LaTeX math;
        // this proves cleanup consumes the delimiter converter's output.
        let source = "前 \\(x\\) 中 \\[y\\] 后\n\n\\[\na\n    =\nb\n    =\nc\n\\]";
        let expected = "前 $x$ 中 $$y$$ 后\n\n$$\na=b=c\n$$";
        edit(&mut coordinator, source);
        let before_generation = coordinator.view().generation;
        let effect = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before_generation,
                selection: Selection::caret(source.len()),
                scope_to_selection: false,
                timestamp_ms: 10,
            })
            .unwrap();
        assert!(matches!(
            effect,
            AppEffect::DocumentChanged { selection, .. }
                if selection == Selection::caret(expected.len())
        ));
        assert_eq!(coordinator.view().text, expected);
        assert_eq!(
            coordinator.view().generation.value(),
            before_generation.value() + 1
        );
        let after = coordinator.snapshot();
        let no_op = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: after.generation,
                selection: Selection::caret(expected.len()),
                scope_to_selection: false,
                timestamp_ms: 11,
            })
            .unwrap();
        assert_eq!(no_op, AppEffect::NoOp);
        assert_eq!(coordinator.snapshot(), after);
        assert!(
            coordinator
                .dispatch(AppIntent::ConvertLatexMathDelimiters {
                    expected_generation: before_generation,
                    selection: Selection::caret(0),
                    scope_to_selection: false,
                    timestamp_ms: 12,
                })
                .is_err()
        );
        assert_eq!(coordinator.snapshot(), after);
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, source);
        coordinator.dispatch(AppIntent::Redo).unwrap();
        assert_eq!(coordinator.view().text, expected);
    }

    #[test]
    fn phase11b_math_button_maps_reverse_scope_after_delimiters_and_equals() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        let source = "$$u\n=\nv$$\n\n\\(前\\)\n\n$$甲\n=\n乙$$\n\n$$c\n=\nd$$";
        let expected = "$$u\n=\nv$$\n\n$前$\n\n$$甲=乙$$\n\n$$c\n=\nd$$";
        edit(&mut coordinator, source);
        let start = source.find("\\(").unwrap();
        let end = source.find("\n\n$$c").unwrap();
        let effect = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: coordinator.view().generation,
                selection: Selection::new(end, start),
                scope_to_selection: true,
                timestamp_ms: 10,
            })
            .unwrap();
        assert_eq!(coordinator.view().text, expected);
        assert!(matches!(
            effect,
            AppEffect::DocumentChanged { selection, .. }
                if selection == Selection::new(expected.find("\n\n$$c").unwrap(), start)
        ));
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, source);
    }

    #[test]
    fn phase11b_math_button_cleans_dollars_without_a_delimiter_match() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        let source = "$$\na\n=\nb\n$$";
        edit(&mut coordinator, source);
        let before = coordinator.snapshot();
        let partial = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before.generation,
                selection: Selection::new(2, source.len() - 2),
                scope_to_selection: true,
                timestamp_ms: 10,
            })
            .unwrap();
        assert_eq!(partial, AppEffect::NoOp);
        assert_eq!(coordinator.snapshot(), before);
        let effect = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before.generation,
                selection: Selection::caret(source.find('b').unwrap()),
                scope_to_selection: false,
                timestamp_ms: 11,
            })
            .unwrap();
        let expected = "$$\na=b\n$$";
        assert_eq!(coordinator.view().text, expected);
        assert!(matches!(
            effect,
            AppEffect::DocumentChanged { selection, .. }
                if selection == Selection::caret(expected.find('b').unwrap())
        ));
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, source);
    }

    #[test]
    fn phase11b_math_button_joins_equals_before_recognizing_latex_formulas() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        // A lone `=` line makes the line above a Setext heading, so the
        // delimiter step alone cannot see the first two formulas. Text
        // outside formulas keeps its heading.
        let source = "\\[\n\\rho'(g^{op})(y)\n=\n\\rho(g^{op})(y).\n\\]\n\n\
                      文中 \\(a\n=\nb\\) 后\n\n标题\n=\n正文\n\n\
                      \\(c\n=\n  d\\) \\(e\n  =\nf\\) 尾";
        let expected = "$$\n\\rho'(g^{op})(y)=\\rho(g^{op})(y).\n$$\n\n\
                        文中 $a=b$ 后\n\n标题\n=\n正文\n\n$c=d$ $e=f$ 尾";
        edit(&mut coordinator, source);
        let before_generation = coordinator.view().generation;
        let effect = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before_generation,
                selection: Selection::caret(source.find("后").unwrap()),
                scope_to_selection: false,
                timestamp_ms: 10,
            })
            .unwrap();
        assert_eq!(coordinator.view().text, expected);
        assert!(matches!(
            effect,
            AppEffect::DocumentChanged { selection, .. }
                if selection == Selection::caret(expected.find("后").unwrap())
        ));
        assert_eq!(
            coordinator.view().generation.value(),
            before_generation.value() + 1
        );
        let after = coordinator.snapshot();
        let again = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: after.generation,
                selection: Selection::caret(0),
                scope_to_selection: false,
                timestamp_ms: 11,
            })
            .unwrap();
        assert_eq!(again, AppEffect::NoOp);
        assert_eq!(coordinator.snapshot(), after);
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, source);
        coordinator.dispatch(AppIntent::Redo).unwrap();
        assert_eq!(coordinator.view().text, expected);
    }

    #[test]
    fn phase11b_math_button_maps_scope_through_equals_then_delimiters() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        let source = "\\[a\n=\nb\\] 中 \\(甲\n=\n乙\\) 后";
        let expected = "\\[a\n=\nb\\] 中 $甲=乙$ 后";
        edit(&mut coordinator, source);
        let before = coordinator.snapshot();
        let start = source.find("\\(甲").unwrap();
        let end = source.find(" 后").unwrap();
        let partial = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before.generation,
                selection: Selection::new(end - 1, start),
                scope_to_selection: true,
                timestamp_ms: 10,
            })
            .unwrap();
        assert_eq!(partial, AppEffect::NoOp);
        assert_eq!(coordinator.snapshot(), before);
        let effect = coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: before.generation,
                selection: Selection::new(end, start),
                scope_to_selection: true,
                timestamp_ms: 11,
            })
            .unwrap();
        assert_eq!(coordinator.view().text, expected);
        assert!(matches!(
            effect,
            AppEffect::DocumentChanged { selection, .. }
                if selection == Selection::new(expected.find(" 后").unwrap(), start)
        ));
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, source);
    }

    #[test]
    fn phase11b_math_button_refuses_a_result_it_would_change_again() {
        // The checks on joins and the read-back of the final text (plan 07)
        // now settle most such inputs: a fixed-seed search of 400,000 random
        // token strings found two whose result still changes on the next
        // pass. In this one step 2 converts `\(\(b\)` to `$\(b$`, and the next
        // pass joins the `$$` pair that the trailing `$` then completes.
        refuses("$$\\)`\n=\n\\)\\(\\(b\\)$");
        // Refused before the sixth review and the read-back, final now. In the
        // first, the join the next pass would make is dropped, since it would
        // turn the formula `$$b$$` into text. In the second, the formula with
        // Setext off ends at the inner closer; written in the standard form
        // (`$a=\(b$`, without the space after the opener) it reads back as one
        // formula, so the join is kept. The click commits, and a second click
        // changes nothing.
        for (source, converted) in [
            ("$$a\n=\nc \\[b\\]", "$$a\n=\nc $$b$$"),
            ("\\( a\n=\n\\(b\\) c\\)", "$a=\\(b$ c\\)"),
            // Eighth review: the join is kept, while `$$a=b$$`, display math with another
            // literal, is not written.
            ("\\($a\n=\nb$\\)", "\\($a=b$\\)"),
        ] {
            let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
            edit(&mut coordinator, source);
            let mut effects = Vec::new();
            for timestamp_ms in [10, 11] {
                effects.push(
                    coordinator
                        .dispatch(AppIntent::ConvertLatexMathDelimiters {
                            expected_generation: coordinator.view().generation,
                            selection: Selection::caret(0),
                            scope_to_selection: false,
                            timestamp_ms,
                        })
                        .unwrap(),
                );
                assert_eq!(coordinator.view().text, converted, "{source:?}");
            }
            assert_ne!(effects[0], AppEffect::NoOp, "{source:?}");
            assert_eq!(effects[1], AppEffect::NoOp, "{source:?}");
        }
    }

    #[test]
    fn phase11b_math_button_leaves_reference_definition_titles() {
        // Comrak 1.0 and later report the positions of a paragraph that starts
        // with a link reference definition in place (0.59 shifted them up), so
        // both steps reach its formulas and neither touches the title.
        for (source, expected) in [
            (
                "[x]: u \"$a$\"\n12345678$a\n=\nb$",
                "[x]: u \"$a$\"\n12345678$a=b$",
            ),
            (
                "[x]: u \"\\(a\\)\"\n12345678\\(c\\)",
                "[x]: u \"\\(a\\)\"\n12345678$c$",
            ),
        ] {
            let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
            edit(&mut coordinator, source);
            coordinator
                .dispatch(AppIntent::ConvertLatexMathDelimiters {
                    expected_generation: coordinator.view().generation,
                    selection: Selection::caret(0),
                    scope_to_selection: false,
                    timestamp_ms: 10,
                })
                .unwrap();
            assert_eq!(coordinator.view().text, expected, "{source:?}");
        }
        // A paragraph of definitions only: Comrak detaches it.
        refuses("[x]: u \"$$a\n=\nb$$\"\n\n[x]");
        // With an `=` line in the title, the Preview's dialect reads the first
        // line as a Setext heading, not a definition, and its formula is
        // `$"\n12345678$`. The `$a…b$` that step 1 reads with Setext off is no
        // formula in the Preview's parse of the joined text, so the join is
        // dropped (sixth review, 2026-11-25).
        refuses("[x]: u \"$a\n=\nb$\"\n12345678$a\n=\nb$");
        // After a Setext heading the definition is real, though step 1's Setext-off scan reads
        // it as paragraph text: the Preview's parse of the joined text puts the joined `=`
        // on a definition line, so step 1 is dropped (cross-model review, 2026-11-24).
        refuses("[r]: /u\nHeading\n===\n[x]: /v \"$$a\n    =\nb$$\"\n\n[x]");
        // The line below the joined `=` starts a definition, or the `$$` pair spans an ATX
        // heading: the Preview's parse of the original text keeps them apart (third review).
        refuses("[p]: /p\n$$a\n=\n[x]: /v \"b$$\"\n\n[x]");
        refuses("[p]: /p\n$$a\n# H\n=\nb$$");
        // Only Setext parsing makes these definition paragraphs: step 1 still
        // joins the `$$` pair, and step 2 leaves the title alone, with or
        // without text after the formula.
        for tail in ["", " tail"] {
            let source = format!("foo\n=\n[x]: u \"\\(abc\\)\"\n12345678$$c\n=\nd$${tail}");
            let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
            edit(&mut coordinator, &source);
            coordinator
                .dispatch(AppIntent::ConvertLatexMathDelimiters {
                    expected_generation: coordinator.view().generation,
                    selection: Selection::caret(0),
                    scope_to_selection: false,
                    timestamp_ms: 10,
                })
                .unwrap();
            assert_eq!(
                coordinator.view().text,
                format!("foo\n=\n[x]: u \"\\(abc\\)\"\n12345678$$c=d$${tail}")
            );
        }
    }

    /// Two clicks on `source` both leave the document untouched.
    fn refuses(source: &str) {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, source);
        let before = coordinator.snapshot();
        for timestamp_ms in [10, 11] {
            let effect = coordinator
                .dispatch(AppIntent::ConvertLatexMathDelimiters {
                    expected_generation: before.generation,
                    selection: Selection::caret(0),
                    scope_to_selection: false,
                    timestamp_ms,
                })
                .unwrap();
            assert_eq!(effect, AppEffect::NoOp, "{source:?}");
            assert_eq!(coordinator.snapshot(), before, "{source:?}");
        }
    }

    #[test]
    fn phase14_literal_replace_is_stale_safe_and_undoable() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "Rust rust");
        let generation = coordinator.view().generation;
        coordinator
            .dispatch(AppIntent::ReplaceLiteralMatch {
                expected_generation: generation,
                range: 5..9,
                query: "rust".into(),
                replacement: "中文".into(),
                options: crate::instruction::LiteralSearchOptions {
                    case_sensitive: true,
                },
                timestamp_ms: 30,
            })
            .unwrap();
        assert_eq!(&*coordinator.snapshot().text, "Rust 中文");
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(&*coordinator.snapshot().text, "Rust rust");

        let before = coordinator.snapshot();
        let result = coordinator.dispatch(AppIntent::ReplaceLiteralMatch {
            expected_generation: before.generation,
            range: 0..4,
            query: "different".into(),
            replacement: "x".into(),
            options: crate::instruction::LiteralSearchOptions::default(),
            timestamp_ms: 31,
        });
        assert_eq!(result, Err(EditorFlowError::SearchRangeMismatch));
        assert_eq!(coordinator.snapshot(), before);
    }

    #[test]
    fn phase14_literal_replace_all_is_one_generation_and_one_undo_step() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "Rust rust RUST");
        let before = coordinator.view().generation;
        coordinator
            .dispatch(AppIntent::ReplaceAllLiteral {
                expected_generation: before,
                selection: Selection::new(5, 9),
                query: "rust".into(),
                replacement: "R".into(),
                options: crate::instruction::LiteralSearchOptions {
                    case_sensitive: false,
                },
                timestamp_ms: 40,
            })
            .unwrap();
        assert_eq!(coordinator.view().generation.value(), before.value() + 1);
        assert_eq!(&*coordinator.snapshot().text, "R R R");
        let undone = coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(&*coordinator.snapshot().text, "Rust rust RUST");
        // Undo gives back the user's selection, not the whole replaced text, so the next key
        // cannot replace the note.
        assert!(matches!(
            undone,
            AppEffect::DocumentChanged { selection, .. } if selection == Selection::new(5, 9)
        ));
        let redone = coordinator.dispatch(AppIntent::Redo).unwrap();
        // The caret follows the end of the selection: after the second `R`.
        assert!(matches!(
            redone,
            AppEffect::DocumentChanged { selection, .. } if selection == Selection::caret(3)
        ));
    }

    /// The undo budget counts the replaced span, not the note: one match in a note larger than
    /// half the budget keeps the steps before it.
    #[test]
    fn replacing_one_match_in_a_large_note_keeps_the_undo_history() {
        let body = format!("{}q", "line\n".repeat(500_000));
        let mut coordinator = EditorCoordinator::new(
            DocumentState::loaded(&body, stickymd_core::LineEnding::Lf, None),
            MockClipboard::default(),
        );
        edit(&mut coordinator, "x");
        coordinator
            .dispatch(AppIntent::ReplaceAllLiteral {
                expected_generation: coordinator.view().generation,
                selection: Selection::caret(1),
                query: "q".into(),
                replacement: "r".into(),
                options: crate::instruction::LiteralSearchOptions::default(),
                timestamp_ms: 10,
            })
            .unwrap();
        assert!(coordinator.view().text.ends_with("\nr"));
        coordinator.dispatch(AppIntent::Undo).unwrap();
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert!(coordinator.view().text == body, "both steps are undone");
    }

    #[test]
    fn undo_and_redo_with_no_history_do_nothing_and_report_nothing() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        assert_eq!(coordinator.dispatch(AppIntent::Undo), Ok(AppEffect::NoOp));
        assert_eq!(coordinator.dispatch(AppIntent::Redo), Ok(AppEffect::NoOp));
        edit(&mut coordinator, "a");
        assert_eq!(coordinator.dispatch(AppIntent::Redo), Ok(AppEffect::NoOp));
    }

    #[test]
    fn a_replace_all_past_the_largest_note_changes_nothing() {
        let text = "a\n".repeat(1000);
        let mut coordinator = EditorCoordinator::new(
            DocumentState::loaded(&text, stickymd_core::LineEnding::Lf, None),
            MockClipboard::default(),
        );
        let before = coordinator.view().generation;
        let result = coordinator.dispatch(AppIntent::ReplaceAllLiteral {
            expected_generation: before,
            selection: Selection::caret(1),
            query: "a".into(),
            replacement: "b".repeat(20 * 1024),
            options: crate::instruction::LiteralSearchOptions::default(),
            timestamp_ms: 1,
        });
        assert_eq!(result, Err(DocumentError::TooLarge.into()));
        assert!(coordinator.view().text == text);
        assert_eq!(coordinator.view().generation, before);
        assert_eq!(coordinator.dispatch(AppIntent::Undo), Ok(AppEffect::NoOp));
    }

    #[test]
    fn a_selection_outside_the_text_is_an_error_and_changes_nothing() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "中文");
        let expected_generation = coordinator.view().generation;
        for selection in [Selection::new(0, 7), Selection::caret(1)] {
            for intent in [
                AppIntent::ShiftLines {
                    expected_generation,
                    selection,
                    shift: LineShift::Indent,
                    timestamp_ms: 1,
                },
                AppIntent::InsertNewline {
                    expected_generation,
                    selection,
                    timestamp_ms: 1,
                },
            ] {
                assert_eq!(
                    coordinator.dispatch(intent),
                    Err(DocumentError::InvalidTextPosition.into())
                );
            }
        }
        assert_eq!(coordinator.view().text, "中文");
    }

    #[test]
    fn shifting_lines_is_one_undo_step_that_restores_the_selection() {
        let mut coordinator = EditorCoordinator::empty(MockClipboard::default());
        edit(&mut coordinator, "one\ntwo\nthree");
        let before = coordinator.view().generation;
        let selection = Selection::new(1, 6);
        let shifted = coordinator
            .dispatch(AppIntent::ShiftLines {
                expected_generation: before,
                selection,
                shift: LineShift::Indent,
                timestamp_ms: 40,
            })
            .unwrap();
        assert_eq!(coordinator.view().text, "    one\n    two\nthree");
        assert_eq!(coordinator.view().generation.value(), before.value() + 1);
        assert!(matches!(
            shifted,
            AppEffect::DocumentChanged { selection, .. } if selection == Selection::new(5, 14)
        ));
        let undone = coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, "one\ntwo\nthree");
        assert!(matches!(
            undone,
            AppEffect::DocumentChanged { selection: restored, .. } if restored == selection
        ));
        // Outdenting the same lines is one step as well.
        coordinator.dispatch(AppIntent::Redo).unwrap();
        let indented = coordinator.view().generation;
        let outdented = coordinator
            .dispatch(AppIntent::ShiftLines {
                expected_generation: indented,
                selection: Selection::new(5, 14),
                shift: LineShift::Outdent,
                timestamp_ms: 50,
            })
            .unwrap();
        assert!(matches!(
            outdented,
            AppEffect::DocumentChanged { selection: moved, .. } if moved == selection
        ));
        assert_eq!(coordinator.view().text, "one\ntwo\nthree");
        assert_eq!(coordinator.view().generation.value(), indented.value() + 1);
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, "    one\n    two\nthree");
    }

    fn press_math_button(
        coordinator: &mut EditorCoordinator<MockClipboard>,
        at: Selection,
    ) -> AppEffect {
        coordinator
            .dispatch(AppIntent::ConvertLatexMathDelimiters {
                expected_generation: coordinator.view().generation,
                selection: at,
                scope_to_selection: false,
                timestamp_ms: 9_000,
            })
            .unwrap()
    }

    /// The undo budget counts what the button changed, not the note: one formula in a note
    /// larger than half the budget keeps the steps before it.
    #[test]
    fn the_math_button_records_only_what_it_changed() {
        let body = format!(
            "{}\\(x\\)\n",
            format!("{}\n\n", "text ".repeat(200)).repeat(2_500)
        );
        let mut coordinator = EditorCoordinator::new(
            DocumentState::loaded(&body, stickymd_core::LineEnding::Lf, None),
            MockClipboard::default(),
        );
        edit(&mut coordinator, "typed ");
        let typed = coordinator.snapshot().text;
        let selection = Selection::new(0, 5);
        let AppEffect::DocumentChanged { delta, .. } =
            press_math_button(&mut coordinator, selection)
        else {
            panic!("the formula is converted");
        };
        assert_eq!((delta.deleted(), delta.inserted()), ("\\(x\\)", "$x$"));

        let undone = coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, &*typed);
        assert!(matches!(
            undone,
            AppEffect::DocumentChanged { selection: restored, .. } if restored == selection
        ));
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, body);
    }

    /// Several formulas are still one generation and one undo step, on char boundaries.
    #[test]
    fn the_math_button_is_one_step_across_its_formulas() {
        let body = "中\\(a\\)文\n\nplain\n\n中\\(b\\)文\n";
        let mut coordinator = EditorCoordinator::new(
            DocumentState::loaded(body, stickymd_core::LineEnding::Lf, None),
            MockClipboard::default(),
        );
        let before = coordinator.view().generation;
        press_math_button(&mut coordinator, Selection::caret(0));
        assert_eq!(coordinator.view().text, "中$a$文\n\nplain\n\n中$b$文\n");
        assert_eq!(coordinator.view().generation.value(), before.value() + 1);
        coordinator.dispatch(AppIntent::Undo).unwrap();
        assert_eq!(coordinator.view().text, body);
        coordinator.dispatch(AppIntent::Redo).unwrap();
        assert_eq!(coordinator.view().text, "中$a$文\n\nplain\n\n中$b$文\n");
    }

    #[test]
    fn a_changed_span_never_splits_a_character() {
        // U+3000 and U+3002 share their first two bytes, and so do U+4E00 and U+5200 their last.
        for (before, after) in [
            ("a\u{3000}b", "a\u{3002}b"),
            ("a\u{4e00}b", "a\u{5200}b"),
            ("\u{3000}\u{3002}", "\u{3002}"),
            ("aaaa", "aa"),
            ("aa", "aaaa"),
            ("same", "same"),
            ("", "x"),
        ] {
            let (replaced, inserted) = changed_span(before, after);
            let mut result = before.to_owned();
            result.replace_range(replaced, &after[inserted]);
            assert_eq!(result, after, "{before:?}");
        }
    }
}
