//! The keys and mouse buttons a key map can use, by name.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A key or mouse button, as a Windows virtual-key code. Left and right Shift, Ctrl and Alt
/// count as one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Key(u16);

impl Key {
    pub const MOUSE_LEFT: Key = Key(0x01);
    pub const MOUSE_RIGHT: Key = Key(0x02);
    pub const MOUSE_MIDDLE: Key = Key(0x04);
    pub const MOUSE_4: Key = Key(0x05);
    pub const MOUSE_5: Key = Key(0x06);
    pub const SHIFT: Key = Key(0x10);
    pub const CTRL: Key = Key(0x11);
    pub const DELETE: Key = Key(0x2e);
    pub const F7: Key = Key(0x76);
    pub const F8: Key = Key(0x77);
    pub const F9: Key = Key(0x78);
    pub const F10: Key = Key(0x79);
    pub const F12: Key = Key(0x7b);
}

/// Every name except the letters and digits, whose codes are their ASCII values.
const NAMES: [(u16, &str); 55] = [
    (0x01, "MouseLeft"),
    (0x02, "MouseRight"),
    (0x04, "MouseMiddle"),
    (0x05, "Mouse4"),
    (0x06, "Mouse5"),
    (0x08, "Backspace"),
    (0x09, "Tab"),
    (0x0d, "Enter"),
    (0x10, "Shift"),
    (0x11, "Ctrl"),
    (0x12, "Alt"),
    (0x14, "CapsLock"),
    (0x1b, "Esc"),
    (0x20, "Space"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2d, "Insert"),
    (0x2e, "Delete"),
    (0x60, "Num0"),
    (0x61, "Num1"),
    (0x62, "Num2"),
    (0x63, "Num3"),
    (0x64, "Num4"),
    (0x65, "Num5"),
    (0x66, "Num6"),
    (0x67, "Num7"),
    (0x68, "Num8"),
    (0x69, "Num9"),
    (0x70, "F1"),
    (0x71, "F2"),
    (0x72, "F3"),
    (0x73, "F4"),
    (0x74, "F5"),
    (0x75, "F6"),
    (0x76, "F7"),
    (0x77, "F8"),
    (0x78, "F9"),
    (0x79, "F10"),
    (0x7a, "F11"),
    (0x7b, "F12"),
    (0xba, ";"),
    (0xbb, "="),
    (0xbc, ","),
    (0xbd, "-"),
    (0xbe, "."),
    (0xbf, "/"),
    (0xc0, "`"),
    (0xdb, "["),
    (0xdd, "]"),
];

impl Key {
    /// The key for a Windows virtual-key code, or `None` for one that can't be mapped.
    pub fn from_code(code: u16) -> Option<Self> {
        let code = match code {
            0xa0 | 0xa1 => 0x10,
            0xa2 | 0xa3 => 0x11,
            0xa4 | 0xa5 => 0x12,
            other => other,
        };
        let plain = matches!(code, 0x30..=0x39 | 0x41..=0x5a);
        (plain || NAMES.iter().any(|(known, _)| *known == code)).then_some(Self(code))
    }

    /// The key with a name such as `W`, `Space` or `MouseLeft`. Case doesn't matter.
    pub fn from_name(name: &str) -> Option<Self> {
        if let [letter] = name.as_bytes()
            && letter.is_ascii_alphanumeric()
        {
            return Some(Self(u16::from(letter.to_ascii_uppercase())));
        }
        NAMES
            .iter()
            .find(|(_, known)| known.eq_ignore_ascii_case(name))
            .map(|(code, _)| Self(*code))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match NAMES.iter().find(|(code, _)| *code == self.0) {
            Some((_, name)) => f.write_str(name),
            None => write!(f, "{}", self.0 as u8 as char),
        }
    }
}

impl TryFrom<String> for Key {
    type Error = String;
    fn try_from(name: String) -> Result<Self, String> {
        Self::from_name(&name).ok_or_else(|| format!("there is no key named {name:?}"))
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        key.to_string()
    }
}

/// The Linux key code for a Windows scan code. The two agree on the main block of the
/// keyboard, and the extended keys need a table.
pub fn linux_code(scan: u32, extended: bool) -> Option<i32> {
    if !extended {
        return (1..=88).contains(&scan).then_some(scan as i32);
    }
    Some(match scan {
        0x1c => 96,
        0x1d => 97,
        0x35 => 98,
        0x38 => 100,
        0x47 => 102,
        0x48 => 103,
        0x49 => 104,
        0x4b => 105,
        0x4d => 106,
        0x4f => 107,
        0x50 => 108,
        0x51 => 109,
        0x52 => 110,
        0x53 => 111,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_name_that_leads_back_to_it() {
        for code in 0..=0xff {
            if let Some(key) = Key::from_code(code) {
                assert_eq!(Key::from_name(&key.to_string()), Some(key));
            }
        }
        assert_eq!(Key::from_name("space"), Key::from_code(0x20));
        assert_eq!(Key::from_code(0xa1), Some(Key::SHIFT));
        assert_eq!(Key::from_name("nope"), None);
    }

    #[test]
    fn scan_codes_become_linux_codes() {
        assert_eq!(linux_code(0x1e, false), Some(30));
        assert_eq!(linux_code(0x48, true), Some(103));
        assert_eq!(linux_code(0x5b, true), None);
    }
}
