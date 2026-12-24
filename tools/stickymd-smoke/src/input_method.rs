//! What identifies a Windows input method, and the form evidence records it in. It says nothing of
//! which ones a measurement accepts.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use std::fmt;

use crate::release::json::{self, Value};

/// Laid out as the Windows `GUID`, so the native adapter passes it as it is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

impl Guid {
    /// From its 32 hexadecimal digits in the order they are written.
    pub(crate) const fn from_u128(digits: u128) -> Self {
        Self {
            data1: (digits >> 96) as u32,
            data2: (digits >> 80) as u16,
            data3: (digits >> 64) as u16,
            data4: (digits as u64).to_be_bytes(),
        }
    }
}

/// Upper case, without braces.
impl fmt::Display for Guid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let last = u64::from_be_bytes(self.data4);
        write!(
            formatter,
            "{:08X}-{:04X}-{:04X}-{:04X}-{:012X}",
            self.data1,
            self.data2,
            self.data3,
            last >> 48,
            last & 0xffff_ffff_ffff
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TextService {
    pub(crate) language: u16,
    pub(crate) class: Guid,
    pub(crate) profile: Guid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InputMethod {
    /// A plain keyboard layout: the language in the low word, and in the high word what tells the
    /// layouts of one language apart.
    KeyboardLayout {
        layout: u32,
    },
    TextService(TextService),
}

/// One reading of the session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ActiveInputMethod {
    pub(crate) method: InputMethod,
    /// Windows keeps one input method per app window, so `method` is that of the thread that read
    /// it and says nothing of another process.
    pub(crate) per_window: bool,
}

pub(crate) const UK_KEYBOARD: InputMethod = InputMethod::KeyboardLayout {
    layout: 0x0809_0809,
};
pub(crate) const US_KEYBOARD: InputMethod = InputMethod::KeyboardLayout {
    layout: 0x0409_0409,
};
pub(crate) const MICROSOFT_PINYIN: TextService = TextService {
    language: 0x0804,
    class: Guid::from_u128(0x81D4_E9C9_1D3B_41BC_9E6C_4B40_BF79_E35E),
    profile: Guid::from_u128(0xFA55_0B04_5AD7_411F_A5AC_CA03_8EC5_15D7),
};
pub(crate) const WETYPE: TextService = TextService {
    language: 0x0804,
    class: Guid::from_u128(0x8659_8FB9_66A2_463E_B9C2_AEB9_06D4_77AD),
    profile: Guid::from_u128(0x607F_DF85_FCC8_4DBD_A365_4129_6F98_0C9C),
};
const NAMES: [(InputMethod, &str); 4] = [
    (UK_KEYBOARD, "UK keyboard"),
    (US_KEYBOARD, "US keyboard"),
    (
        InputMethod::TextService(MICROSOFT_PINYIN),
        "Microsoft Pinyin",
    ),
    (InputMethod::TextService(WETYPE), "WeType"),
];

impl ActiveInputMethod {
    /// Identifiers, and a name only from the table above, so neither a path nor anything else the
    /// host calls it is written.
    pub(crate) fn json(&self) -> String {
        let name = NAMES
            .iter()
            .find(|(known, _)| *known == self.method)
            .map_or_else(|| "null".to_owned(), |(_, name)| format!("\"{name}\""));
        let per_window = self.per_window;
        match self.method {
            InputMethod::KeyboardLayout { layout } => format!(
                "{{\"kind\":\"keyboard-layout\",\"language\":\"{:04X}\",\"layout\":\"{layout:08X}\",\"class\":null,\"profile\":null,\"name\":{name},\"per_window\":{per_window}}}",
                layout & 0xffff
            ),
            InputMethod::TextService(TextService {
                language,
                class,
                profile,
            }) => format!(
                "{{\"kind\":\"text-service\",\"language\":\"{language:04X}\",\"layout\":null,\"class\":\"{class}\",\"profile\":\"{profile}\",\"name\":{name},\"per_window\":{per_window}}}"
            ),
        }
    }

    /// Reads exactly what [`ActiveInputMethod::json`] writes, the name included: whatever the lenient
    /// steps let through does not write back the same.
    pub(crate) fn parse(value: &Value) -> Result<Self, String> {
        let hex = |name: &str| {
            u128::from_str_radix(&value.field(name)?.string()?.replace('-', ""), 16)
                .map_err(|_| format!("invalid input method {name}"))
        };
        let method = match value.field("kind")?.string()? {
            "keyboard-layout" => InputMethod::KeyboardLayout {
                layout: hex("layout")? as u32,
            },
            "text-service" => InputMethod::TextService(TextService {
                language: hex("language")? as u16,
                class: Guid::from_u128(hex("class")?),
                profile: Guid::from_u128(hex("profile")?),
            }),
            _ => return Err("unknown kind of input method".into()),
        };
        let read = Self {
            method,
            per_window: *value.field("per_window")? == Value::Bool(true),
        };
        if json::parse(&read.json())? != *value {
            return Err("inconsistent input method".into());
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINYIN: ActiveInputMethod = for_session(InputMethod::TextService(MICROSOFT_PINYIN));

    const fn for_session(method: InputMethod) -> ActiveInputMethod {
        ActiveInputMethod {
            method,
            per_window: false,
        }
    }

    #[test]
    fn a_guid_has_the_native_fields_and_its_written_form() {
        assert_eq!(size_of::<Guid>(), 16);
        assert_eq!(
            WETYPE.class,
            Guid {
                data1: 0x8659_8FB9,
                data2: 0x66A2,
                data3: 0x463E,
                data4: [0xB9, 0xC2, 0xAE, 0xB9, 0x06, 0xD4, 0x77, 0xAD],
            }
        );
        for (guid, written) in [
            (WETYPE.class, "86598FB9-66A2-463E-B9C2-AEB906D477AD"),
            (WETYPE.profile, "607FDF85-FCC8-4DBD-A365-41296F980C9C"),
            (Guid::from_u128(1), "00000000-0000-0000-0000-000000000001"),
        ] {
            assert_eq!(guid.to_string(), written);
        }
    }

    #[test]
    fn the_receipt_form_is_the_one_the_plan_shows() {
        assert_eq!(
            PINYIN.json(),
            r#"{"kind":"text-service","language":"0804","layout":null,"class":"81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E","profile":"FA550B04-5AD7-411F-A5AC-CA038EC515D7","name":"Microsoft Pinyin","per_window":false}"#
        );
        assert_eq!(
            ActiveInputMethod {
                method: InputMethod::KeyboardLayout {
                    layout: 0xF001_0409
                },
                per_window: true,
            }
            .json(),
            r#"{"kind":"keyboard-layout","language":"0409","layout":"F0010409","class":null,"profile":null,"name":null,"per_window":true}"#
        );
    }

    #[test]
    fn every_input_method_reads_back() {
        let unknown = TextService {
            profile: WETYPE.profile,
            ..MICROSOFT_PINYIN
        };
        for method in [
            UK_KEYBOARD,
            US_KEYBOARD,
            InputMethod::TextService(MICROSOFT_PINYIN),
            InputMethod::TextService(WETYPE),
            InputMethod::TextService(unknown),
            InputMethod::KeyboardLayout {
                layout: 0xF001_0409,
            },
        ] {
            for per_window in [false, true] {
                let active = ActiveInputMethod { method, per_window };
                let value = json::parse(&active.json()).unwrap();
                assert_eq!(ActiveInputMethod::parse(&value).unwrap(), active);
            }
        }
    }

    #[test]
    fn an_altered_record_is_refused() {
        let pinyin = PINYIN.json();
        let keyboard = for_session(US_KEYBOARD).json();
        for (record, from, to) in [
            (&pinyin, "\"Microsoft Pinyin\"", "null"),
            (&pinyin, "Microsoft Pinyin", "WeType"),
            (&pinyin, "81D4E9C9", "81d4e9c9"),
            (&pinyin, "81D4E9C9-", "81D4E9C9"),
            (&pinyin, "81D4E9C9", "181D4E9C9"),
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
            (&keyboard, ",\"per_window\":false", ""),
            (&keyboard, "\"per_window\":false", "\"per_window\":null"),
            (
                &keyboard,
                "\"per_window\":false",
                "\"per_window\":\"false\"",
            ),
        ] {
            let altered = record.replace(from, to);
            assert_ne!(&altered, record, "{from}");
            let value = json::parse(&altered).unwrap();
            assert!(ActiveInputMethod::parse(&value).is_err(), "{altered}");
        }
    }
}
