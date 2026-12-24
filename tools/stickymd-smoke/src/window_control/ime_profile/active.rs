//! The current input method, read without changing it.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use super::{NativeProfile, ProfileSession, TF_PROFILETYPE_INPUTPROCESSOR, active_profile};
use crate::input_method::{ActiveInputMethod, InputMethod, TextService};
use crate::window_control::SystemParametersInfoW;

const SPI_GETTHREADLOCALINPUTSETTINGS: u32 = 0x104E;
const TF_PROFILETYPE_KEYBOARDLAYOUT: u32 = 2;

/// Reads it on a thread of its own: the caller keeps no COM apartment, and no earlier reading of
/// the same thread can stand in for the current one.
pub(crate) fn active_input_method() -> Result<ActiveInputMethod, String> {
    let per_window = per_window_input()?;
    let method = std::thread::spawn(|| {
        let session = ProfileSession::open()?;
        identify(&active_profile(session.manager)?)
    })
    .join()
    .map_err(|_| "reading the current input method panicked".to_owned())??;
    Ok(ActiveInputMethod { method, per_window })
}

/// The Windows setting "Let me use a different input method for each app window".
fn per_window_input() -> Result<bool, String> {
    let mut thread_local = 0_i32;
    // SAFETY: this action writes one BOOL, for which `thread_local` is valid writable storage, and
    // retains no pointer.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETTHREADLOCALINPUTSETTINGS,
            0,
            (&raw mut thread_local).cast(),
            0,
        )
    };
    if read == 0 {
        return Err(format!(
            "cannot read whether each app window has its own input method: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(thread_local != 0)
}

/// The layout handle of the window's own thread, to compare with the reading above.
#[cfg(test)]
pub(crate) fn window_keyboard_layout(window: super::WindowHandle) -> Result<u32, String> {
    super::window_thread_id(window).map(|thread| super::keyboard_layout(thread) as u32)
}

fn identify(profile: &NativeProfile) -> Result<InputMethod, String> {
    match profile.profile_type {
        TF_PROFILETYPE_INPUTPROCESSOR => Ok(InputMethod::TextService(TextService {
            language: profile.language,
            class: profile.class,
            profile: profile.profile,
        })),
        // A layout handle is a sign-extended 32-bit value.
        TF_PROFILETYPE_KEYBOARDLAYOUT if profile.keyboard_layout != 0 => {
            Ok(InputMethod::KeyboardLayout {
                layout: profile.keyboard_layout as u32,
            })
        }
        kind => Err(format!("unknown input profile of type {kind}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_method::{MICROSOFT_PINYIN, WETYPE};

    #[test]
    fn a_profile_is_identified_by_its_own_kind_of_identifier() {
        for service in [MICROSOFT_PINYIN, WETYPE] {
            let profile = NativeProfile {
                profile_type: TF_PROFILETYPE_INPUTPROCESSOR,
                language: service.language,
                class: service.class,
                profile: service.profile,
                ..NativeProfile::default()
            };
            assert_eq!(
                identify(&profile).unwrap(),
                InputMethod::TextService(service)
            );
        }
        let layout = |keyboard_layout| NativeProfile {
            profile_type: TF_PROFILETYPE_KEYBOARDLAYOUT,
            keyboard_layout,
            ..NativeProfile::default()
        };
        for (handle, expected) in [
            (0x0409_0409, 0x0409_0409),
            (0xF001_0409_u32 as i32 as isize, 0xF001_0409),
        ] {
            assert_eq!(
                identify(&layout(handle)).unwrap(),
                InputMethod::KeyboardLayout { layout: expected }
            );
        }
        assert!(identify(&layout(0)).is_err());
        assert!(identify(&NativeProfile::default()).is_err());
    }
}
