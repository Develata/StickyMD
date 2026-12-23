//! The system's app theme.
//!
//! winit 0.30.13 asks uxtheme's `ShouldAppsUseDarkMode` on `WM_SETTINGCHANGE`. On Windows 11 that
//! answer can still be the previous one when only the app mode changed
//! (<https://github.com/rust-windowing/winit/issues/4161>), so this host reads the theme itself when
//! `native_message` reports that message. The module can go once the locked winit carries the fix
//! (winit pull request 4453).
//!
//! plan_ref: docs/plan/09_windows_shell.md#theme-opacity-and-content-zoom

use std::ffi::c_void;

use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use winit::window::Theme;

/// The app theme now; `None` leaves it to winit: under high contrast, and when Windows does not say.
pub fn read() -> Option<Theme> {
    let foreground = UISettings::new()
        .and_then(|settings| settings.GetColorValue(UIColorType::Foreground))
        .inspect_err(|error| eprintln!("the system theme could not be read: {error}"))
        .ok();
    app_theme(high_contrast(), foreground)
}

/// Dark apps are the ones with a light foreground, by the weights Microsoft documents for this
/// test. Under high contrast the foreground is the contrast theme's, not the app mode's.
fn app_theme(high_contrast: bool, foreground: Option<Color>) -> Option<Theme> {
    if high_contrast {
        return None;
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

#[cfg(test)]
mod tests {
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
    fn high_contrast_leaves_the_theme_to_the_window() {
        assert_eq!(app_theme(true, Some(gray(255))), None);
        assert_eq!(app_theme(true, Some(gray(0))), None);
    }

    #[test]
    fn an_unread_colour_leaves_the_theme_to_the_window() {
        assert_eq!(app_theme(false, None), None);
    }

    /// The documented call answers here; whether the answer is right needs a real switch.
    #[test]
    fn this_desktop_names_a_theme() {
        assert!(read().is_some() || high_contrast());
    }
}
