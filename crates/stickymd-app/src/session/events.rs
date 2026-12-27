//! The session's part of an event: focus changes, one event pass and an export request.
//!
//! plan_ref: docs/plan/03_system_architecture.md#interaction-shell
//! plan_ref: docs/plan/05_document_persistence.md#autosave-and-save-queue

use std::path::PathBuf;

use crate::flow::SaveTrigger;
use crate::flow::notice::Notice;
use crate::flow::window::state::WindowIntent;
use crate::instruction::SaveReason;
use crate::ports::ExportRequest;

use super::turns::Turn;
use super::{AppSession, ShellEffect, ShellEffects};

impl AppSession {
    /// The shell ends what it owns first, and with it an opacity edit that commits on focus loss.
    pub fn on_focus_changed(&mut self, focused: bool, out: &mut ShellEffects) {
        self.editor.focused = focused;
        if !focused {
            out.push(ShellEffect::FocusLost);
            out.turn(Turn::FocusLoss);
        }
    }

    pub(super) fn end_focus(&mut self, out: &mut ShellEffects) {
        // The shell has kept the note's composition with what it owns (`commit_composition`).
        self.cancel_composition(out);
        // Focus loss ends either keyboard owner's provisional composition.
        // Do not depend on a later native Ime::Disabled event to release the guard.
        self.search.set_preedit(String::new(), None);
        if self.coordinator.view().dirty {
            self.save_now(SaveReason::FocusLoss, out);
        }
    }

    pub fn save_now(&mut self, reason: SaveReason, out: &mut ShellEffects) {
        self.request_save(
            match reason {
                SaveReason::Manual => SaveTrigger::Manual,
                SaveReason::FocusLoss => SaveTrigger::FocusLoss,
            },
            out,
        );
    }

    /// The system's session ends, whatever comes of this: one save of what the disk lacks. An open
    /// conflict or recovery choice still refuses it, since nobody can be asked any more.
    pub fn save_for_session_end(&mut self, out: &mut ShellEffects) {
        if self.coordinator.view().dirty || self.persistence.durability_required() {
            self.request_save(SaveTrigger::Shutdown, out);
        }
    }

    /// Everything due by `now_ms`: the shown notice's expiry, the note, then Preview, then the
    /// debounced zoom and the window.
    pub fn settle(&mut self, now_ms: u64, out: &mut ShellEffects) {
        self.expire_notice(now_ms, out);
        let effects = self.note_io().tick(now_ms);
        Self::queue_note(effects, out);
        out.turn(Turn::PreviewTick { now_ms });
        out.turn(Turn::WindowTick { now_ms });
    }

    pub(super) fn tick_preview(&mut self, now_ms: u64, out: &mut ShellEffects) {
        if let Some(action) = self.preview_flow.tick(now_ms) {
            out.push(ShellEffect::SubmitPreview(action));
        }
    }

    pub(super) fn tick_window(&mut self, now_ms: u64, out: &mut ShellEffects) {
        if self
            .zoom_config_deadline
            .is_some_and(|deadline| now_ms >= deadline)
        {
            self.zoom_config_deadline = None;
            self.submit_config_if_needed();
        }
        self.dispatch_window_intent(WindowIntent::Tick { now_ms }, out);
    }

    /// Whether an export may ask where to go; only one runs at a time.
    pub fn begin_export(&mut self, out: &mut ShellEffects) -> bool {
        if self.export_in_flight {
            self.show_notice(Notice::ExportBusy, out);
            return false;
        }
        true
    }

    pub fn submit_export(&mut self, target: PathBuf, out: &mut ShellEffects) {
        let request = ExportRequest {
            snapshot: self.coordinator.snapshot(),
            target,
        };
        if self.worker.submit_export(request) {
            // Shown in the derived layer until the receipt settles it.
            self.export_in_flight = true;
            out.push(ShellEffect::RedrawNeeded);
        } else {
            self.show_notice(Notice::ExportQueueUnavailable, out);
        }
    }
}
