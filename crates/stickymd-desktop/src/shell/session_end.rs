//! The note's last save when the system's session ends, and the answer the host waits for.
//!
//! plan_ref: docs/plan/09_windows_shell.md#session-end

use super::DesktopShell;
use crate::host::Host;

/// A host that holds the end of the session up until it is answered.
pub(super) struct SessionEndRequest {
    request: u64,
    /// The save now running began before the request. Should it fail, the text typed since has not
    /// been tried yet: the worker drops what is queued behind a save when that save reports.
    untried: bool,
}

impl<H: Host> DesktopShell<H> {
    pub(super) fn save_for_session_end(&mut self, request: u64) {
        self.session_end = Some(SessionEndRequest {
            request,
            untried: self.app.persistence().note_save_in_flight(),
        });
        self.with_session(|app, _, out| app.save_for_session_end(out));
        self.answer_session_end();
    }

    /// Lets the host go once no save is running. After every receipt: a successful save of older
    /// text is followed by one of the newest, which counts as running.
    pub(super) fn answer_session_end(&mut self) {
        let Some(end) = &mut self.session_end else {
            return;
        };
        if self.app.persistence().note_save_in_flight() {
            return;
        }
        let request = end.request;
        if std::mem::take(&mut end.untried) {
            self.with_session(|app, _, out| app.save_for_session_end(out));
            if self.app.persistence().note_save_in_flight() {
                return;
            }
        }
        self.session_end = None;
        self.host.session_end_answered(request);
    }
}
