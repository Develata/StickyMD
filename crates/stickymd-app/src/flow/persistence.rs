//! Persistence coordination state, independent of filesystem APIs and UI types.
//!
//! plan_ref: docs/plan/05_document_persistence.md#external-change-conflict

use stickymd_core::{
    DiskFingerprint, ExternalFileFact, ExternalFileState, FileConflict, Generation,
};

use super::{
    AutosaveAction, AutosaveScheduler, ExternalDecision, SaveTrigger, decide_external_change,
};
use crate::ports::{FailureKind, PersistMode};

pub const EXTERNAL_DEBOUNCE_MS: u64 = 150;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconciliationAction {
    IgnoreKnown,
    RecreateMissing,
    ReloadClean(ExternalFileFact),
    ConflictChanged,
}

/// The coarse kind of an unresolved save failure (plan 04 `SaveState.unresolved_failure`):
/// the port's `FailureKind`, plus a stopped persistence worker. Finer causes live in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFaultKind {
    Failed,
    Unavailable,
    Unsupported,
    WorkerUnavailable,
}

impl From<FailureKind> for SaveFaultKind {
    fn from(kind: FailureKind) -> Self {
        match kind {
            FailureKind::Failed => Self::Failed,
            FailureKind::Unavailable => Self::Unavailable,
            FailureKind::Unsupported => Self::Unsupported,
        }
    }
}

/// A save failure that no later save has resolved yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFault {
    pub kind: SaveFaultKind,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct PersistenceCoordinator {
    autosave: AutosaveScheduler,
    external_deadline_ms: Option<u64>,
    conflict: Option<FileConflict>,
    recovery_pending: bool,
    note_save_in_flight: bool,
    required_write_in_flight: bool,
    durability_required: bool,
    /// "Keep local" from the choice until its save is settled: the mode of that save, which
    /// names the version the choice was made on. `Some` only while the open conflict is about
    /// that version; anything else that becomes of the conflict ends the choice.
    keep_local: Option<PersistMode>,
    /// Set by any failed save and by a stopped worker; only a later successful save clears it.
    unresolved_failure: Option<SaveFault>,
    /// The generation a manual save (Ctrl+S) asked for. The worker coalesces note writes and a
    /// follow-up is resubmitted as a debounce, so the trigger cannot ride on the receipt; the
    /// first successful save reaching this generation completes it.
    manual_save: Option<Generation>,
    /// The persistence worker stopped: nothing submitted to it will ever report back.
    worker_stopped: bool,
}

impl PersistenceCoordinator {
    /// Records a failed save. Returns whether a new segment of the fault display starts: the
    /// failure is new, or its kind changed. The text is always the latest one.
    pub fn record_save_failure(&mut self, kind: SaveFaultKind, text: String) -> bool {
        let new_segment = self
            .unresolved_failure
            .as_ref()
            .is_none_or(|fault| fault.kind != kind);
        self.unresolved_failure = Some(SaveFault { kind, text });
        self.manual_save = None;
        new_segment
    }

    /// A save succeeded: returns whether this resolved a save failure.
    pub fn resolve_save_failure(&mut self) -> bool {
        self.unresolved_failure.take().is_some()
    }

    pub fn unresolved_failure(&self) -> Option<&SaveFault> {
        self.unresolved_failure.as_ref()
    }

    /// Ctrl+S submitted a save of `generation`.
    pub fn begin_manual_save(&mut self, generation: Generation) {
        self.manual_save = Some(generation);
    }

    /// A save of `generation` succeeded: returns whether it completes the manual save.
    pub fn complete_manual_save(&mut self, generation: Generation) -> bool {
        if self.manual_save.is_some_and(|wanted| generation >= wanted) {
            self.manual_save = None;
            true
        } else {
            false
        }
    }

    /// The manual save ended without saving (a conflict answered it).
    pub fn cancel_manual_save(&mut self) {
        self.manual_save = None;
    }

    pub const fn manual_save(&self) -> Option<Generation> {
        self.manual_save
    }

