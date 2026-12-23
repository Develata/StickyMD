//! The current input method, read without changing it.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use super::{NativeProfile, ProfileSession, TF_PROFILETYPE_INPUTPROCESSOR, active_profile};
use crate::input_method::{InputMethod, TextService};

const TF_PROFILETYPE_KEYBOARDLAYOUT: u32 = 2;

/// Reads it on a thread of its own: the caller keeps no COM apartment, and no earlier reading of
/// the same thread can stand in for the current one.
pub(crate) fn active_input_method() -> Result<InputMethod, String> {
    std::thread::spawn(|| {
        let session = ProfileSession::open()?;
        identify(&active_profile(session.manager)?)
    })
    .join()
    .map_err(|_| "reading the current input method panicked".to_owned())?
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
