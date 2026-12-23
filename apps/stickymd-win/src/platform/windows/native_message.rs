//! The Win32 messages the shell needs and winit does not pass on as it should, and the repair of
//! winit's own drag message.
//!
//! Windows sends the system messages read here straight to the window procedure. winit's message
//! hook sees only what `PeekMessageW` takes from the queue, so it would miss them: a subclass of
//! the window reads them instead, whether they were sent or posted.
//!
//! plan_ref: docs/plan/09_windows_shell.md#windows-adapter-mapping

use std::ffi::c_void;

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle};
use stickymd_desktop::host::{DesktopEvent, EventSink, HostSignal};
use thiserror::Error;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    MSG, PBT_APMRESUMEAUTOMATIC, SendMessageW, WM_DISPLAYCHANGE, WM_NCDESTROY, WM_NCLBUTTONDOWN,
    WM_POWERBROADCAST, WM_SETTINGCHANGE,
};

/// Any value works: this program adds no other subclass to the window with this procedure.
const SUBCLASS_ID: usize = 1;

#[derive(Debug, Error)]
pub enum MessageWatchError {
    #[error("window handle is unavailable: {0}")]
    Handle(#[from] HandleError),
    #[error("window handle is not a Win32 HWND")]
    UnsupportedHandle,
    #[error("SetWindowSubclass refused the window")]
    Refused,
}

/// Posts what `host_signal` makes of each message the window gets, until the window ends. Call it
/// on the window's own thread.
pub fn watch(window: &impl HasWindowHandle, sink: EventSink) -> Result<(), MessageWatchError> {
    let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
        return Err(MessageWatchError::UnsupportedHandle);
    };
    watch_hwnd(HWND(handle.hwnd.get() as *mut c_void), sink)
}

fn watch_hwnd(hwnd: HWND, sink: EventSink) -> Result<(), MessageWatchError> {
    let sink = Box::into_raw(Box::new(sink));
    // SAFETY: `hwnd` is a live window of this thread. `watch_procedure` has the SUBCLASSPROC
    // signature and owns `sink` from here until the window's WM_NCDESTROY.
    let installed =
        unsafe { SetWindowSubclass(hwnd, Some(watch_procedure), SUBCLASS_ID, sink as usize) };
    if installed.as_bool() {
        return Ok(());
    }
    // SAFETY: the subclass was not installed, so nothing else holds the box made above.
    drop(unsafe { Box::from_raw(sink) });
    Err(MessageWatchError::Refused)
}

fn host_signal(message: u32, wparam: WPARAM) -> Option<HostSignal> {
    match message {
        WM_SETTINGCHANGE => Some(HostSignal::SystemThemeChanged),
        WM_DISPLAYCHANGE => Some(HostSignal::DisplayTopologyChanged),
        // The displays may have changed while the computer slept.
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => {
            Some(HostSignal::DisplayTopologyChanged)
        }
        _ => None,
    }
}

