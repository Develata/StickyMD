//! The input methods a formal resource measurement accepts. The current one is loaded into the
//! process that takes text, so its memory is part of what is measured.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use crate::input_method::{InputMethod, MICROSOFT_PINYIN, US_KEYBOARD};
use crate::release::json::Value;

/// Measured, and light enough (USER 2026-12-24).
const ACCEPTED: [InputMethod; 2] = [US_KEYBOARD, InputMethod::TextService(MICROSOFT_PINYIN)];

/// The input method of a complete resource result, which must say it.
pub(crate) fn of_result(result: &Value) -> Result<InputMethod, String> {
    InputMethod::parse(
        result
            .field("input_method")
            .map_err(|_| "the resource result does not record its input method")?,
    )
}

/// Why a formal measurement may not start under `current`, if it may not.
pub(crate) fn refusal(current: InputMethod) -> Option<String> {
    (!ACCEPTED.contains(&current)).then(|| {
        format!(
            "ENVIRONMENT_BLOCKED: a formal resource measurement needs the US keyboard or Microsoft Pinyin as the current input method, and it is {}. Switch it and run the command again; this tool never switches it.",
            current.json()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::super::{GROUPS, ResourceModule, diagnostic, tests, validate_receipt};
    use super::*;
    use crate::input_method::{TextService, WETYPE};
    use crate::release::json;

    const CASES: [(InputMethod, bool); 7] = [
        (US_KEYBOARD, true),
        (InputMethod::TextService(MICROSOFT_PINYIN), true),
        (InputMethod::TextService(WETYPE), false),
        // Another layout of the same language, and another language.
        (
            InputMethod::KeyboardLayout {
                layout: 0xF001_0409,
            },
            false,
        ),
        (
            InputMethod::KeyboardLayout {
                layout: 0x0804_0804,
            },
            false,
        ),
        (
            InputMethod::TextService(TextService {
                profile: WETYPE.profile,
                ..MICROSOFT_PINYIN
            }),
            false,
        ),
        (
            InputMethod::TextService(TextService {
                language: 0x0404,
                ..MICROSOFT_PINYIN
            }),
            false,
        ),
    ];

    #[test]
    fn only_the_two_measured_input_methods_are_accepted() {
        for (input_method, accepted) in CASES {
            assert_eq!(
                refusal(input_method).is_none(),
                accepted,
                "{input_method:?}"
            );
        }
        let blocked = refusal(InputMethod::TextService(WETYPE)).unwrap();
        assert!(blocked.starts_with("ENVIRONMENT_BLOCKED") && blocked.contains("WeType"));
    }

    /// A formal receipt needs an accepted input method; a cached diagnostic only a recorded one.
    #[test]
    fn a_receipt_needs_an_accepted_input_method_and_a_diagnostic_a_recorded_one() {
        for group in GROUPS {
            let mut result = tests::valid_resource_result(group);
            let receipt = |result: &_| validate_receipt(&tests::document(group, result), group);
            let cached = |result: &crate::evidence::EvidenceResult| {
                let document = json::parse(&tests::document(group, result)).unwrap();
                diagnostic::Unit::Group(group)
                    .validate(&document.field("results").unwrap().array().unwrap()[0])
            };
            for (input_method, accepted) in CASES {
                result.input_method = Some(input_method);
                assert_eq!(receipt(&result).is_ok(), accepted, "{group:?}");
                if matches!(group, ResourceModule::Window | ResourceModule::Zoom) {
                    cached(&result).unwrap();
                }
            }
            result.input_method = None;
            assert!(!tests::document(group, &result).contains("input_method"));
            assert!(receipt(&result).unwrap_err().contains("input method"));
            assert!(cached(&result).is_err());
        }
    }
}
