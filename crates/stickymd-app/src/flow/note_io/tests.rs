//! The exact effect order of the note decisions, without a host. The desktop shell runs the same
//! paths end to end in `phase15_receipt_tests` (`stickymd-desktop`).
//!
//! plan_ref: docs/plan/05_document_persistence.md#external-change-conflict

use stickymd_core::{
    DiskFingerprint, DocumentState, EditKind, ExternalFileFact, ExternalFileState, Generation,
    LineEnding, LoadedDocument, PreserveExpectation, RecoveryCandidate, Selection, hash_bytes,
};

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
    let chosen = PersistMode::expecting(&present("outside"));
    let receipt = note.saved_receipt(chosen);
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

/// A save already running for an ended choice settles nothing about a later conflict.
#[test]
fn a_running_save_of_an_ended_choice_leaves_a_later_conflict_open() {
    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let chosen = submitted_modes(note.io().resolve(false).unwrap())[0];
    let receipt = observed(&note, ExternalFileState::Missing);
    let _ = note.io().on_receipt(receipt, 0);
    note.enter_conflict();
    assert!(!note.persistence.keep_local_in_progress());
    let receipt = note.saved_receipt(chosen);
    let _ = note.io().on_receipt(receipt, 0);
    assert!(note.persistence.conflict().is_some());
}

/// The same version reported again, by the watcher or by an earlier save, leaves the choice
/// standing; another version ends it and nothing is submitted over that one.
#[test]
fn only_another_version_ends_a_pending_choice() {
    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let _ = note.io().resolve(false).unwrap();
    let receipt = observed(&note, present("outside"));
    let _ = note.io().on_receipt(receipt, 0);
    assert!(note.persistence.keep_local_in_progress());

    let receipt = observed(&note, present("changed again"));
    assert_eq!(submitted_modes(note.io().on_receipt(receipt, 0)), []);
    assert!(!note.persistence.keep_local_in_progress());
    assert!(note.persistence.conflict().is_some());
}

/// A conflict with a file that cannot be loaded also opens over a clean note. The text the user
/// chose to keep there is not replaced by the next readable version, however often it is seen.
#[test]
fn keep_local_on_a_clean_note_is_not_answered_by_a_reload() {
    let mut note = Note::new("text");
    let too_large = ExternalFileState::TooLarge { bytes: 99 };
    let receipt = observed(&note, too_large);
    let _ = note.io().on_receipt(receipt, 0);
    assert!(note.persistence.conflict().is_some());
    let _ = note.io().resolve(false).unwrap();

    let receipt = conflict_receipt(&note, present("another"));
    let _ = note.io().on_receipt(receipt, 0);
    assert!(!note.persistence.keep_local_in_progress());
    for _ in 0..2 {
        assert!(note.persistence.conflict().is_some());
        assert_eq!(note.editor.view().text, "text");
        let receipt = observed(&note, present("another"));
        let _ = note.io().on_receipt(receipt, 0);
    }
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

/// What identifies a version of the file. A file over the size limit is never read, so two of the
/// same length cannot be told apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Version {
    Content(DiskFingerprint),
    Missing,
    TooLarge(u64),
}

fn version(state: &ExternalFileState) -> Version {
    match state {
        ExternalFileState::Present(fact) => Version::Content(fact.fingerprint),
        ExternalFileState::InvalidUtf8 { fingerprint } => Version::Content(*fingerprint),
        ExternalFileState::Missing => Version::Missing,
        ExternalFileState::TooLarge { bytes } => Version::TooLarge(*bytes),
    }
}

/// Whether a save in `mode` replaces what the disk holds.
fn publishes(disk: &ExternalFileState, mode: PersistMode) -> bool {
    crate::flow::guarded_publish_verdict(disk, mode) != crate::flow::PublishVerdict::Conflict
}

