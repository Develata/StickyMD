//! The input methods a formal resource measurement accepts. The current one is loaded into the
//! process that takes text, so its memory is part of what is measured.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use crate::input_method::{
    ActiveInputMethod, InputMethod, MICROSOFT_PINYIN, UK_KEYBOARD, US_KEYBOARD,
};
use crate::release::json::Value;

/// USER 2026-12-24. The UK keyboard and Microsoft Pinyin measured alike; the US keyboard has not
/// been measured.
const ACCEPTED: [InputMethod; 3] = [
    UK_KEYBOARD,
    US_KEYBOARD,
    InputMethod::TextService(MICROSOFT_PINYIN),
];

/// The input method of a complete resource result, which must say it.
pub(crate) fn of_result(result: &Value) -> Result<ActiveInputMethod, String> {
    ActiveInputMethod::parse(
        result
            .field("input_method")
            .map_err(|_| "the resource result does not record its input method")?,
    )
}

/// Why a formal measurement may not start under `current`, if it may not.
pub(crate) fn refusal(current: ActiveInputMethod) -> Option<String> {
    // First, because it leaves the input method unknown.
    if let Some(caveat) = caveat(current) {
        return Some(format!(
            "ENVIRONMENT_BLOCKED: {caveat} A formal resource measurement needs that setting off. Turn it off and run the command again; this tool never changes it."
        ));
    }
    (!ACCEPTED.contains(&current.method)).then(|| {
        format!(
            "ENVIRONMENT_BLOCKED: a formal resource measurement needs the UK or US keyboard or Microsoft Pinyin as the current input method, and it is {}. Switch it and run the command again; this tool never switches it.",
            current.json()
        )
    })
}

/// Why `current` may not be what the product uses, if so.
pub(crate) fn caveat(current: ActiveInputMethod) -> Option<&'static str> {
    current.per_window.then_some(
        "Windows is set to use a different input method for each app window, so the input method read here is not reliably the product's.",
    )
}

#[cfg(test)]
mod tests {
    use super::super::{GROUPS, ResourceModule, diagnostic, tests, validate_receipt};
    use super::*;
    use crate::input_method::{TextService, WETYPE};
    use crate::release::json;

    const CASES: [(InputMethod, bool); 8] = [
        (UK_KEYBOARD, true),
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

    const fn active(method: InputMethod, per_window: bool) -> ActiveInputMethod {
        ActiveInputMethod { method, per_window }
    }

    #[test]
    fn only_the_listed_input_methods_are_accepted() {
        for (method, accepted) in CASES {
            let current = active(method, false);
            assert_eq!(refusal(current).is_none(), accepted, "{method:?}");
            assert_eq!(caveat(current), None);
        }
        let blocked = refusal(active(InputMethod::TextService(WETYPE), false)).unwrap();
        assert!(blocked.starts_with("ENVIRONMENT_BLOCKED") && blocked.contains("WeType"));
    }

    #[test]
    fn an_input_method_for_each_window_is_refused_whatever_was_read() {
        for (method, _) in CASES {
            let current = active(method, true);
            let blocked = refusal(current).unwrap();
            assert!(blocked.starts_with("ENVIRONMENT_BLOCKED"));
            assert!(blocked.contains(caveat(current).unwrap()));
            assert!(blocked.contains("Turn it off"));
        }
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
            for (method, accepted) in CASES {
                for per_window in [false, true] {
                    result.input_method = Some(active(method, per_window));
                    assert_eq!(
                        receipt(&result).is_ok(),
                        accepted && !per_window,
                        "{group:?}"
                    );
                    if matches!(group, ResourceModule::Window | ResourceModule::Zoom) {
                        cached(&result).unwrap();
                    }
                }
            }
            result.input_method = None;
            assert!(!tests::document(group, &result).contains("input_method"));
            assert!(receipt(&result).unwrap_err().contains("input method"));
            assert!(cached(&result).is_err());
        }
    }
}
