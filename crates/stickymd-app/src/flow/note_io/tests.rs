//! The exact effect order of the note decisions, without a host. The desktop shell runs the same
//! paths end to end in `phase15_receipt_tests` (`stickymd-desktop`).
//!
//! plan_ref: docs/plan/05_document_persistence.md#external-change-conflict

use stickymd_core::{
    DocumentState, EditKind, ExternalFileFact, ExternalFileState, Generation, LineEnding,
    LoadedDocument, PreserveExpectation, RecoveryCandidate, Selection, hash_bytes,
};

use super::save::keep_local_needs_resubmit;
use super::{NoteEffect, NoteEffects, NoteIo};
use crate::flow::notice::Notice;
use crate::flow::{
    ClipboardError, ClipboardPort, EditorCoordinator, PersistenceCoordinator, RecoveryCoordinator,
    SaveFaultKind, SaveTrigger,
};
use crate::instruction::AppIntent;
use crate::ports::{
    FailureKind, NoteReceipt, PersistMode, PersistRequest, PersistResult, PreserveOutcome,
    StorageFailure, TemporaryCleanup,
};

const GUARDED: PersistMode = PersistMode::Guarded { expected: None };

struct NoClipboard;

impl ClipboardPort for NoClipboard {
    fn read_text(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(None)
    }

    fn write_text(&mut self, _text: &str) -> Result<(), ClipboardError> {
        Ok(())
    }
}

struct Note {
    editor: EditorCoordinator<NoClipboard>,
    persistence: PersistenceCoordinator,
    recovery: RecoveryCoordinator,
}

impl Note {
    fn new(text: &str) -> Self {
        Self {
            editor: EditorCoordinator::new(
                DocumentState::loaded(text, LineEnding::Lf, None),
                NoClipboard,
            ),
            persistence: PersistenceCoordinator::default(),
            recovery: RecoveryCoordinator::new(None, None),
        }
    }

    fn io(&mut self) -> NoteIo<'_, NoClipboard> {
        NoteIo::new(&mut self.editor, &mut self.persistence, &mut self.recovery)
    }

    fn generation(&self) -> Generation {
        self.editor.view().generation
    }

    fn type_letter(&mut self) {
        let expected_generation = self.generation();
        self.editor
            .dispatch(AppIntent::Edit {
                expected_generation,
                selection: Selection::caret(0),
                inserted: "a".into(),
                kind: EditKind::Typing,
                timestamp_ms: 1,
            })
            .unwrap();
    }

    fn offer_recovery(&mut self, preserve: Option<PreserveExpectation>) {
        self.recovery = RecoveryCoordinator::new(
            Some(RecoveryCandidate {
                canonical: Some(loaded("disk")),
                temporary: loaded("temporary"),
                temporary_is_newer: true,
                new_note: stickymd_core::LineEnding::Crlf,
            }),
            preserve,
        );
        self.persistence.set_recovery_pending(true);
    }

    fn enter_conflict(&mut self) {
        let receipt = observed(self, present("outside"));
        let _ = self.io().on_receipt(receipt, 0);
        assert!(self.persistence.conflict().is_some());
    }

    fn saved_receipt(&self, mode: PersistMode) -> NoteReceipt {
        let generation = self.generation();
        NoteReceipt::Save {
            generation,
            mode,
            result: Ok(PersistResult::Saved {
                generation,
                fingerprint: hash_bytes(b"saved"),
                durable_bytes: 5,
            }),
        }
    }
}

fn loaded(text: &str) -> LoadedDocument {
    LoadedDocument::from_durable_bytes(text.as_bytes(), stickymd_core::LineEnding::Crlf).unwrap()
}

fn fact(text: &str) -> ExternalFileFact {
    loaded(text).into_external_fact()
}

fn present(text: &str) -> ExternalFileState {
    ExternalFileState::Present(fact(text))
}

fn observed(note: &Note, state: ExternalFileState) -> NoteReceipt {
    NoteReceipt::External {
        requested_base: note.editor.view().base_disk_hash,
        result: Ok(state),
    }
}