/// The note with a disk of versions behind it, and the worker between them: one latest pending
/// save, receipts delivered in the order the worker produced them.
struct World {
    note: Note,
    disk: ExternalFileState,
    history: Vec<ExternalFileState>,
    pending: Option<PersistRequest>,
    saving: bool,
    receipts: std::collections::VecDeque<(NoteReceipt, Option<Version>)>,
    /// Versions the app wrote or took into the document, and versions the user chose to
    /// overwrite. Neither is read from a request.
    known: Vec<Version>,
    chosen: Vec<Version>,
    choice: Option<Version>,
    external_writes: u32,
    trace: Vec<String>,
}

impl World {
    fn new() -> Self {
        let mut note = Note::new("text");
        let generation = note.generation();
        note.editor
            .acknowledge_persisted(generation, hash_bytes(b"text"))
            .unwrap();
        Self {
            note,
            disk: present("text"),
            history: Vec::new(),
            pending: None,
            saving: false,
            receipts: Default::default(),
            known: vec![Version::Content(hash_bytes(b"text"))],
            chosen: Vec::new(),
            choice: None,
            external_writes: 0,
            trace: Vec::new(),
        }
    }

    fn conflict(&self) -> Option<Version> {
        self.note
            .persistence
            .conflict()
            .map(|conflict| version(&conflict.external))
    }

    fn external_write(&mut self, random: &mut Random) {
        self.external_writes += 1;
        let number = self.external_writes;
        let next = match random.below(6) {
            0 => ExternalFileState::Missing,
            1 => ExternalFileState::InvalidUtf8 {
                fingerprint: hash_bytes(&number.to_le_bytes()),
            },
            // Two lengths, so that one too large file can follow another of the same length.
            2 => ExternalFileState::TooLarge {
                bytes: 9_000_000 + random.below(2),
            },
            // An earlier version comes back.
            3 if !self.history.is_empty() => {
                let back = random.below(self.history.len() as u64) as usize;
                self.history[back].clone()
            }
            _ => present(&format!("outside {number}")),
        };
        self.history.push(std::mem::replace(&mut self.disk, next));
    }

    fn sample(&mut self) {
        let receipt = observed(&self.note, self.disk.clone());
        self.receipts.push_back((receipt, None));
    }

    /// The worker runs the pending save: the publish happens now, the receipt comes later.
    fn publish(&mut self, random: &mut Random, may_fail: bool) {
        if self.saving {
            return;
        }
        let Some(request) = self.pending.take() else {
            return;
        };
        self.saving = true;
        let generation = request.generation;
        let failing = if may_fail { random.below(8) } else { 7 };
        let mut replaced = None;
        let result = if failing == 0 {
            Err(failure())
        } else if publishes(&self.disk, request.mode) {
            let over = version(&self.disk);
            assert!(
                over == Version::Missing
                    || self.known.contains(&over)
                    || self.chosen.contains(&over),
                "overwrote {over:?}, which nobody chose and the app did not know: {:?}",
                self.trace
            );
            replaced = Some(over);
            let bytes = LoadedDocument::encode_runtime(&request.text, request.line_ending);
            let loaded = LoadedDocument::from_durable_bytes(&bytes, LineEnding::Lf).unwrap();
            self.disk = ExternalFileState::Present(loaded.into_external_fact());
            self.known.push(version(&self.disk));
            // Published, but not proved durable.
            if failing == 1 {
                Err(failure())
            } else {
                Ok(PersistResult::Saved {
                    generation,
                    fingerprint: hash_bytes(&bytes),
                    durable_bytes: bytes.len(),
                })
            }
        } else {
            Ok(PersistResult::Conflict {
                generation,
                observed: self.disk.clone(),
            })
        };
        let receipt = NoteReceipt::Save {
            generation,
            mode: request.mode,
            result,
        };
        self.receipts.push_back((receipt, replaced));
    }

    fn take(&mut self, effects: NoteEffects) {
        for effect in effects {
            if let NoteEffect::SubmitSave(request) = effect {
                self.trace.push(format!("submit {:?}", request.mode));
                self.pending = Some(request);
            }
        }
    }

