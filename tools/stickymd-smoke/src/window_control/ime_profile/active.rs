//! The current input method, read without changing it.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use super::{Guid, NativeProfile, ProfileSession, TF_PROFILETYPE_INPUTPROCESSOR, active_profile};
use crate::resource_plan::input_method::InputMethod;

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
        TF_PROFILETYPE_INPUTPROCESSOR => Ok(InputMethod::TextService {
            language: profile.language,
            class: text(profile.class),
            profile: text(profile.profile),
        }),
        // A layout handle is a sign-extended 32-bit value.
        TF_PROFILETYPE_KEYBOARDLAYOUT if profile.keyboard_layout != 0 => {
            Ok(InputMethod::KeyboardLayout {
                layout: profile.keyboard_layout as u32,
            })
        }
        kind => Err(format!("unknown input profile of type {kind}")),
    }
}

fn text(guid: Guid) -> String {
    let [a, b, rest @ ..] = guid.data4;
    let rest: String = rest.iter().map(|byte| format!("{byte:02X}")).collect();
    format!(
        "{:08X}-{:04X}-{:04X}-{a:02X}{b:02X}-{rest}",
        guid.data1, guid.data2, guid.data3
    )
}

#[cfg(test)]
mod tests {
    use super::super::{MICROSOFT_PINYIN, WETYPE};
    use super::*;
    use crate::resource_plan::input_method;

    #[test]
    fn a_profile_is_identified_by_its_own_kind_of_identifier() {
        for (native, ids) in [
            (MICROSOFT_PINYIN, input_method::MICROSOFT_PINYIN),
            (WETYPE, input_method::WETYPE),
        ] {
            let profile = NativeProfile {
                profile_type: TF_PROFILETYPE_INPUTPROCESSOR,
                language: 0x0804,
                class: native.class,
                profile: native.profile,
                ..NativeProfile::default()
            };
            assert_eq!(
                identify(&profile).unwrap(),
                input_method::tests::text_service(ids)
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
