//! Minimal pre-window fatal-error presentation.
//!
//! plan_ref: docs/plan/09_windows_shell.md#windows-adapter-mapping

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::HSTRING;

pub fn show_error(title: &str, message: &str) {
    let title = HSTRING::from(title);
    let message = HSTRING::from(message);
    // SAFETY: both HSTRING values remain live for this synchronous call. A null
    // owner is intentional: a startup notice must not depend on a window that
    // may not exist or may be about to end.
    let _ = unsafe { MessageBoxW(None, &message, &title, MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use stickymd_desktop::host::DesktopEvent;
    use stickymd_desktop::testing::stopped_startup;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetDlgItem, GetWindowTextW, IsWindowVisible, PostMessageW, WM_CLOSE,
        WM_KEYDOWN, WM_KEYUP,
    };
    use windows::core::w;
    use winit::event_loop::EventLoop;
    use winit::platform::windows::EventLoopBuilderExtWindows;

    use super::*;

    /// No other window has this title, so the test finds its own notice.
    const TITLE: &str = "StickyMD stopped startup test";
    /// The identifier a message box gives its text.
    const TEXT_CONTROL: i32 = 0xFFFF;

    fn post(window: HWND, message: u32, wparam: usize, lparam: isize) {
        // SAFETY: the window belongs to this process and is alive; the message carries only integers.
        unsafe { PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam)) }.unwrap();
    }

    /// Reads the text of the notice once it is visible, and closes it as its user would. A notice
    /// that never shows would hold the whole test run, so this process ends instead.
    fn read_and_close_the_notice() -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            // SAFETY: both strings are static and the call keeps neither.
            let found = unsafe { FindWindowW(w!("#32770"), &HSTRING::from(TITLE)) };
            if let Ok(notice) = found
                // SAFETY: a query about a window handle, which may be stale.
                && unsafe { IsWindowVisible(notice) }.as_bool()
            {
                // SAFETY: the notice is alive until the message posted below closes it.
                let control = unsafe { GetDlgItem(Some(notice), TEXT_CONTROL) }.unwrap();
                let mut text = [0_u16; 512];
                // SAFETY: `text` outlives the call, which is told its length.
                let length = unsafe { GetWindowTextW(control, &mut text) };
                post(notice, WM_CLOSE, 0, 0);
                return String::from_utf16_lossy(&text[..length as usize]);
            }
            thread::sleep(Duration::from_millis(20));
        }
        eprintln!("the notice never showed");
        std::process::abort();
    }

    /// The real notice in the real event loop: it is visible with the reason, and the letter typed
    /// and the close requested behind it reach the shell only after its startup stopped.
    #[test]
    fn phase15_a_stopped_startup_shows_why_and_ignores_what_arrives_meanwhile() {
        let event_loop = EventLoop::<DesktopEvent>::with_user_event()
            .with_any_thread(true)
            .build()
            .unwrap();
        stopped_startup::a_stopped_startup_ignores_what_arrives_behind_its_notice(
            event_loop,
            |window, reason| {
                let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw()
                else {
                    panic!("not a Win32 window");
                };
                let paper = HWND(handle.hwnd.get() as *mut _);
                post(paper, WM_KEYDOWN, usize::from(b'A'), 0x001E_0001);
                post(paper, WM_KEYUP, usize::from(b'A'), 0xC01E_0001);
                post(paper, WM_CLOSE, 0, 0);
                let reader = thread::spawn(read_and_close_the_notice);
                show_error(TITLE, reason);
                assert_eq!(reader.join().unwrap(), reason);
            },
        );
    }
}
