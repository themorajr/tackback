//! Reads and writes shortcuts such as `Ctrl+Alt+Shift+P`.

use std::fmt;
use std::str::FromStr;

/// Values of `MOD_ALT` and friends, as `RegisterHotKey` wants them.
pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

const MODIFIERS: [(u32, &str); 4] = [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")];

/// Keys that are neither a letter, a digit nor F1 to F24, by virtual-key code.
const NAMED_KEYS: [(u32, &str); 13] = [
    (0x20, "Space"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x13, "Pause"),
    (0x91, "ScrollLock"),
];

const F1: u32 = 0x70;
const F24: u32 = 0x87;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

impl Hotkey {
    /// `None` when the key cannot be used, or would block normal typing because
    /// it has no modifier besides Shift.
    pub fn new(modifiers: u32, key: u32) -> Option<Self> {
        let function_key = (F1..=F24).contains(&key);
        let usable = key_name(key).is_some() && (function_key || modifiers & !SHIFT != 0);
        usable.then_some(Self { modifiers, key })
    }
}

fn key_name(key: u32) -> Option<String> {
    match key {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key).map(String::from),
        F1..=F24 => Some(format!("F{}", key - F1 + 1)),
        _ => NAMED_KEYS
            .iter()
            .find(|(code, _)| *code == key)
            .map(|(_, name)| (*name).into()),
    }
}

fn key_code(name: &str) -> Option<u32> {
    (0x13..=0x91).find(|&key| key_name(key).is_some_and(|n| n.eq_ignore_ascii_case(name)))
}

impl FromStr for Hotkey {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let key_part = parts.pop().unwrap_or_default();
        let mut modifiers = 0;
        for part in parts {
            modifiers |= MODIFIERS
                .iter()
                .find(|(_, name)| name.eq_ignore_ascii_case(part))
                .map(|(flag, _)| flag)
                .ok_or_else(|| format!("unknown key {part:?} in the shortcut {text:?}"))?;
        }
        let key = key_code(key_part)
            .ok_or_else(|| format!("unknown key {key_part:?} in the shortcut {text:?}"))?;
        Self::new(modifiers, key)
            .ok_or_else(|| format!("the shortcut {text:?} needs Ctrl, Alt or Win"))
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, name) in MODIFIERS {
            if self.modifiers & flag != 0 {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&key_name(self.key).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for text in ["Ctrl+Alt+Shift+P", "Win+F12", "F5", "Ctrl+PageUp", "Alt+0"] {
            assert_eq!(text.parse::<Hotkey>().unwrap().to_string(), text);
        }
        let loose: Hotkey = " shift + ctrl+p".parse().unwrap();
        assert_eq!(loose.to_string(), "Ctrl+Shift+P");
        assert_eq!(
            loose,
            Hotkey {
                modifiers: CTRL | SHIFT,
                key: 0x50
            }
        );
    }

    #[test]
    fn rejects_what_would_break_typing() {
        for text in [
            "P",
            "Shift+P",
            "",
            "Ctrl+",
            "Ctrl+Alt",
            "Hyper+P",
            "Ctrl+Escape",
        ] {
            assert!(text.parse::<Hotkey>().is_err(), "{text}");
        }
    }
}