    /// The worker stopped. Every persistence operation still waiting for it ends: the "keep
    /// local" write and the manual save. Returns whether a new segment of the fault display
    /// starts.
    pub fn worker_stopped(&mut self, text: String) -> bool {
        self.worker_stopped = true;
        self.keep_local = None;
        self.note_save_in_flight = false;
        self.required_write_in_flight = false;
        self.record_save_failure(SaveFaultKind::WorkerUnavailable, text)
    }

    pub const fn worker_available(&self) -> bool {
        !self.worker_stopped
    }

    pub fn on_document_changed(&mut self, now_ms: u64, generation: Generation) {
        if self.conflict.is_none() {
            self.autosave.on_document_changed(now_ms, generation);
        }
    }

    pub fn request_save(
        &mut self,
        generation: Generation,
        trigger: SaveTrigger,
    ) -> Option<AutosaveAction> {
        self.autosave.request_now(generation, trigger)
    }

    pub fn tick_autosave(&mut self, now_ms: u64) -> Option<AutosaveAction> {
        self.autosave.tick(now_ms)
    }

    pub fn autosave_deadline(&self) -> Option<u64> {
        self.autosave.next_deadline_ms()
    }

    pub fn on_watch_hint(&mut self, now_ms: u64) {
        self.external_deadline_ms = now_ms.checked_add(EXTERNAL_DEBOUNCE_MS);
    }

    pub fn take_external_check(&mut self, now_ms: u64) -> bool {
        if self
            .external_deadline_ms
            .is_some_and(|deadline| now_ms >= deadline)
        {
            self.external_deadline_ms = None;
            true
        } else {
            false
        }
    }

    pub fn external_deadline(&self) -> Option<u64> {
        self.external_deadline_ms
    }

    /// Whether an external observation requested while `requested_base` was the known Durable
    /// Fingerprint still applies now that it is `current_base`. If the known fingerprint
    /// changed in between (a self-save or an accepted reload), the observation may predate
    /// that durable change: it is not applied, and a fresh check is scheduled instead, so a
    /// real external change is still observed.
    pub fn external_observation_current(
        &mut self,
        requested_base: Option<DiskFingerprint>,
        current_base: Option<DiskFingerprint>,
        now_ms: u64,
    ) -> bool {
        if requested_base == current_base {
            true
        } else {
            self.on_watch_hint(now_ms);
            false
        }
    }

    /// Classify one fresh durable observation and advance only the conflict /
    /// durability coordination state. Canonical text replacement remains a
    /// separate typed capability owned by `EditorCoordinator`.
    pub fn observe_external(
        &mut self,
        dirty: bool,
        base_disk_hash: Option<DiskFingerprint>,
        generation: Generation,
        external: ExternalFileState,
    ) -> ReconciliationAction {
        // With "keep local" chosen the text is one the user asked to keep, dirty or not. The
        // choice ends with another version, but a conflict over readable text is then open, and
        // it stays theirs to answer.
        let keeps_text = dirty
            || self.keep_local.is_some()
            || matches!(&self.conflict, Some(conflict)
                if matches!(conflict.external, ExternalFileState::Present(_)));
        match decide_external_change(keeps_text, base_disk_hash, external) {
            ExternalDecision::IgnoreKnown => {
                self.confirm_durable_present();
                self.clear_conflict();
                ReconciliationAction::IgnoreKnown
            }
            ExternalDecision::RecreateMissing => {
                self.clear_conflict();
                ReconciliationAction::RecreateMissing
            }
            ExternalDecision::ReloadClean(fact) => ReconciliationAction::ReloadClean(fact),
            ExternalDecision::EnterConflict(external) => {
                let conflict = FileConflict {
                    external,
                    detected_at_generation: generation,
                    previous_disk_fingerprint: base_disk_hash,
                };
                if self.conflict.is_some() {
                    self.update_conflict(conflict);
                } else {
                    self.enter_conflict(conflict);
                }
                ReconciliationAction::ConflictChanged
            }
        }
    }

    pub fn enter_conflict(&mut self, conflict: FileConflict) {
        self.end_keep_local_over_another_version(&conflict);
        self.conflict = Some(conflict);
        self.refresh_autosave_pause();
    }