fn failure() -> StorageFailure {
    StorageFailure::new(FailureKind::Unavailable, "unstable")
}

fn names(effects: NoteEffects) -> Vec<&'static str> {
    names_of(&effects)
}

fn names_of(effects: &NoteEffects) -> Vec<&'static str> {
    effects
        .0
        .iter()
        .map(|effect| match effect {
            NoteEffect::SubmitSave(_) => "submit",
            NoteEffect::InspectExternal { .. } => "inspect",
            NoteEffect::RemoveTemporary(_) => "remove-temporary",
            NoteEffect::PreserveCanonical { .. } => "preserve",
            NoteEffect::ApplyDocument(_) => "apply-document",
            NoteEffect::ResyncProjection => "resync",
            NoteEffect::AssetsAfterRecovery => "assets",
            NoteEffect::NoteBarriers { succeeded: true } => "barriers-ok",
            NoteEffect::NoteBarriers { succeeded: false } => "barriers-failed",
            NoteEffect::Notice(_) => "notice",
            NoteEffect::FaultDisplayStarted => "fault",
            NoteEffect::FaultResolved => "fault-resolved",
            NoteEffect::RefreshTitle => "title",
            NoteEffect::Redraw => "redraw",
        })
        .collect()
}

fn last_notice(effects: NoteEffects) -> Option<Notice> {
    effects.0.into_iter().rev().find_map(|effect| match effect {
        NoteEffect::Notice(notice) => Some(notice),
        _ => None,
    })
}

#[test]
fn keep_local_is_satisfied_only_by_a_force_overwrite_receipt() {
    assert!(keep_local_needs_resubmit(true, true, GUARDED));
    assert!(!keep_local_needs_resubmit(
        true,
        true,
        PersistMode::ForceOverwrite
    ));
    assert!(!keep_local_needs_resubmit(false, true, GUARDED));
    assert!(!keep_local_needs_resubmit(true, false, GUARDED));
}

#[test]
fn an_idle_tick_has_no_effects_and_allocates_nothing() {
    let mut note = Note::new("text");
    assert_eq!(note.io().tick(0).0.capacity(), 0);
}

#[test]
fn a_save_is_guarded_by_the_known_fingerprint() {
    let mut note = Note::new("text");
    let base = hash_bytes(b"base");
    let generation = note.generation();
    note.editor.acknowledge_persisted(generation, base).unwrap();
    let effects = note.io().submit_save(SaveTrigger::Manual, None);
    let mut effects = effects.into_iter();
    let Some(NoteEffect::SubmitSave(request)) = effects.next() else {
        panic!("the request comes first");
    };
    assert_eq!(
        request.mode,
        PersistMode::Guarded {
            expected: Some(base)
        }
    );
    assert_eq!(request.text.as_ref(), "text");
    assert!(note.persistence.note_save_in_flight());
}

#[test]
fn recovery_blocks_every_save_except_its_own() {
    let mut note = Note::new("text");
    note.offer_recovery(None);
    assert!(names(note.io().submit_save(SaveTrigger::Manual, None)).is_empty());
    assert!(!note.persistence.note_save_in_flight());
    assert_eq!(
        names(note.io().submit_save(SaveTrigger::KeepLocal, None)),
        ["submit", "redraw"]
    );
}

#[test]
fn a_saved_receipt_settles_the_barriers_before_the_redraw() {
    let mut note = Note::new("text");
    note.type_letter();
    let receipt = note.saved_receipt(GUARDED);
    assert_eq!(
        names(note.io().on_receipt(receipt, 0)),
        ["title", "barriers-ok", "redraw"]
    );
}

fn receipt_from_the_future(note: &Note) -> NoteReceipt {
    let future = note.generation().checked_next().unwrap();
    NoteReceipt::Save {
        generation: future,
        mode: GUARDED,
        result: Ok(PersistResult::Saved {
            generation: future,
            fingerprint: hash_bytes(b"saved"),
            durable_bytes: 5,
        }),
    }
}

