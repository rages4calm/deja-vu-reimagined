//! The [Controls] key names (dejavu.ini names keys as SDL does: "x", "return", "right shift",
//! "kp_enter") as winit's physical key codes. Case doesn't matter, and "_" reads as a space.
use winit::keyboard::KeyCode;

pub fn key_from_name(name: &str) -> Option<KeyCode> {
    let mut n = name.trim().to_ascii_lowercase().replace('_', " ");
    if let Some(rest) = n.strip_prefix("kp ") {
        n = format!("keypad {rest}");
    }
    use KeyCode::*;
    let letters = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ,
        KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    let digits = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
    let pad_digits = [
        Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
    ];
    let f_keys = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_lowercase() {
            return Some(letters[(c - b'a') as usize]);
        }
        if c.is_ascii_digit() {
            return Some(digits[(c - b'0') as usize]);
        }
    }
    if let Some(d) = n.strip_prefix("keypad ").filter(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit()) {
        return Some(pad_digits[(d.as_bytes()[0] - b'0') as usize]);
    }
    if let Some(f) = n.strip_prefix('f').and_then(|f| f.parse::<usize>().ok()) {
        if (1..=12).contains(&f) {
            return Some(f_keys[f - 1]);
        }
    }
    Some(match n.as_str() {
        "return" | "enter" => Enter,
        "escape" => Escape,
        "backspace" => Backspace,
        "tab" => Tab,
        "space" => Space,
        "-" => Minus,
        "=" => Equal,
        "[" => BracketLeft,
        "]" => BracketRight,
        "\\" => Backslash,
        ";" => Semicolon,
        "'" => Quote,
        "`" => Backquote,
        "," => Comma,
        "." => Period,
        "/" => Slash,
        "capslock" => CapsLock,
        "printscreen" => PrintScreen,
        "scrolllock" => ScrollLock,
        "pause" => Pause,
        "insert" => Insert,
        "home" => Home,
        "pageup" => PageUp,
        "delete" => Delete,
        "end" => End,
        "pagedown" => PageDown,
        "right" => ArrowRight,
        "left" => ArrowLeft,
        "down" => ArrowDown,
        "up" => ArrowUp,
        "numlock" | "numlockclear" => NumLock,
        "keypad /" => NumpadDivide,
        "keypad *" => NumpadMultiply,
        "keypad -" => NumpadSubtract,
        "keypad +" => NumpadAdd,
        "keypad enter" => NumpadEnter,
        "keypad ." => NumpadDecimal,
        "left ctrl" => ControlLeft,
        "left shift" => ShiftLeft,
        "left alt" => AltLeft,
        "left gui" => SuperLeft,
        "right ctrl" => ControlRight,
        "right shift" => ShiftRight,
        "right alt" => AltRight,
        "right gui" => SuperRight,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_keys_all_have_codes() {
        for name in ["up", "w", "down", "s", "left", "a", "right", "d", "x", "z", "return", "kp_enter", "right shift"] {
            assert!(key_from_name(name).is_some(), "{name}");
        }
        assert_eq!(key_from_name("Keypad Enter"), Some(KeyCode::NumpadEnter));
        assert_eq!(key_from_name("F12"), Some(KeyCode::F12));
        assert_eq!(key_from_name("nonsense"), None);
    }
}