    pub fn update_conflict(&mut self, conflict: FileConflict) {
        debug_assert!(self.conflict.is_some());
        self.end_keep_local_over_another_version(&conflict);
        self.conflict = Some(conflict);
    }

    pub fn conflict(&self) -> Option<&FileConflict> {
        self.conflict.as_ref()
    }

    pub fn clear_conflict(&mut self) {
        self.conflict = None;
        self.keep_local = None;
        self.refresh_autosave_pause();
    }

    /// Chooses "keep local" on the open conflict: the mode of the save that carries it out.
    pub fn begin_keep_local(&mut self) -> Option<PersistMode> {
        self.keep_local = self
            .conflict
            .as_ref()
            .map(|conflict| PersistMode::expecting(&conflict.external));
        self.keep_local
    }

    pub fn end_keep_local(&mut self) {
        self.keep_local = None;
    }

    pub fn keep_local_in_progress(&self) -> bool {
        self.keep_local.is_some()
    }

    pub fn keep_local_mode(&self) -> Option<PersistMode> {
        self.keep_local
    }

    /// The same version reported again leaves the choice standing.
    fn end_keep_local_over_another_version(&mut self, conflict: &FileConflict) {
        if self.keep_local != Some(PersistMode::expecting(&conflict.external)) {
            self.keep_local = None;
        }
    }

    pub fn set_recovery_pending(&mut self, pending: bool) {
        self.recovery_pending = pending;
        self.refresh_autosave_pause();
    }

    fn refresh_autosave_pause(&mut self) {
        self.autosave
            .set_paused(self.recovery_pending || self.conflict.is_some());
    }

    /// Record an actual hand-off to the bounded note worker. A recreate request
    /// remains required until a write that began after it succeeds, whatever asked for that
    /// write: it put the file back. A save already in flight when the file was found missing
    /// proves nothing about it, so the durable path is inspected again.
    pub fn note_save_submitted(&mut self, trigger: SaveTrigger) {
        let required = trigger == SaveTrigger::RecreateMissing;
        if required {
            self.durability_required = true;
        }
        if !self.note_save_in_flight {
            self.note_save_in_flight = true;
            self.required_write_in_flight = self.durability_required;
        } else if required {
            self.required_write_in_flight = false;
        }
    }

    pub fn note_save_finished(&mut self, succeeded: bool) -> bool {
        let completed_required = self.required_write_in_flight;
        if succeeded && completed_required {
            self.durability_required = false;
        }
        self.note_save_in_flight = false;
        self.required_write_in_flight = false;
        completed_required
    }

    pub fn durability_required(&self) -> bool {
        self.durability_required
    }

    pub const fn note_save_in_flight(&self) -> bool {
        self.note_save_in_flight
    }

    /// A fresh inspection found the expected durable file. This discharges a
    /// conservative recreate obligation left behind by an overlapping save.
    pub fn confirm_durable_present(&mut self) {
        self.durability_required = false;
    }

