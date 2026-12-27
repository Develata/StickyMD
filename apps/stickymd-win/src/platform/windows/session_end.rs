//! The end of the Windows session: the note's last save, for which `WM_ENDSESSION` waits a while.
//!
//! Windows may end the process once `WM_ENDSESSION` returns, so the window procedure stays in that
//! message while the shell saves. The shell runs on the same thread, which is why the wait hands it
//! its events, and only those: any other message could open a menu or a move loop that waits for the
//! user. `WM_QUERYENDSESSION` is left alone: its answer stays yes, and the end can still be called
//! off after it.
//!
//! plan_ref: docs/plan/09_windows_shell.md#session-end

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use stickymd_desktop::host::{DesktopEvent, EventSink, HostSignal};
use windows::Win32::Foundation::WAIT_FAILED;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS, MsgWaitForMultipleObjectsEx,
    PM_REMOVE, PeekMessageW, PostQuitMessage, QS_POSTMESSAGE, QS_SENDMESSAGE,
    RegisterWindowMessageW, WM_QUIT,
};
use windows::core::w;

/// How long the end of the session waits for the note. Windows documents five seconds, after which
/// it offers to end a program, or just ends one without a visible window.
pub const NOTE_WAIT: Duration = Duration::from_secs(3);

/// The longest single sleep, so that a wake-up the queue did not signal costs no more than this.
const SLICE: Duration = Duration::from_millis(20);

/// Shared by the host, which passes on the shell's answer, and the window procedure, which waits
/// for it. Both are on the event loop's thread. Requests are numbered, so an answer that comes
/// after its wait ended is not taken for one to the next.
#[derive(Clone, Default)]
pub struct SessionEnd {
    asked: Arc<AtomicU64>,
    answered: Arc<AtomicU64>,
    waiting: Arc<AtomicBool>,
}

impl SessionEnd {
    pub fn answer(&self, request: u64) {
        self.answered.fetch_max(request, Ordering::Relaxed);
    }

    /// Asks the shell to save and returns when it has answered, or once `limit` has passed. A shell
    /// that is busy, such as behind an open dialog, cannot answer and costs the whole `limit`.
    /// The message sent again meanwhile returns at once, so that the limits do not add up.
    pub fn wait_for_note(&self, sink: &EventSink, limit: Duration) {
        if self.waiting.swap(true, Ordering::Relaxed) {
            return;
        }
        self.wait_for_answer(sink, limit);
        self.waiting.store(false, Ordering::Relaxed);
    }

    fn wait_for_answer(&self, sink: &EventSink, limit: Duration) {
        let deadline = Instant::now() + limit;
        let request = self.asked.fetch_add(1, Ordering::Relaxed) + 1;
        sink.post(DesktopEvent::Host(HostSignal::SessionEnding(request)));
        // The message by which winit 0.30.13 tells its loop of one event sent through the proxy
        // (`USER_EVENT_MSG_ID`). The same name gives every caller the same number.
        // SAFETY: the name is a literal that outlives the call.
        let shell_event = unsafe { RegisterWindowMessageW(w!("Winit::WakeupMsg")) };
        if shell_event == 0 {
            return;
        }
        while self.answered.load(Ordering::Relaxed) < request {
            if deadline <= Instant::now() || !dispatch_or_wait(shell_event, deadline) {
                return;
            }
        }
    }
}

/// Dispatches the next `kind` message, or waits a little for one; every other posted message and
/// all input stay in the queue. `false` when the event loop has been told to end.
fn dispatch_or_wait(kind: u32, deadline: Instant) -> bool {
    let mut message = MSG::default();
    // SAFETY: `message` is a live MSG to write to.
    if unsafe { PeekMessageW(&mut message, None, kind, kind, PM_REMOVE) }.as_bool() {
        if message.message == WM_QUIT {
            // SAFETY: puts back, on its own thread, the request just taken from the queue.
            unsafe { PostQuitMessage(message.wParam.0 as i32) };
            return false;
        }
        // SAFETY: `message` came from this thread's queue just now.
        unsafe { DispatchMessageW(&message) };
        return true;
    }
    // Read again: the call above also runs what other threads sent to this one.
    let slice = SLICE.min(deadline.saturating_duration_since(Instant::now()));
    let milliseconds = u32::try_from(slice.as_millis()).unwrap_or(0).max(1);
    // Without `MWMO_INPUTAVAILABLE` a message that is left in the queue does not end every wait.
    // SAFETY: no handles are passed; the call only waits.
    let woken = unsafe {
        MsgWaitForMultipleObjectsEx(
            None,
            milliseconds,
            QS_POSTMESSAGE | QS_SENDMESSAGE,
            MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS(0),
        )
    };
    if woken == WAIT_FAILED {
        std::thread::sleep(slice);
    }
    true
}