/// A receipt for a generation the document never had counts as a failed save.
#[test]
fn a_receipt_for_an_unreached_generation_fails_the_save() {
    let mut note = Note::new("text");
    note.persistence.note_save_submitted(SaveTrigger::Manual);
    let receipt = receipt_from_the_future(&note);
    assert_eq!(
        names(note.io().on_receipt(receipt, 0)),
        ["fault", "barriers-failed", "redraw"]
    );
    assert!(!note.persistence.note_save_in_flight());
    assert_eq!(note.editor.view().base_disk_hash, None);
    assert_eq!(note.editor.view().text, "text");
}

#[test]
fn a_receipt_for_an_unreached_generation_discharges_nothing() {
    let mut note = Note::new("text");
    note.persistence
        .note_save_submitted(SaveTrigger::RecreateMissing);
    let receipt = receipt_from_the_future(&note);
    let _ = note.io().on_receipt(receipt, 0);
    assert!(!note.persistence.note_save_in_flight());
    assert!(note.persistence.durability_required());
}

/// The operations waiting on the save end, and what they were about stays: the recovery candidate
/// and the conflict are still there to choose from.
#[test]
fn a_receipt_for_an_unreached_generation_ends_what_waits_on_it() {
    let mut note = Note::new("disk");
    note.offer_recovery(None);
    let _ = note.io().resolve(true).unwrap();
    assert!(note.recovery.operation_pending());
    let receipt = receipt_from_the_future(&note);
    let _ = note.io().on_receipt(receipt, 0);
    assert!(!note.recovery.operation_pending());
    assert!(note.recovery.is_pending());

    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let _ = note.io().resolve(false).unwrap();
    let receipt = receipt_from_the_future(&note);
    let effects = note.io().on_receipt(receipt, 0);
    assert!(!names(effects).contains(&"submit"));
    assert!(!note.persistence.keep_local_in_progress());
    assert!(note.persistence.conflict().is_some());
}

#[test]
fn a_valid_older_save_receipt_keeps_the_newer_edit_dirty_and_saves_it() {
    let mut note = Note::new("text");
    note.type_letter();
    let receipt = note.saved_receipt(GUARDED);
    note.type_letter();
    assert_eq!(
        names(note.io().on_receipt(receipt, 0)),
        ["submit", "redraw", "title", "barriers-ok", "redraw"]
    );
    let view = note.editor.view();
    assert!(view.dirty);
    assert_eq!(view.base_disk_hash, Some(hash_bytes(b"saved")));
}

#[test]
fn a_keep_local_handover_holds_the_barriers() {
    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let _ = note.io().resolve(false).unwrap();
    assert!(note.persistence.keep_local_in_progress());
    let generation = note.generation();
    let receipt = NoteReceipt::Save {
        generation,
        mode: GUARDED,
        result: Err(failure()),
    };
    assert_eq!(
        names(note.io().on_receipt(receipt, 0)),
        ["fault", "submit", "redraw", "title", "redraw"]
    );
    let receipt = note.saved_receipt(PersistMode::ForceOverwrite);
    let effects = note.io().on_receipt(receipt, 0);
    assert_eq!(names_of(&effects).first(), Some(&"fault-resolved"));
    assert_eq!(last_notice(effects), Some(Notice::KeptLocal));
    assert!(!note.persistence.keep_local_in_progress());
    assert!(note.persistence.conflict().is_none());
}

#[test]
fn a_stale_identity_changes_nothing() {
    let mut note = Note::new("disk");
    note.offer_recovery(None);
    let _ = note.io().resolve(false).unwrap();
    let operation = note.recovery.operation_id().unwrap();
    let stale = operation + 1;
    let receipts = [
        NoteReceipt::TemporaryRemoved {
            purpose: TemporaryCleanup::RecoveryResolved { operation: stale },
            result: Ok(()),
        },
        NoteReceipt::TemporaryRemoved {
            purpose: TemporaryCleanup::RecoveryResolved { operation: stale },
            result: Err(failure()),
        },
        NoteReceipt::CanonicalPreserved {
            operation: stale,
            result: Ok(PreserveOutcome::Preserved),
        },
        NoteReceipt::CanonicalPreserved {
            operation: stale,
            result: Err(failure()),
        },
    ];
    for receipt in receipts {
        assert!(names(note.io().on_receipt(receipt, 0)).is_empty());
        assert_eq!(note.recovery.operation_id(), Some(operation));
    }
}

