//! Tells the window's input method to give up the composition it holds.
//!
//! plan_ref: docs/plan/09_windows_shell.md#windows-adapter-mapping
//! plan_ref: docs/plan/07_editor_and_ime.md#composition-kept

use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::Ime::{
    CPS_CANCEL, ImmGetContext, ImmNotifyIME, ImmReleaseContext, NI_COMPOSITIONSTR,
};

/// Cancels the composition of `window`'s input context. A window without a context composes
/// nothing. Nothing is reported: the note already has the text, and a result that still comes is
/// ignored there. The messages this sends reach winit, which queues them behind the current event.
pub fn discard_composition(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(handle.hwnd.get() as *mut c_void);
    // SAFETY: `hwnd` is borrowed from a live winit window on its UI thread. The context is used
    // only when it exists, only before it is released, and released once, to the same window.
    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_invalid() {
            return;
        }
        let _ = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
        let _ = ImmReleaseContext(hwnd, context);
    }
}
