//! Portable key names used in `keys` actions and macros. The engine maps them to
//! platform key codes.

const NAMED: &[&str] = &[
    "Ctrl",
    "LCtrl",
    "RCtrl",
    "Shift",
    "LShift",
    "RShift",
    "Alt",
    "LAlt",
    "RAlt",
    "Win",
    "LWin",
    "RWin",
    "Enter",
    "Esc",
    "Tab",
    "Space",
    "Backspace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Left",
    "Right",
    "Up",
    "Down",
    "CapsLock",
    "NumLock",
    "ScrollLock",
    "PrintScreen",
    "Pause",
    "Menu",
    "Minus",
    "Equals",
    "LeftBracket",
    "RightBracket",
    "Backslash",
    "Semicolon",
    "Quote",
    "Comma",
    "Period",
    "Slash",
    "Backquote",
    "NumAdd",
    "NumSubtract",
    "NumMultiply",
    "NumDivide",
    "NumDecimal",
    "NumEnter",
    "BrowserBack",
    "BrowserForward",
    "BrowserRefresh",
    "BrowserHome",
    "VolumeUp",
    "VolumeDown",
    "VolumeMute",
    "MediaPlayPause",
    "MediaStop",
    "MediaNext",
    "MediaPrev",
];

/// True if `name` is a key this app understands.
pub fn is_valid_key(name: &str) -> bool {
    if NAMED.contains(&name) {
        return true;
    }
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return c.is_ascii_uppercase() || c.is_ascii_digit();
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n) && !name[1..].starts_with('0');
    }
    if let Some(n) = name.strip_prefix("Num") {
        return n.len() == 1 && n.chars().all(|c| c.is_ascii_digit());
    }
    false
}

/// Every named key (letters/digits/F-keys excluded), for UIs.
pub fn named_keys() -> &'static [&'static str] {
    NAMED
}