#[test]
fn a_superseded_observation_only_schedules_a_recheck() {
    let mut note = Note::new("local");
    let receipt = NoteReceipt::External {
        requested_base: Some(hash_bytes(b"older")),
        result: Ok(present("outside")),
    };
    assert!(names(note.io().on_receipt(receipt, 10)).is_empty());
    assert_eq!(note.editor.view().text, "local");
    assert!(note.persistence.external_deadline().is_some());
}

#[test]
fn a_clean_reload_applies_the_document_before_reporting_it() {
    let mut note = Note::new("start");
    let receipt = observed(&note, present("outside"));
    assert_eq!(
        names(note.io().on_receipt(receipt, 0)),
        ["apply-document", "notice", "title", "redraw"]
    );
    assert_eq!(note.editor.view().text, "outside");
}

#[test]
fn loading_the_external_side_applies_it_before_discarding_the_temporary() {
    let mut note = Note::new("start");
    note.type_letter();
    note.enter_conflict();
    assert_eq!(
        names(note.io().resolve(true).unwrap()),
        [
            "apply-document",
            "remove-temporary",
            "notice",
            "title",
            "redraw"
        ]
    );
    assert!(note.persistence.conflict().is_none());
}

#[test]
fn restoring_resyncs_before_saving_or_preserving() {
    let mut note = Note::new("disk");
    note.offer_recovery(None);
    assert_eq!(
        names(note.io().resolve(true).unwrap()),
        ["resync", "submit", "redraw"]
    );

    let mut note = Note::new("disk");
    note.offer_recovery(Some(PreserveExpectation::Content(hash_bytes(b"\xff"))));
    assert_eq!(
        names(note.io().resolve(true).unwrap()),
        ["resync", "preserve"]
    );
}

#[test]
fn finishing_recovery_converges_the_assets_first() {
    let mut note = Note::new("disk");
    note.offer_recovery(None);
    let _ = note.io().resolve(false).unwrap();
    let operation = note.recovery.operation_id().unwrap();
    let receipt = NoteReceipt::TemporaryRemoved {
        purpose: TemporaryCleanup::RecoveryResolved { operation },
        result: Ok(()),
    };
    assert_eq!(
        names(note.io().on_receipt(receipt, 0)),
        ["assets", "title", "redraw"]
    );
    assert!(!note.recovery.is_pending());
}

#[test]
fn the_keys_are_not_consumed_without_a_recovery_or_a_conflict() {
    let mut note = Note::new("text");
    assert!(note.io().resolve(true).is_none());
    assert!(note.io().resolve(false).is_none());
}

/// P17-N05: only a manual save shows "saved"; a routine autosave shows neither progress nor
/// success.
#[test]
fn only_a_manual_save_shows_saved() {
    let mut note = Note::new("text");
    note.type_letter();
    assert_eq!(
        names(note.io().submit_save(SaveTrigger::Debounce, None)),
        ["submit", "redraw"]
    );
    assert_eq!(note.persistence.manual_save(), None);
    let receipt = note.saved_receipt(GUARDED);
    assert_eq!(last_notice(note.io().on_receipt(receipt, 0)), None);

    note.type_letter();
    let _ = note.io().submit_save(SaveTrigger::Manual, None);
    assert_eq!(note.persistence.manual_save(), Some(note.generation()));
    let receipt = note.saved_receipt(GUARDED);
    assert_eq!(
        last_notice(note.io().on_receipt(receipt, 0)),
        Some(Notice::Saved)
    );
    assert_eq!(note.persistence.manual_save(), None);
}

