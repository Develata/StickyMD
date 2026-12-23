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
    use std::io::Write;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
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

    /// The identifier a message box gives its text.
    const TEXT_CONTROL: i32 = 0xFFFF;

    fn post(window: HWND, message: u32, wparam: usize, lparam: isize) -> windows::core::Result<()> {
        // SAFETY: the message carries only integers; a handle that is stale by now is refused.
        unsafe { PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam)) }
    }

    /// The text of the notice titled `title` once it is visible, which is closed as its user would.
    /// `None` if it had returned before anyone saw it. A notice that stays up would hold the whole
    /// test run, so then this process ends instead.
    fn read_and_close(title: &HSTRING, returned: &AtomicBool) -> Option<String> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut seen = None;
        while !returned.load(Ordering::SeqCst) {
            // SAFETY: both strings outlive the call, which keeps neither.
            let found = unsafe { FindWindowW(w!("#32770"), title) };
            if Instant::now() >= deadline {
                // SAFETY: a query about a window handle, which may be stale.
                let visible = found.map(|notice| unsafe { IsWindowVisible(notice) }.as_bool());
                // Written past the test harness, whose captured output an abort loses.
                let _ = writeln!(
                    std::io::stderr(),
                    "the notice did not end; its window is visible: {visible:?}, seen: {seen:?}"
                );
                std::process::abort();
            }
            if let Ok(notice) = found
                // SAFETY: a query about a window handle, which may be stale.
                && unsafe { IsWindowVisible(notice) }.as_bool()
                // SAFETY: as above.
                && let Ok(control) = unsafe { GetDlgItem(Some(notice), TEXT_CONTROL) }
            {
                let mut text = [0_u16; 1024];
                // SAFETY: `text` outlives the call, which is told its length.
                let length = unsafe { GetWindowTextW(control, &mut text) };
                if length > 0 {
                    seen = Some(String::from_utf16_lossy(&text[..length as usize]));
                    let _ = post(notice, WM_CLOSE, 0, 0);
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        seen
    }

    /// The real notice in the real event loop: it is visible with the reason, and the letter typed
    /// and the close requested behind it reach the shell only after its startup stopped. winit makes
    /// one event loop per process, so no other test of this program can have one.
    #[test]
    fn phase15_a_stopped_startup_shows_why_and_ignores_what_arrives_meanwhile() {
        let event_loop = EventLoop::<DesktopEvent>::with_user_event()
            .with_any_thread(true)
            // The process belongs to the other tests as well.
            .with_dpi_aware(false)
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
                post(paper, WM_KEYDOWN, usize::from(b'A'), 0x001E_0001).unwrap();
                post(paper, WM_KEYUP, usize::from(b'A'), 0xC01E_0001).unwrap();
                post(paper, WM_CLOSE, 0, 0).unwrap();
                let title = format!("StickyMD stopped startup {}", std::process::id());
                let returned = Arc::new(AtomicBool::new(false));
                let reader = thread::spawn({
                    let (title, returned) = (HSTRING::from(&title), Arc::clone(&returned));
                    move || read_and_close(&title, &returned)
                });
                show_error(&title, reason);
                returned.store(true, Ordering::SeqCst);
                assert_eq!(reader.join().unwrap().as_deref(), Some(reason));
            },
        );
    }
}
