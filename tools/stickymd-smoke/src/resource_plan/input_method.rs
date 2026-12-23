//! The input method a resource group is measured under: its receipt form, and the ones a formal
//! measurement accepts. Every windowed process loads the current one, so its memory is part of
//! what is measured.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use crate::release::json::{self, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InputMethod {
    /// A plain keyboard layout: the language in the low word, and in the high word what tells the
    /// layouts of one language apart.
    KeyboardLayout { layout: u32 },
    /// A text service, by its GUIDs in upper case without braces.
    TextService {
        language: u16,
        class: String,
        profile: String,
    },
}

struct Known {
    name: &'static str,
    /// Measured, and light enough for a formal measurement (USER 2026-12-24).
    accepted: bool,
}

const US_KEYBOARD_LAYOUT: u32 = 0x0409_0409;
const US_KEYBOARD: Known = Known {
    name: "US keyboard",
    accepted: true,
};

const SIMPLIFIED_CHINESE: u16 = 0x0804;
/// Class and profile.
pub(crate) const MICROSOFT_PINYIN: [&str; 2] = [
    "81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E",
    "FA550B04-5AD7-411F-A5AC-CA038EC515D7",
];
pub(crate) const WETYPE: [&str; 2] = [
    "86598FB9-66A2-463E-B9C2-AEB906D477AD",
    "607FDF85-FCC8-4DBD-A365-41296F980C9C",
];
const SIMPLIFIED_CHINESE_SERVICES: [([&str; 2], Known); 2] = [
    (
        MICROSOFT_PINYIN,
        Known {
            name: "Microsoft Pinyin",
            accepted: true,
        },
    ),
    (
        WETYPE,
        Known {
            name: "WeType",
            accepted: false,
        },
    ),
];

impl InputMethod {
    fn known(&self) -> Option<&'static Known> {
        match self {
            Self::KeyboardLayout { layout } => {
                (*layout == US_KEYBOARD_LAYOUT).then_some(&US_KEYBOARD)
            }
            Self::TextService {
                language: SIMPLIFIED_CHINESE,
                class,
                profile,
            } => SIMPLIFIED_CHINESE_SERVICES
                .iter()
                .find(|(ids, _)| *ids == [class, profile])
                .map(|(_, known)| known),
            Self::TextService { .. } => None,
        }
    }

    /// Whether a formal measurement may run under it.
    pub(crate) fn accepted(&self) -> bool {
        self.known().is_some_and(|known| known.accepted)
    }

    /// Its receipt form: identifiers, and a name only from the table above, so neither a path nor
    /// anything else the host calls it is written.
    pub(crate) fn json(&self) -> String {
        let name = self
            .known()
            .map_or_else(|| "null".to_owned(), |known| format!("\"{}\"", known.name));
        match self {
            Self::KeyboardLayout { layout } => format!(
                "{{\"kind\":\"keyboard-layout\",\"language\":\"{:04X}\",\"layout\":\"{layout:08X}\",\"class\":null,\"profile\":null,\"name\":{name}}}",
                layout & 0xffff
            ),
            Self::TextService {
                language,
                class,
                profile,
            } => format!(
                "{{\"kind\":\"text-service\",\"language\":\"{language:04X}\",\"layout\":null,\"class\":\"{class}\",\"profile\":\"{profile}\",\"name\":{name}}}"
            ),
        }
    }

    /// Reads exactly what [`InputMethod::json`] writes, the name included.
    pub(crate) fn parse(value: &Value) -> Result<Self, String> {
        let hex = |name: &str| {
            u32::from_str_radix(value.field(name)?.string()?, 16)
                .map_err(|_| format!("invalid input method {name}"))
        };
        let guid = |name: &str| {
            let text = value.field(name)?.string()?;
            is_guid(text)
                .then(|| text.to_owned())
                .ok_or_else(|| format!("invalid input method {name}"))
        };
        let read = match value.field("kind")?.string()? {
            "keyboard-layout" => Self::KeyboardLayout {
                layout: hex("layout")?,
            },
            "text-service" => Self::TextService {
                language: u16::try_from(hex("language")?)
                    .map_err(|_| "invalid input method language")?,
                class: guid("class")?,
                profile: guid("profile")?,
            },
            _ => return Err("unknown kind of input method".into()),
        };
        if json::parse(&read.json())? != *value {
            return Err("inconsistent input method".into());
        }
        Ok(read)
    }
}

/// The input method of a complete resource result, which must say it.
pub(crate) fn of_result(result: &Value) -> Result<InputMethod, String> {
    InputMethod::parse(
        result
            .field("input_method")
            .map_err(|_| "the resource result does not record its input method")?,
    )
}