/// P17-N06: a failed save sets the unresolved failure with its kind; a later success resolves
/// it before its own notice.
#[test]
fn a_failed_save_is_unresolved_until_a_later_save_succeeds() {
    let mut note = Note::new("text");
    note.type_letter();
    let _ = note.io().submit_save(SaveTrigger::Manual, None);
    let receipt = NoteReceipt::Save {
        generation: note.generation(),
        mode: GUARDED,
        result: Err(failure()),
    };
    let effects = note.io().on_receipt(receipt, 0);
    assert_eq!(names(effects).first(), Some(&"fault"));
    assert_eq!(
        note.persistence
            .unresolved_failure()
            .map(|fault| fault.kind),
        Some(SaveFaultKind::Unavailable)
    );
    assert_eq!(note.persistence.manual_save(), None);

    let _ = note.io().submit_save(SaveTrigger::Manual, None);
    assert!(
        note.persistence.unresolved_failure().is_some(),
        "a retry keeps it"
    );
    let receipt = note.saved_receipt(GUARDED);
    let effects = note.io().on_receipt(receipt, 0);
    assert_eq!(names_of(&effects).first(), Some(&"fault-resolved"));
    assert_eq!(last_notice(effects), Some(Notice::Saved));
    assert!(note.persistence.unresolved_failure().is_none());
}

/// P17-N20: once the worker stopped, a save the user asked for is refused aloud, a hide or quit
/// waiting on a save ends at once, a routine autosave does nothing, and so does a choice that
/// must write; loading the external side still works.
#[test]
fn a_stopped_worker_refuses_what_would_need_it() {
    let mut note = Note::new("text");
    note.type_letter();
    assert!(note.persistence.worker_stopped("stopped".into()));
    let effects = note.io().submit_save(SaveTrigger::Manual, None);
    assert_eq!(names_of(&effects), ["notice", "redraw"]);
    assert_eq!(last_notice(effects), Some(Notice::PersistenceUnavailable));
    assert_eq!(note.persistence.manual_save(), None);
    for trigger in [SaveTrigger::HideToTray, SaveTrigger::Shutdown] {
        assert_eq!(
            names(note.io().submit_save(trigger, None)),
            ["barriers-failed"]
        );
    }
    for trigger in [SaveTrigger::Debounce, SaveTrigger::FocusLoss] {
        assert!(names(note.io().submit_save(trigger, None)).is_empty());
    }
    assert!(!note.persistence.note_save_in_flight());

    note.enter_conflict();
    let effects = note.io().resolve(false).unwrap();
    assert_eq!(last_notice(effects), Some(Notice::PersistenceUnavailable));
    assert!(!note.persistence.keep_local_in_progress());
    let effects = note.io().resolve(true).unwrap();
    assert!(names(effects).contains(&"apply-document"));

    let mut note = Note::new("disk");
    note.offer_recovery(None);
    assert!(note.persistence.worker_stopped("stopped".into()));
    for primary in [true, false] {
        let effects = note.io().resolve(primary).unwrap();
        assert_eq!(last_notice(effects), Some(Notice::PersistenceUnavailable));
        assert!(!note.recovery.operation_pending());
    }
}
fn submitted_modes(effects: NoteEffects) -> Vec<PersistMode> {
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            NoteEffect::SubmitSave(request) => Some(request.mode),
            _ => None,
        })
        .collect()
}

fn conflict_receipt(note: &Note, observed: ExternalFileState) -> NoteReceipt {
    let generation = note.generation();
    NoteReceipt::Save {
        generation,
        mode: GUARDED,
        result: Ok(PersistResult::Conflict {
            generation,
            observed,
        }),
    }
}

