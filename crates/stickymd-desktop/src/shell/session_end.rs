//! The note's last save when the system's session ends, and the answer the host waits for.
//!
//! plan_ref: docs/plan/09_windows_shell.md#session-end

use super::DesktopShell;
use crate::host::Host;

impl<H: Host> DesktopShell<H> {
    pub(super) fn save_for_session_end(&mut self, request: u64) {
        self.session_end = Some(request);
        self.with_session(|app, _, out| app.save_for_session_end(out));
        self.answer_session_end();
    }

    /// Lets the host go once no save is running. After every receipt: a successful save of older
    /// text is followed by one of the newest, which counts as running. A failed one is not followed
    /// by another: what a failed replacement left behind can be ambiguous (plan 05, codes 1176 and
    /// 1177), and the end of the session starts no save on top of it. Only
    /// a "keep local" chosen earlier, which waited for the failed save, still follows.
    pub(super) fn answer_session_end(&mut self) {
        if self.app.persistence().note_save_in_flight() {
            return;
        }
        if let Some(request) = self.session_end.take() {
            self.host.session_end_answered(request);
        }
    }
}
