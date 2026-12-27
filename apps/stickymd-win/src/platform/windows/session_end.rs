//! The end of the Windows session: the note's last save, for which `WM_ENDSESSION` waits a while.
//!
//! Windows may end the process once `WM_ENDSESSION` returns, so the window procedure stays in that
//! message while the shell saves. The shell runs on the same thread, which is why the wait goes on
//! dispatching posted messages, winit's own among them. `WM_QUERYENDSESSION` is left alone: its
//! answer stays yes, and the end can still be called off after it.
//!
//! plan_ref: docs/plan/09_windows_shell.md#session-end

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use stickymd_desktop::host::{DesktopEvent, EventSink, HostSignal};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_QS_POSTMESSAGE,
    PM_QS_SENDMESSAGE, PM_REMOVE, PeekMessageW, PostQuitMessage, QS_POSTMESSAGE, QS_SENDMESSAGE,
    WM_NCLBUTTONDOWN, WM_QUIT,
};

/// Windows gives a program five seconds for the message before it offers to end it, or just ends
/// one without a visible window.
pub const NOTE_WAIT: Duration = Duration::from_secs(3);

/// Shared by the host, which passes on the shell's answer, and the window procedure, which waits
/// for it. Both are on the event loop's thread.
#[derive(Clone, Default)]
pub struct SessionEnd {
    answered: Arc<AtomicBool>,
}

impl SessionEnd {
    pub fn answer(&self) {
        self.answered.store(true, Ordering::Relaxed);
    }

    /// Asks the shell to save and returns when it has answered, or after `limit`. A shell that is
    /// busy, such as behind an open dialog, cannot answer and costs the whole `limit`.
    pub fn wait_for_note(&self, sink: &EventSink, limit: Duration) {
        self.answered.store(false, Ordering::Relaxed);
        let deadline = Instant::now() + limit;
        sink.post(DesktopEvent::Host(HostSignal::SessionEnding));
        while !self.answered.load(Ordering::Relaxed) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !dispatch_one(left) {
                return;
            }
        }
    }
}

/// Dispatches the next posted message, waiting for it up to `left`; input stays in the queue.
/// `false` when the event loop has been told to end.
fn dispatch_one(left: Duration) -> bool {
    let mut message = MSG::default();
    let kinds = PM_REMOVE | PM_QS_POSTMESSAGE | PM_QS_SENDMESSAGE;
    // SAFETY: `message` is a live MSG to write to, and no filter by window or number is set.
    if !unsafe { PeekMessageW(&mut message, None, 0, 0, kinds) }.as_bool() {
        // Rounded up, so that the last part of a millisecond is not spent spinning.
        let timeout = u32::try_from(left.as_millis() + 1).unwrap_or(u32::MAX);
        let wake = QS_POSTMESSAGE | QS_SENDMESSAGE;
        // SAFETY: no handles are passed; the call only waits.
        unsafe { MsgWaitForMultipleObjectsEx(None, timeout, wake, MWMO_INPUTAVAILABLE) };
        return true;
    }
    match message.message {
        WM_QUIT => {
            // SAFETY: puts back, on its own thread, the request just taken from the queue.
            unsafe { PostQuitMessage(message.wParam.0 as i32) };
            false
        }
        // winit's drag request: it would start a move loop that waits for the mouse.
        WM_NCLBUTTONDOWN => true,
        _ => {
            // SAFETY: `message` came from this thread's queue just now.
            unsafe { DispatchMessageW(&message) };
            true
        }
    }
}