/// "Keep local" answers one conflict. The guarded save in flight finds the file gone, which
/// ends that conflict; a later, unrelated one must be asked about.
#[test]
fn keep_local_ends_when_a_save_receipt_ends_its_conflict() {
    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let _ = note.io().resolve(false).unwrap();
    let receipt = conflict_receipt(&note, ExternalFileState::Missing);
    let _ = note.io().on_receipt(receipt, 0);
    assert!(note.persistence.conflict().is_none());
    assert!(!note.persistence.keep_local_in_progress());

    note.type_letter();
    let receipt = conflict_receipt(&note, present("someone else's text"));
    let effects = note.io().on_receipt(receipt, 0);
    assert_eq!(submitted_modes(effects), []);
    assert!(note.persistence.conflict().is_some());
}

/// The same when a watcher observation ends the conflict: the save it queues replaces the
/// overwrite that had not started.
#[test]
fn keep_local_does_not_carry_over_to_the_conflict_after_an_observed_end() {
    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let _ = note.io().resolve(false).unwrap();
    let receipt = observed(&note, ExternalFileState::Missing);
    assert_eq!(submitted_modes(note.io().on_receipt(receipt, 0)), [GUARDED]);

    let receipt = conflict_receipt(&note, present("someone else's text"));
    let effects = note.io().on_receipt(receipt, 0);
    assert_eq!(submitted_modes(effects), []);
    assert!(note.persistence.conflict().is_some());
    assert!(!note.persistence.keep_local_in_progress());
}

/// An overwrite already running is still waited for, and settles only its own conflict.
#[test]
fn a_running_overwrite_leaves_a_later_conflict_open() {
    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let _ = note.io().resolve(false).unwrap();
    let receipt = observed(&note, ExternalFileState::Missing);
    let _ = note.io().on_receipt(receipt, 0);
    note.enter_conflict();
    assert!(note.persistence.keep_local_in_progress());
    let receipt = note.saved_receipt(PersistMode::ForceOverwrite);
    let effects = note.io().on_receipt(receipt, 0);
    assert!(!submitted_modes(effects).contains(&PersistMode::ForceOverwrite));
    assert!(!note.persistence.keep_local_in_progress());
    assert!(note.persistence.conflict().is_some());
}

/// SplitMix64 with a fixed seed: the interleavings are the same in every run.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (value ^ (value >> 31)) % bound
    }
}

fn any_state(random: &mut Random, note: &Note) -> ExternalFileState {
    match random.below(4) {
        0 => ExternalFileState::Missing,
        // The content the document already knows.
        1 => {
            let mut known = fact("known");
            if let Some(base) = note.editor.view().base_disk_hash {
                known.fingerprint = base;
            }
            ExternalFileState::Present(known)
        }
        2 => ExternalFileState::InvalidUtf8 {
            fingerprint: hash_bytes(b"\xff"),
        },
        _ => present("someone else's text"),
    }
}

