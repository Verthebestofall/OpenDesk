//! Maps W3C `KeyboardEvent.code` values (physical key positions) to the host's native
//! key codes. Physical codes keep shortcuts and layouts right: the host's own keyboard
//! layout decides which character a key produces, exactly as with a local keyboard.

/// How to press a key on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinKey {
    /// PC scan code (set 1), sent with KEYEVENTF_SCANCODE.
    Scan(u16),
    /// Virtual-key code for extended keys (arrows, navigation, right-hand modifiers).
    Vk(u32),
}

pub struct KeyCode {
    pub windows: WinKey,
    /// Linux evdev code; X11 keycodes are this plus 8.
    pub evdev: u16,
}

use WinKey::{Scan as S, Vk as V};

#[rustfmt::skip]
static KEYS: &[(&str, WinKey, u16)] = &[
    ("Escape", S(0x01), 1), ("Digit1", S(0x02), 2), ("Digit2", S(0x03), 3), ("Digit3", S(0x04), 4),
    ("Digit4", S(0x05), 5), ("Digit5", S(0x06), 6), ("Digit6", S(0x07), 7), ("Digit7", S(0x08), 8),
    ("Digit8", S(0x09), 9), ("Digit9", S(0x0A), 10), ("Digit0", S(0x0B), 11), ("Minus", S(0x0C), 12),
    ("Equal", S(0x0D), 13), ("Backspace", S(0x0E), 14), ("Tab", S(0x0F), 15), ("KeyQ", S(0x10), 16),
    ("KeyW", S(0x11), 17), ("KeyE", S(0x12), 18), ("KeyR", S(0x13), 19), ("KeyT", S(0x14), 20),
    ("KeyY", S(0x15), 21), ("KeyU", S(0x16), 22), ("KeyI", S(0x17), 23), ("KeyO", S(0x18), 24),
    ("KeyP", S(0x19), 25), ("BracketLeft", S(0x1A), 26), ("BracketRight", S(0x1B), 27),
    ("Enter", S(0x1C), 28), ("ControlLeft", S(0x1D), 29), ("KeyA", S(0x1E), 30), ("KeyS", S(0x1F), 31),
    ("KeyD", S(0x20), 32), ("KeyF", S(0x21), 33), ("KeyG", S(0x22), 34), ("KeyH", S(0x23), 35),
    ("KeyJ", S(0x24), 36), ("KeyK", S(0x25), 37), ("KeyL", S(0x26), 38), ("Semicolon", S(0x27), 39),
    ("Quote", S(0x28), 40), ("Backquote", S(0x29), 41), ("ShiftLeft", S(0x2A), 42),
    ("Backslash", S(0x2B), 43), ("KeyZ", S(0x2C), 44), ("KeyX", S(0x2D), 45), ("KeyC", S(0x2E), 46),
    ("KeyV", S(0x2F), 47), ("KeyB", S(0x30), 48), ("KeyN", S(0x31), 49), ("KeyM", S(0x32), 50),
    ("Comma", S(0x33), 51), ("Period", S(0x34), 52), ("Slash", S(0x35), 53), ("ShiftRight", S(0x36), 54),
    ("NumpadMultiply", S(0x37), 55), ("AltLeft", S(0x38), 56), ("Space", S(0x39), 57),
    ("CapsLock", S(0x3A), 58), ("F1", S(0x3B), 59), ("F2", S(0x3C), 60), ("F3", S(0x3D), 61),
    ("F4", S(0x3E), 62), ("F5", S(0x3F), 63), ("F6", S(0x40), 64), ("F7", S(0x41), 65),
    ("F8", S(0x42), 66), ("F9", S(0x43), 67), ("F10", S(0x44), 68), ("NumLock", V(0x90), 69),
    ("ScrollLock", S(0x46), 70), ("Numpad7", S(0x47), 71), ("Numpad8", S(0x48), 72),
    ("Numpad9", S(0x49), 73), ("NumpadSubtract", S(0x4A), 74), ("Numpad4", S(0x4B), 75),
    ("Numpad5", S(0x4C), 76), ("Numpad6", S(0x4D), 77), ("NumpadAdd", S(0x4E), 78),
    ("Numpad1", S(0x4F), 79), ("Numpad2", S(0x50), 80), ("Numpad3", S(0x51), 81),
    ("Numpad0", S(0x52), 82), ("NumpadDecimal", S(0x53), 83), ("IntlBackslash", S(0x56), 86),
    ("F11", S(0x57), 87), ("F12", S(0x58), 88), ("NumpadEnter", S(0x1C), 96),
    ("ControlRight", V(0xA3), 97), ("NumpadDivide", V(0x6F), 98), ("PrintScreen", V(0x2C), 99),
    ("AltRight", V(0xA5), 100), ("Home", V(0x24), 102), ("ArrowUp", V(0x26), 103),
    ("PageUp", V(0x21), 104), ("ArrowLeft", V(0x25), 105), ("ArrowRight", V(0x27), 106),
    ("End", V(0x23), 107), ("ArrowDown", V(0x28), 108), ("PageDown", V(0x22), 109),
    ("Insert", V(0x2D), 110), ("Delete", V(0x2E), 111), ("Pause", V(0x13), 119),
    ("MetaLeft", V(0x5B), 125), ("MetaRight", V(0x5C), 126), ("ContextMenu", V(0x5D), 127),
    ("F13", S(0x64), 183), ("F14", S(0x65), 184), ("F15", S(0x66), 185), ("F16", S(0x67), 186),
    ("NumpadEqual", S(0x59), 117), ("IntlRo", S(0x73), 89), ("IntlYen", S(0x7D), 124),
];

pub fn lookup(code: &str) -> Option<KeyCode> {
    KEYS.iter()
        .find(|(c, _, _)| *c == code)
        .map(|&(_, windows, evdev)| KeyCode { windows, evdev })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_keys_map() {
        let a = lookup("KeyA").unwrap();
        assert_eq!((a.windows, a.evdev), (WinKey::Scan(0x1E), 30));
        assert_eq!(lookup("ArrowLeft").unwrap().windows, WinKey::Vk(0x25));
        assert!(lookup("NotAKey").is_none());
    }

    #[test]
    fn table_has_no_duplicates() {
        let mut codes: Vec<&str> = KEYS.iter().map(|k| k.0).collect();
        codes.sort();
        let n = codes.len();
        codes.dedup();
        assert_eq!(n, codes.len());
        let mut ev: Vec<u16> = KEYS.iter().map(|k| k.2).collect();
        ev.sort();
        ev.dedup();
        assert_eq!(n, ev.len());
    }
}
