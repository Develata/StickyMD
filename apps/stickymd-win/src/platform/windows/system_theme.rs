//! The system's app theme, and the message that says it may have changed.
//!
//! winit 0.30.13 asks uxtheme's `ShouldAppsUseDarkMode` on `WM_SETTINGCHANGE`. On Windows 11 that
//! answer can still be the previous one when only the app mode changed
//! (<https://github.com/rust-windowing/winit/issues/4161>), so this host reads the theme itself.
//! The module can go once the locked winit carries the fix (winit pull request 4453).
//!
//! plan_ref: docs/plan/09_windows_shell.md#theme-opacity-and-content-zoom

use std::ffi::c_void;

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle};
use stickymd_desktop::host::{DesktopEvent, EventSink, HostSignal};
use thiserror::Error;
use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WM_NCDESTROY,
    WM_SETTINGCHANGE,
};
use winit::window::Theme;

/// Any value works: this program adds no other subclass to the window with this procedure.
const SUBCLASS_ID: usize = 1;

#[derive(Debug, Error)]
pub enum SettingsWatchError {
    #[error("window handle is unavailable: {0}")]
    Handle(#[from] HandleError),
    #[error("window handle is not a Win32 HWND")]
    UnsupportedHandle,
    #[error("SetWindowSubclass refused the window")]
    Refused,
}

/// The app theme now; `None` when Windows does not say.
pub fn read() -> Option<Theme> {
    let foreground = UISettings::new()
        .and_then(|settings| settings.GetColorValue(UIColorType::Foreground))
        .inspect_err(|error| eprintln!("the system theme could not be read: {error}"))
        .ok();
    app_theme(high_contrast(), foreground)
}

/// High contrast counts as Light whatever the app mode is, as in winit. Otherwise dark apps are
/// the ones with a light foreground, by the weights Microsoft documents for this test.
fn app_theme(high_contrast: bool, foreground: Option<Color>) -> Option<Theme> {
    if high_contrast {
        return Some(Theme::Light);
    }
    let Color { R, G, B, .. } = foreground?;
    let light_foreground = 5 * u32::from(G) + 2 * u32::from(R) + u32::from(B) > 8 * 128;
    Some(if light_foreground {
        Theme::Dark
    } else {
        Theme::Light
    })
}

fn high_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut state = HIGHCONTRASTW {
        cbSize: size,
        ..Default::default()
    };
    // SAFETY: `state` is a live HIGHCONTRASTW whose `cbSize` and the `uiParam` both give its size,
    // as SPI_GETHIGHCONTRAST asks. The call only fills it; the scheme name it may point to belongs
    // to the system and is not read.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            Some((&raw mut state).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && state.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Posts `HostSignal::SystemThemeChanged` for every settings change the window is told of. Windows
/// sends `WM_SETTINGCHANGE` straight to the window procedure, so winit's message hook, which sees
/// only posted messages, would miss it. Call it on the window's own thread.
pub fn watch(window: &impl HasWindowHandle, sink: EventSink) -> Result<(), SettingsWatchError> {
    let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
        return Err(SettingsWatchError::UnsupportedHandle);
    };
    watch_hwnd(HWND(handle.hwnd.get() as *mut c_void), sink)
}

fn watch_hwnd(hwnd: HWND, sink: EventSink) -> Result<(), SettingsWatchError> {
    let sink = Box::into_raw(Box::new(sink));
    // SAFETY: `hwnd` is a live window of this thread. `settings_procedure` has the SUBCLASSPROC
    // signature and owns `sink` from here until the window's WM_NCDESTROY.
    let installed =
        unsafe { SetWindowSubclass(hwnd, Some(settings_procedure), SUBCLASS_ID, sink as usize) };
    if installed.as_bool() {
        return Ok(());
    }
    // SAFETY: the subclass was not installed, so nothing else holds the box made above.
    drop(unsafe { Box::from_raw(sink) });
    Err(SettingsWatchError::Refused)
}

/// The signal is posted, so the shell handles it after winit has handled this message.
unsafe extern "system" fn settings_procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    sink: usize,
) -> LRESULT {
    let sink = sink as *mut EventSink;
    match message {
        WM_SETTINGCHANGE => {
            // SAFETY: `watch_hwnd` passed this box, and only WM_NCDESTROY, the window's last
            // message, frees it. The borrow ends before the message goes on.
            unsafe { &*sink }.post(DesktopEvent::Host(HostSignal::SystemThemeChanged));
        }
        WM_NCDESTROY => {
            // SAFETY: this removes the subclass `watch_hwnd` installed, on the window's thread, so
            // no later message reaches the box freed next.
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(settings_procedure), SUBCLASS_ID) };
            // SAFETY: the box came from `Box::into_raw` in `watch_hwnd` and is freed only here.
            drop(unsafe { Box::from_raw(sink) });
        }
        _ => {}
    }
    // SAFETY: the arguments are the ones this procedure was called with; winit's procedure gets
    // every message, unchanged.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WM_NULL, WS_POPUP,
    };
    use windows::core::w;

    use super::*;

    const fn gray(level: u8) -> Color {
        Color {
            A: 255,
            R: level,
            G: level,
            B: level,
        }
    }

    #[test]
    fn a_light_foreground_means_dark_apps() {
        assert_eq!(app_theme(false, Some(gray(255))), Some(Theme::Dark));
        assert_eq!(app_theme(false, Some(gray(0))), Some(Theme::Light));
        // The documented test is strict: the middle itself is not light.
        assert_eq!(app_theme(false, Some(gray(128))), Some(Theme::Light));
        assert_eq!(app_theme(false, Some(gray(129))), Some(Theme::Dark));
    }

    #[test]
    fn high_contrast_is_light_whatever_the_app_mode() {
        assert_eq!(app_theme(true, Some(gray(255))), Some(Theme::Light));
        assert_eq!(app_theme(true, Some(gray(0))), Some(Theme::Light));
        assert_eq!(app_theme(true, None), Some(Theme::Light));
    }

    #[test]
    fn an_unread_colour_leaves_the_theme_to_the_window() {
        assert_eq!(app_theme(false, None), None);
    }

    /// Whatever this machine is set to, the documented call answers.
    #[test]
    fn this_desktop_names_its_theme() {
        assert!(read().is_some());
    }

    /// A sent settings change is posted once, other messages are not, and the window's end lets go
    /// of the sink.
    #[test]
    fn a_sent_settings_change_reaches_the_sink_until_the_window_ends() {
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

        // SAFETY: a live window of this thread, and messages that carry no pointer.
        unsafe {
            SendMessageW(hwnd, WM_NULL, None, None);
            SendMessageW(hwnd, WM_SETTINGCHANGE, None, None);
        }
        assert_eq!(received.try_recv(), Ok(HostSignal::SystemThemeChanged));
        assert_eq!(received.try_recv(), Err(mpsc::TryRecvError::Empty));

        // SAFETY: created above on this thread and not destroyed yet.
        unsafe { DestroyWindow(hwnd) }.unwrap();
        assert_eq!(received.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