/// The worker's note slot (plan 05: one in flight, one latest pending) under random saves,
/// choices, observations, receipts and failures: an overwrite is only ever submitted for the
/// open conflict on which "keep local" was chosen, and "keep local" never outlives the saves.
#[test]
fn an_overwrite_is_only_submitted_for_the_conflict_it_was_chosen_on() {
    for seed in 0..4_000 {
        let mut random = Random(seed);
        let mut note = Note::new("text");
        let mut pending: Option<PersistRequest> = None;
        let mut running: Option<PersistRequest> = None;
        // Counts the conflicts, and remembers the one "keep local" was last chosen on.
        let mut conflicts = 0;
        let mut chosen = 0;
        let mut trace = Vec::new();
        for _ in 0..60 {
            let conflict_before = note.persistence.conflict().is_some();
            let keeping_before = note.persistence.keep_local_in_progress();
            let step = random.below(9);
            let effects = match step {
                0 => {
                    note.type_letter();
                    None
                }
                1 => Some(note.io().submit_save(SaveTrigger::Debounce, None)),
                2 => Some(note.io().request_save(SaveTrigger::Manual)),
                3 => note.io().resolve(false),
                4 => note.io().resolve(true),
                // The worker starts the pending job.
                5 => {
                    if running.is_none() {
                        running = pending.take();
                    }
                    None
                }
                6 => {
                    let seen = any_state(&mut random, &note);
                    let receipt = observed(&note, seen);
                    Some(note.io().on_receipt(receipt, 0))
                }
                _ => running.take().map(|request| {
                    // Acknowledging a receipt drops the pending job (`session/io.rs`).
                    pending = None;
                    let generation = request.generation;
                    let result = match random.below(3) {
                        0 => Ok(PersistResult::Saved {
                            generation,
                            fingerprint: hash_bytes(&generation.value().to_le_bytes()),
                            durable_bytes: request.text.len(),
                        }),
                        1 => Ok(PersistResult::Conflict {
                            generation,
                            observed: any_state(&mut random, &note),
                        }),
                        _ => Err(failure()),
                    };
                    let receipt = NoteReceipt::Save {
                        generation,
                        mode: request.mode,
                        result,
                    };
                    note.io().on_receipt(receipt, 0)
                }),
            };
            let conflict = note.persistence.conflict().is_some();
            if conflict && !conflict_before {
                conflicts += 1;
            }
            if step == 3 && !keeping_before && note.persistence.keep_local_in_progress() {
                chosen = conflicts;
            }
            for effect in effects.into_iter().flat_map(IntoIterator::into_iter) {
                if let NoteEffect::SubmitSave(request) = effect {
                    let overwrite = request.mode == PersistMode::ForceOverwrite;
                    trace.push((step, overwrite));
                    assert!(
                        !overwrite || (conflict && chosen == conflicts),
                        "seed {seed}: overwrite for conflict {conflicts}, chosen on {chosen}; \
                         (step, overwrite) so far {trace:?}"
                    );
                    pending = Some(request);
                }
            }
            assert!(
                !note.persistence.keep_local_in_progress()
                    || pending.is_some()
                    || running.is_some(),
                "seed {seed}: keep local waits for nothing"
            );
        }
    }
}
/// Line endings are normalised once, at the load boundary: a lone `\r` before CRLF is content
/// (plan 05 #text-encoding-newlines) and is still there in the document and on disk.
#[test]
fn a_lone_cr_before_crlf_survives_every_way_a_file_enters_the_document() {
    let bytes = b"a\r\r\nb";
    let outside = || {
        LoadedDocument::from_durable_bytes(bytes, stickymd_core::LineEnding::Crlf)
            .unwrap()
            .into_external_fact()
    };
    let kept = |note: &Note| {
        assert_eq!(note.editor.view().text, "a\r\nb");
        assert_eq!(
            LoadedDocument::encode_runtime(
                note.editor.view().text,
                note.editor.snapshot().line_ending
            ),
            bytes
        );
    };

    let startup = Note {
        editor: EditorCoordinator::new(
            crate::flow::note_startup::document_from_fact(outside()),
            NoClipboard,
        ),
        persistence: PersistenceCoordinator::default(),
        recovery: RecoveryCoordinator::new(None, None),
    };
    kept(&startup);

    let mut reload = Note::new("start");
    let receipt = observed(&reload, ExternalFileState::Present(outside()));
    let _ = reload.io().on_receipt(receipt, 0);
    kept(&reload);

    let mut conflict = Note::new("start");
    conflict.type_letter();
    let receipt = observed(&conflict, ExternalFileState::Present(outside()));
    let _ = conflict.io().on_receipt(receipt, 0);
    let _ = conflict.io().resolve(true).unwrap();
    kept(&conflict);

    let mut restored = Note::new("disk");
    restored.offer_recovery(None);
    restored.recovery = RecoveryCoordinator::new(
        Some(RecoveryCandidate {
            canonical: Some(loaded("disk")),
            temporary: LoadedDocument::from_durable_bytes(bytes, stickymd_core::LineEnding::Crlf)
                .unwrap(),
            temporary_is_newer: true,
            new_note: stickymd_core::LineEnding::Crlf,
        }),
        None,
    );
    let _ = restored.io().resolve(true).unwrap();
    kept(&restored);
}
