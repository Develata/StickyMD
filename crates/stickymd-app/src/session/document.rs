//! What a document change means for everything projected from it, in the order it happens:
//! persistence, Preview, the editor session and Search, the Source projection, the title, assets.
//!
//! plan_ref: docs/plan/03_system_architecture.md#flow-coordination

use crate::flow::AppEffect;
use crate::flow::ChangeCount;
use crate::flow::notice::Notice;
use crate::instruction::AppIntent;
use crate::interaction::ImeSignal;
use crate::interaction::rules::clamp_selection;
use stickymd_core::{DocumentSnapshot, EditKind, Generation, Selection, TextDelta};

use super::turns::Turn;
use super::{AppSession, ShellEffect, ShellEffects};

/// How the Source projection follows the document.
#[derive(Debug)]
pub enum ProjectionChange {
    Delta {
        generation: Generation,
        delta: TextDelta,
    },
    FullResync(DocumentSnapshot),
}

/// Whether the views show the place of an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follow {
    /// Source reveals the caret, and Preview follows it in Split.
    Caret,
    /// Both stay where they are: the user is looking somewhere else.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExternalReconcileFollowUp {
    FullProjectionResync,
    RuntimeAssetConvergence,
}

fn external_reconcile_followups(
    reconciled: Generation,
    current: Generation,
) -> [ExternalReconcileFollowUp; 2] {
    debug_assert_eq!(reconciled, current);
    [
        ExternalReconcileFollowUp::FullProjectionResync,
        ExternalReconcileFollowUp::RuntimeAssetConvergence,
    ]
}

impl AppSession {
    /// A read-only copy of the document, for the rebuild a failed delta needs.
    pub fn snapshot(&self) -> DocumentSnapshot {
        self.coordinator.snapshot()
    }

    /// Carries out what the user asked for. A frozen note silently refuses an edit from any key or
    /// button, before the clipboard is touched; what the workers change does not come this way.
    pub fn dispatch(&mut self, intent: AppIntent, out: &mut ShellEffects) {
        if intent.edits_note() && !self.takes_edits() {
            return;
        }
        match self.coordinator.dispatch(intent) {
            Ok(effect) => self.apply_app_effect(effect, out),
            Err(error) => self.show_notice(Notice::editor_failure(&error), out),
        }
    }

    /// The input method gives the note's composition up; its text stays shown for
    /// `commit_composition` to write (plan 07 #composition-kept).
    pub fn hold_composition(&mut self, out: &mut ShellEffects) {
        if self.editor.hold_composition() {
            out.push(ShellEffect::DiscardComposition);
        }
    }

    /// Drops the note's composition, a held one too. Every cancel that is the app's own comes
    /// here: the input method gives the composition up, and what it still commits is late.
    pub fn cancel_composition(&mut self, out: &mut ShellEffects) {
        self.hold_composition(out);
        self.editor.take_composition();
    }

    /// An input method event while the note takes no input: nothing of it is shown or written. A
    /// composition is taken in only to be cancelled at once, whether the note showed it before or
    /// not: none goes on unseen, to commit over what is selected once the note takes input again.
    /// One the note holds is no longer the input method's and stays.
    pub fn refuse_ime(&mut self, signal: ImeSignal, out: &mut ShellEffects) {
        self.editor.take_ime(signal);
        if !self.editor.holds_composition() {
            self.cancel_composition(out);
        }
    }