    /// The document accepted external durable content (a clean reload, or "load external" in a
    /// conflict): the durable file is the one now loaded, so any recreate obligation it
    /// supersedes is discharged together with the conflict (plan 05 / plan 09).
    pub fn accept_external(&mut self) {
        self.confirm_durable_present();
        self.clear_conflict();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stickymd_core::{LineEnding, hash_bytes};

    #[test]
    fn an_observation_requested_before_a_durable_change_is_superseded_and_rechecked() {
        let mut flow = PersistenceCoordinator::default();
        let old = Some(hash_bytes(b"old"));
        let new = Some(hash_bytes(b"new"));
        assert!(flow.external_observation_current(old, old, 10));
        assert_eq!(flow.external_deadline(), None);
        assert!(flow.external_observation_current(None, None, 10));
        assert!(!flow.external_observation_current(old, new, 10));
        assert!(!flow.external_observation_current(None, new, 10));
        assert_eq!(flow.external_deadline(), Some(10 + EXTERNAL_DEBOUNCE_MS));
    }

    /// P17-N06 and P17-N17: a failed save sets the unresolved failure; another failure of the
    /// same kind, though its text differs, does not start a new segment; only a later successful
    /// save clears it, and a retry being submitted does not.
    #[test]
    fn a_save_failure_stays_until_a_later_save_succeeds() {
        let mut flow = PersistenceCoordinator::default();
        assert!(flow.record_save_failure(SaveFaultKind::Failed, "建目录失败".into()));
        assert!(!flow.record_save_failure(SaveFaultKind::Failed, "发布失败".into()));
        assert_eq!(
            flow.unresolved_failure().map(|fault| fault.text.as_str()),
            Some("发布失败")
        );
        flow.note_save_submitted(SaveTrigger::Manual);
        assert!(flow.unresolved_failure().is_some(), "a retry keeps it");
        assert!(flow.resolve_save_failure());
        assert!(flow.unresolved_failure().is_none());
        assert!(!flow.resolve_save_failure());
    }

    /// P17-N14: a failure that changes kind starts a new segment of the fault display.
    #[test]
    fn a_failure_that_changes_kind_starts_a_new_segment() {
        let mut flow = PersistenceCoordinator::default();
        assert!(flow.record_save_failure(SaveFaultKind::Failed, "x".into()));
        assert!(flow.worker_stopped("worker stopped".into()));
        assert_eq!(
            flow.unresolved_failure().map(|fault| fault.kind),
            Some(SaveFaultKind::WorkerUnavailable)
        );
        assert!(flow.record_save_failure(SaveFaultKind::Unavailable, "y".into()));
    }

    /// P17-N20: a stopped worker ends the operations waiting on it.
    #[test]
    fn a_stopped_worker_ends_what_waits_on_it() {
        let mut flow = PersistenceCoordinator::default();
        flow.enter_conflict(FileConflict {
            external: ExternalFileState::Missing,
            detected_at_generation: Generation::initial(),
            previous_disk_fingerprint: None,
        });
        assert!(flow.begin_keep_local().is_some());
        flow.note_save_submitted(SaveTrigger::KeepLocal);
        flow.begin_manual_save(Generation::initial());
        assert!(flow.worker_available());
        assert!(flow.worker_stopped("stopped".into()));
        assert!(!flow.worker_available());
        assert!(!flow.keep_local_in_progress());
        assert!(!flow.note_save_in_flight());
        assert_eq!(flow.manual_save(), None);
    }

    /// The manual save completes with the first success that reaches its generation.
    #[test]
    fn a_manual_save_completes_when_a_save_reaches_its_generation() {
        let mut flow = PersistenceCoordinator::default();
        let first = Generation::initial();
        let second = first.checked_next().unwrap();
        flow.begin_manual_save(second);
        assert!(!flow.complete_manual_save(first));
        assert_eq!(flow.manual_save(), Some(second));
        assert!(flow.complete_manual_save(second));
        assert_eq!(flow.manual_save(), None);
        flow.begin_manual_save(first);
        flow.record_save_failure(SaveFaultKind::Failed, "x".into());
        assert_eq!(flow.manual_save(), None, "a failure ends it");
    }

    #[test]
    fn raw_watch_hints_coalesce_to_one_check() {
        let mut flow = PersistenceCoordinator::default();
        for now in 0..100 {
            flow.on_watch_hint(now);
        }
        assert!(!flow.take_external_check(248));
        assert!(flow.take_external_check(249));
        assert!(!flow.take_external_check(1000));
    }

    #[test]
    fn unrelated_save_receipt_cannot_satisfy_required_recreate() {
        let mut flow = PersistenceCoordinator::default();
        flow.note_save_submitted(SaveTrigger::Debounce);
        flow.note_save_submitted(SaveTrigger::RecreateMissing);
        assert!(!flow.note_save_finished(true));

        assert!(flow.durability_required());
        assert!(!flow.note_save_in_flight);

        flow.note_save_submitted(SaveTrigger::RecreateMissing);
        assert!(flow.note_save_finished(true));
        assert!(!flow.durability_required());
        assert!(!flow.note_save_in_flight());
    }

    /// Without this a quit that saves again would never settle: each save would leave the
    /// obligation standing, and so ask for the next one.
    #[test]
    fn a_save_begun_after_the_file_went_missing_discharges_the_recreate() {
        let mut flow = PersistenceCoordinator::default();
        flow.note_save_submitted(SaveTrigger::RecreateMissing);
        assert!(flow.note_save_finished(false));
        assert!(flow.durability_required());

        flow.note_save_submitted(SaveTrigger::Shutdown);
        // Found missing again while that save runs: it proves nothing about this one.
        flow.note_save_submitted(SaveTrigger::RecreateMissing);
        assert!(!flow.note_save_finished(true));
        assert!(flow.durability_required());

        flow.note_save_submitted(SaveTrigger::Shutdown);
        assert!(flow.note_save_finished(true));
        assert!(!flow.durability_required());
    }

    #[test]
    fn recovery_and_conflict_pause_are_independent() {
        let mut flow = PersistenceCoordinator::default();
        flow.set_recovery_pending(true);
        flow.clear_conflict();
        assert!(
            flow.request_save(Generation::initial(), SaveTrigger::Manual)
                .is_none()
        );
        flow.set_recovery_pending(false);
        assert!(
            flow.request_save(Generation::initial(), SaveTrigger::Manual)
                .is_some()
        );
    }

    #[test]
    fn known_base_and_missing_observations_clear_stale_conflicts() {
        let mut flow = PersistenceCoordinator::default();
        let known = hash_bytes(b"known");
        flow.enter_conflict(FileConflict {
            external: ExternalFileState::InvalidUtf8 {
                fingerprint: hash_bytes(&[0xff]),
            },
            detected_at_generation: Generation::initial(),
            previous_disk_fingerprint: Some(known),
        });
        assert_eq!(
            flow.observe_external(
                true,
                Some(known),
                Generation::initial(),
                ExternalFileState::Present(ExternalFileFact {
                    fingerprint: known,
                    text: "known".into(),
                    line_ending: LineEnding::Lf,
                    durable_len: 5,
                })
            ),
            ReconciliationAction::IgnoreKnown
        );
        assert!(flow.conflict().is_none());

        flow.enter_conflict(FileConflict {
            external: ExternalFileState::Present(ExternalFileFact {
                fingerprint: hash_bytes(b"old external"),
                text: "old external".into(),
                line_ending: LineEnding::Lf,
                durable_len: 12,
            }),
            detected_at_generation: Generation::initial(),
            previous_disk_fingerprint: Some(known),
        });
        assert_eq!(
            flow.observe_external(
                true,
                Some(known),
                Generation::initial(),
                ExternalFileState::Missing
            ),
            ReconciliationAction::RecreateMissing
        );
        assert!(flow.conflict().is_none());
    }

    /// A missing note leaves a recreate obligation; if the file then reappears with other
    /// content and the user loads it, that obligation must not keep the quit barrier closed.
    /// Both runtime loads accept external content: a clean reload (no conflict) and loading the
    /// external side of a conflict.
    #[test]
    fn loading_external_content_discharges_a_superseded_recreate() {
        for through_conflict in [false, true] {
            let mut flow = PersistenceCoordinator::default();
            flow.note_save_submitted(SaveTrigger::RecreateMissing);
            // The recreate write itself failed, so the obligation stays.
            assert!(flow.note_save_finished(false));
            assert!(flow.durability_required());
            if through_conflict {
                flow.enter_conflict(FileConflict {
                    external: ExternalFileState::Present(ExternalFileFact {
                        fingerprint: hash_bytes(b"external"),
                        text: "external".into(),
                        line_ending: LineEnding::Lf,
                        durable_len: 8,
                    }),
                    detected_at_generation: Generation::initial(),
                    previous_disk_fingerprint: None,
                });
            }
            flow.accept_external();
            assert!(!flow.durability_required(), "conflict: {through_conflict}");
            assert!(flow.conflict().is_none());
            assert!(
                flow.request_save(Generation::initial(), SaveTrigger::Manual)
                    .is_some()
            );
        }
    }
}