/// The signal is posted, so the shell handles it after winit has handled this message.
unsafe extern "system" fn watch_procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    sink: usize,
) -> LRESULT {
    let sink = sink as *mut EventSink;
    if let Some(signal) = host_signal(message, wparam) {
        // SAFETY: `watch_hwnd` passed this box, and only WM_NCDESTROY, the window's last message,
        // frees it. The borrow ends before the message goes on.
        unsafe { &*sink }.post(DesktopEvent::Host(signal));
    } else if message == WM_NCDESTROY {
        // SAFETY: this removes the subclass `watch_hwnd` installed, on the window's thread, so no
        // later message reaches the box freed next.
        let _ = unsafe { RemoveWindowSubclass(hwnd, Some(watch_procedure), SUBCLASS_ID) };
        // SAFETY: the box came from `Box::into_raw` in `watch_hwnd` and is freed only here.
        drop(unsafe { Box::from_raw(sink) });
    }
    // SAFETY: the arguments are the ones this procedure was called with; winit's procedure gets
    // every message, unchanged.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// winit's message hook: true when the message was dealt with here.
///
/// winit's malformed synthetic drag message is consumed and synchronously
/// redispatched once with a valid coordinate payload so winit still owns the
/// native drag lifecycle and its `WM_EXITSIZEMOVE` cleanup. Synchronous
/// dispatch starts the modal move loop before another thread can move the
/// cursor away from this message's repaired anchor.
pub fn repair_drag_message(message: *const c_void) -> bool {
    if message.is_null() {
        return false;
    }
    // SAFETY: winit's `with_msg_hook` contract supplies a non-null pointer to
    // a live Win32 MSG for this callback. It is read only and not kept.
    let message = unsafe { &*(message.cast::<MSG>()) };
    if message.message != WM_NCLBUTTONDOWN {
        return false;
    }
    // A queued MSG owns the screen coordinate recorded when the message
    // was posted. It is the race-free replacement for winit's invalid
    // pointer payload and needs no second desktop query.
    let lparam = repair_non_client_drag_lparam(pack_screen_point(message.pt));
    // SAFETY: all scalar values are copied from the live queued MSG; the
    // target HWND remains owned by winit. Same-thread SendMessageW performs
    // a nested synchronous dispatch and retains no Rust data.
    unsafe {
        SendMessageW(
            message.hwnd,
            message.message,
            Some(message.wParam),
            Some(lparam),
        );
    }
    true
}

/// Constructs a correctly packed replacement for a non-client drag message.
///
/// winit 0.30.13 (and the currently published neighbouring versions) casts a
/// stack `POINTS` address to `LPARAM` in its Windows `handle_os_dragging`
/// implementation. Win32 instead requires signed screen x/y values packed in
/// the low/high 16-bit words. Repairing the queued message here keeps winit's
/// native dragging state and `WM_EXITSIZEMOVE` cleanup authoritative while
/// avoiding a duplicated window-move state machine in StickyMD.
fn repair_non_client_drag_lparam(packed_position: u32) -> LPARAM {
    LPARAM((packed_position as i32) as isize)
}

fn pack_screen_point(point: POINT) -> u32 {
    u32::from(point.x as i16 as u16) | (u32::from(point.y as i16 as u16) << 16)
}

#[cfg(test)]
mod phase8_native_message_tests {
    use std::sync::mpsc;

    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMESUSPEND,
        PBT_APMSUSPEND, WINDOW_EX_STYLE, WM_EXITSIZEMOVE, WM_NULL, WS_POPUP,
    };
    use windows::core::w;

    use super::*;

    /// Each message is sent to a real window, as Windows sends it: the ones the shell needs are
    /// posted once, the others not, and the window's end lets go of the sink.
    #[test]
    fn phase8_sent_messages_reach_the_sink_until_the_window_ends() {
        let (posted, received) = mpsc::channel();
        let sink = EventSink::new(move |event| {
            if let DesktopEvent::Host(signal) = event {
                posted.send(signal).unwrap();
            }
        });
        // SAFETY: "STATIC" is a system class; the window stays hidden, belongs to this thread and
        // is destroyed below.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        watch_hwnd(hwnd, sink).unwrap();

        for (message, wparam, expected) in [
            (WM_NULL, 0, None),
            (WM_EXITSIZEMOVE, 0, None),
            (WM_SETTINGCHANGE, 0, Some(HostSignal::SystemThemeChanged)),
            // The value is the colour depth.
            (
                WM_DISPLAYCHANGE,
                32,
                Some(HostSignal::DisplayTopologyChanged),
            ),
            (WM_POWERBROADCAST, PBT_APMSUSPEND, None),
            (
                WM_POWERBROADCAST,
                PBT_APMRESUMEAUTOMATIC,
                Some(HostSignal::DisplayTopologyChanged),
            ),
            // Windows sends it after PBT_APMRESUMEAUTOMATIC when a user woke the computer.
            (WM_POWERBROADCAST, PBT_APMRESUMESUSPEND, None),
            (WM_POWERBROADCAST, PBT_APMPOWERSTATUSCHANGE, None),
        ] {
            // SAFETY: a live window of this thread, and messages that carry no pointer.
            unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam as usize)), None) };
            assert_eq!(
                received.try_iter().collect::<Vec<_>>(),
                Vec::from_iter(expected),
                "message {message:#x} with {wparam}"
            );
        }

        // SAFETY: created above on this thread and not destroyed yet.
        unsafe { DestroyWindow(hwnd) }.unwrap();
        assert_eq!(received.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn phase8_the_message_hook_leaves_other_messages_to_winit() {
        let finish = MSG {
            message: WM_EXITSIZEMOVE,
            ..Default::default()
        };
        assert!(!repair_drag_message((&raw const finish).cast()));
        assert!(!repair_drag_message(std::ptr::null()));
    }

    #[test]
    fn phase8_native_drag_repair_packs_signed_screen_coordinates_in_lparam() {
        let x = -32_i16;
        let y = -15_i16;
        let packed = u32::from(x as u16) | (u32::from(y as u16) << 16);
        let repaired = repair_non_client_drag_lparam(packed);

        let actual = repaired.0 as u32;
        assert_eq!(actual as u16 as i16, x);
        assert_eq!((actual >> 16) as u16 as i16, y);
    }
}