/// Why a formal measurement may not start under `current`, if it may not.
pub(crate) fn refusal(current: &InputMethod) -> Option<String> {
    (!current.accepted()).then(|| {
        format!(
            "ENVIRONMENT_BLOCKED: a formal resource measurement needs the US keyboard or Microsoft Pinyin as the current input method, and it is {}. Switch it and run the command again; this tool never switches it.",
            current.json()
        )
    })
}

fn is_guid(text: &str) -> bool {
    text.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && text
            .bytes()
            .all(|byte| matches!(byte, b'-' | b'0'..=b'9' | b'A'..=b'F'))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::{GROUPS, ResourceModule, diagnostic, tests, validate_receipt};
    use super::*;

    pub(crate) fn text_service([class, profile]: [&str; 2]) -> InputMethod {
        InputMethod::TextService {
            language: SIMPLIFIED_CHINESE,
            class: class.into(),
            profile: profile.into(),
        }
    }

    fn all() -> Vec<(InputMethod, bool)> {
        let layout = |layout| InputMethod::KeyboardLayout { layout };
        let mut unknown_profile = MICROSOFT_PINYIN;
        unknown_profile[1] = WETYPE[1];
        vec![
            (layout(0x0409_0409), true),
            (text_service(MICROSOFT_PINYIN), true),
            (text_service(WETYPE), false),
            // Another layout of the same language, and another language.
            (layout(0xF001_0409), false),
            (layout(0x0804_0804), false),
            (text_service(unknown_profile), false),
            (
                InputMethod::TextService {
                    language: 0x0404,
                    class: MICROSOFT_PINYIN[0].into(),
                    profile: MICROSOFT_PINYIN[1].into(),
                },
                false,
            ),
        ]
    }

    #[test]
    fn only_the_two_measured_input_methods_are_accepted_and_each_reads_back() {
        for (input_method, accepted) in all() {
            assert_eq!(input_method.accepted(), accepted, "{input_method:?}");
            assert_eq!(refusal(&input_method).is_none(), accepted);
            let value = json::parse(&input_method.json()).unwrap();
            assert_eq!(InputMethod::parse(&value).unwrap(), input_method);
        }
        let blocked = refusal(&text_service(WETYPE)).unwrap();
        assert!(blocked.starts_with("ENVIRONMENT_BLOCKED") && blocked.contains("WeType"));
    }

    #[test]
    fn the_receipt_form_is_the_one_the_plan_shows() {
        assert_eq!(
            text_service(MICROSOFT_PINYIN).json(),
            r#"{"kind":"text-service","language":"0804","layout":null,"class":"81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E","profile":"FA550B04-5AD7-411F-A5AC-CA038EC515D7","name":"Microsoft Pinyin"}"#
        );
        assert_eq!(
            InputMethod::KeyboardLayout {
                layout: 0xF001_0409
            }
            .json(),
            r#"{"kind":"keyboard-layout","language":"0409","layout":"F0010409","class":null,"profile":null,"name":null}"#
        );
    }

    #[test]
    fn an_altered_record_is_refused() {
        let pinyin = text_service(MICROSOFT_PINYIN).json();
        let keyboard = InputMethod::KeyboardLayout {
            layout: 0x0409_0409,
        }
        .json();
        for (record, from, to) in [
            (&pinyin, "\"Microsoft Pinyin\"", "null"),
            (&pinyin, "Microsoft Pinyin", "WeType"),
            (&pinyin, "81D4E9C9", "81d4e9c9"),
            (&pinyin, "81D4E9C9-", "81D4E9C9"),
            (&pinyin, "\"0804\"", "\"804\""),
            (&pinyin, "\"0804\"", "\"10804\""),
            (&pinyin, "\"layout\":null", "\"layout\":\"04090409\""),
            (&pinyin, "\"layout\":null,", ""),
            (&pinyin, "\"kind\"", "\"path\":\"C:/\",\"kind\""),
            (&pinyin, "text-service", "keyboard-layout"),
            (&keyboard, "\"language\":\"0409\"", "\"language\":\"0804\""),
            (&keyboard, "\"04090409\"", "\"4090409\""),
            (&keyboard, "\"04090409\"", "\"+4090409\""),
            (&keyboard, "keyboard-layout", "unknown"),
        ] {
            let altered = record.replace(from, to);
            assert_ne!(&altered, record, "{from}");
            let value = json::parse(&altered).unwrap();
            assert!(InputMethod::parse(&value).is_err(), "{altered}");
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
            for (input_method, accepted) in all() {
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