    /// Ends the note's composition and writes the text it shows where it stands, as one edit that
    /// moves no viewport. `true` when the text then stands there. It is dropped when the note is
    /// frozen, and when no undo could bring back what it replaces: the user did not commit it
    /// (plan 07 #composition-kept).
    pub fn commit_composition(&mut self, out: &mut ShellEffects) -> bool {
        self.hold_composition(out);
        let Some((inserted, selection)) = self.editor.take_composition() else {
            return false;
        };
        // What the composition showed goes even when the note does not change.
        if !self.takes_edits() || !self.coordinator.can_undo_replacing(selection, &inserted) {
            out.push(ShellEffect::SelectionChanged);
            return false;
        }
        let intent = AppIntent::Edit {
            expected_generation: self.coordinator.view().generation,
            selection,
            inserted,
            kind: EditKind::ImeCommit,
            timestamp_ms: self.now_ms(),
        };
        match self.coordinator.dispatch(intent) {
            // The same text stood there: it is replaced all the same, so nothing stays selected.
            Ok(AppEffect::NoOp) => {
                self.editor.select(Selection::caret(selection.end()));
                out.push(ShellEffect::SelectionChanged);
            }
            Ok(effect) => self.apply_effect(effect, Follow::Nothing, out),
            Err(error) => {
                self.show_notice(Notice::editor_failure(&error), out);
                out.push(ShellEffect::SelectionChanged);
                return false;
            }
        }
        true
    }

    pub fn apply_app_effect(&mut self, effect: AppEffect, out: &mut ShellEffects) {
        self.apply_effect(effect, Follow::Caret, out);
    }

    fn apply_effect(&mut self, effect: AppEffect, follow: Follow, out: &mut ShellEffects) {
        match effect {
            AppEffect::DocumentChanged {
                generation,
                selection,
                delta,
                asset_effects,
                count,
            } => {
                // A Replace All or a conversion may change places off screen: it says how many.
                match count {
                    Some(ChangeCount::Replaced(count)) => self.notify(Notice::Replaced(count)),
                    Some(ChangeCount::Converted(count)) => self.notify(Notice::Converted(count)),
                    None => {}
                }
                self.persistence
                    .on_document_changed(self.now_ms(), generation);
                out.push(ShellEffect::PreviewDocumentChanged(
                    generation,
                    (follow == Follow::Caret).then_some(selection.active.byte),
                ));
                out.turn(Turn::DocumentAccepted {
                    generation,
                    selection,
                });
                out.push(ShellEffect::Projection(ProjectionChange::Delta {
                    generation,
                    delta,
                }));
                out.push(match follow {
                    Follow::Caret => ShellEffect::PresentationChanged,
                    Follow::Nothing => ShellEffect::SelectionChanged,
                });
                out.push(ShellEffect::TitleDirty);
                if !asset_effects.is_empty() {
                    out.turn(Turn::AssetEffects {
                        generation,
                        effects: asset_effects,
                    });
                }
            }
            AppEffect::AssetPasteRequested(request) => self.submit_asset_paste(request, out),
            AppEffect::ExternalDocumentReconciled { generation } => {
                for followup in
                    external_reconcile_followups(generation, self.coordinator.view().generation)
                {
                    match followup {
                        ExternalReconcileFollowUp::FullProjectionResync => {
                            self.resync_projection(out);
                        }
                        ExternalReconcileFollowUp::RuntimeAssetConvergence => {
                            out.turn(Turn::RuntimeAssetConvergence);
                        }
                    }
                }
            }
            // A copy shows "copied" for 3 s, never over a failure (plan 07, plan 04 push rule).
            AppEffect::ClipboardWritten => self.show_notice(Notice::Copied, out),
            AppEffect::NoOp => {}
        }
    }

    /// The document was replaced outside the editor: everything projected from it is rebuilt.
    pub(super) fn resync_projection(&mut self, out: &mut ShellEffects) {
        let snapshot = self.coordinator.snapshot();
        let generation = snapshot.generation;
        self.editor
            .accept_document_selection(clamp_selection(&snapshot.text, self.editor.selection));
        self.search.refresh(&snapshot.text, generation);
        out.push(ShellEffect::Projection(ProjectionChange::FullResync(
            snapshot,
        )));
        out.push(ShellEffect::PreviewDocumentChanged(generation, None));
        out.push(ShellEffect::PresentationChanged);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_reconcile_handler_requires_projection_resync_and_asset_convergence() {
        let generation = Generation::initial();
        assert_eq!(
            external_reconcile_followups(generation, generation),
            [
                ExternalReconcileFollowUp::FullProjectionResync,
                ExternalReconcileFollowUp::RuntimeAssetConvergence,
            ]
        );
    }
}