    fn deliver(&mut self) {
        let Some((receipt, replaced)) = self.receipts.pop_front() else {
            return;
        };
        let conflict = self.conflict();
        let base = self.note.editor.view().base_disk_hash.map(Version::Content);
        let dirty = self.note.editor.view().dirty;
        // What the receipt says is on disk, or what its save replaced.
        let seen = match &receipt {
            NoteReceipt::External {
                result: Ok(state), ..
            }
            | NoteReceipt::Save {
                result:
                    Ok(PersistResult::Conflict {
                        observed: state, ..
                    }),
                ..
            } => Some(version(state)),
            _ => None,
        };
        if matches!(receipt, NoteReceipt::Save { .. }) {
            // Acknowledging a receipt drops the pending job (`session/io.rs`).
            self.pending = None;
            self.saving = false;
        }
        self.trace.push(format!("receipt {seen:?} {replaced:?}"));
        let effects = self.note.io().on_receipt(receipt, 0);
        // No receipt starts a save over an open conflict, but the one that was chosen.
        for effect in &effects.0 {
            if let NoteEffect::SubmitSave(request) = effect {
                assert!(
                    self.conflict().is_none()
                        || self.note.persistence.keep_local_mode() == Some(request.mode),
                    "saved over an open conflict: {:?}",
                    self.trace
                );
            }
        }
        self.take(effects);
        // An open conflict ends only when what it is about is gone: overwritten by a save,
        // back to what the app knew, missing, or taken into a clean document.
        if let Some(open) = conflict
            && self.conflict().is_none()
        {
            assert!(
                replaced == Some(open)
                    || seen == Some(Version::Missing)
                    || (seen.is_some() && seen == base)
                    || (!dirty && seen.is_some()),
                "the conflict over {open:?} was lost: {:?}",
                self.trace
            );
        }
    }

    fn check(&mut self) {
        if let Some(Version::Content(known)) =
            self.note.editor.view().base_disk_hash.map(Version::Content)
            && !self.known.contains(&Version::Content(known))
        {
            self.known.push(Version::Content(known));
        }
        // A pending choice is about the conflict on screen; any other has its own choices.
        if self.note.persistence.keep_local_in_progress() {
            assert_eq!(
                self.conflict(),
                self.choice,
                "a choice is pending over another version: {:?}",
                self.trace
            );
        }
    }
}

/// External writes, watcher samples, publishes and receipts in random order, among edits, saves
/// and choices: no version is overwritten that the user did not choose or the app did not know,
/// an open conflict is not lost, and "keep local" ends once input stops and the queue drains.
#[test]
fn keep_local_overwrites_only_the_version_it_was_chosen_on() {
    for seed in 0..20_000 {
        let mut random = Random(seed);
        let mut world = World::new();
        world.trace.push(format!("seed {seed}"));
        for _ in 0..60 {
            let step = random.below(12);
            world.trace.push(format!("step {step}"));
            match step {
                0 => world.note.type_letter(),
                1 => {
                    let effects = world.note.io().submit_save(SaveTrigger::Debounce, None);
                    world.take(effects);
                }
                2 => {
                    let effects = world.note.io().request_save(SaveTrigger::Manual);
                    world.take(effects);
                }
                3 => {
                    let open = world.conflict();
                    let pending = world.note.persistence.keep_local_in_progress();
                    if let Some(effects) = world.note.io().resolve(false) {
                        if let Some(open) = open
                            && !pending
                        {
                            world.chosen.push(open);
                            world.choice = Some(open);
                        }
                        world.take(effects);
                    }
                }
                4 => {
                    if let Some(effects) = world.note.io().resolve(true) {
                        world.take(effects);
                    }
                }
                5 => world.external_write(&mut random),
                6 => world.sample(),
                7 | 8 => world.publish(&mut random, true),
                _ => world.deliver(),
            }
            world.check();
        }
        for round in 0.. {
            assert!(round < 20, "the queue does not drain: {:?}", world.trace);
            world.publish(&mut random, false);
            if world.receipts.is_empty() {
                break;
            }
            world.deliver();
            world.check();
        }
        assert!(
            !world.note.persistence.keep_local_in_progress(),
            "keep local outlived the queue: {:?}",
            world.trace
        );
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
