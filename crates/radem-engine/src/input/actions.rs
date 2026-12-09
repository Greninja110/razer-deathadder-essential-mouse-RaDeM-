//! What each action does, expressed as output events (press part and release part).
use super::out::Out;
use radem_core::action::{MediaKey, MouseAction, ShortcutId};
use radem_core::macros::MacroMouseButton;

pub fn key(k: &str, down: bool) -> Out {
    Out::Key {
        key: k.to_string(),
        down,
    }
}

/// Press all keys in order, release in reverse.
pub fn combo_tap(keys: &[&str]) -> Vec<Out> {
    let mut v: Vec<Out> = keys.iter().map(|k| key(k, true)).collect();
    v.extend(keys.iter().rev().map(|k| key(k, false)));
    v
}

pub fn shortcut(id: ShortcutId) -> Vec<Out> {
    use ShortcutId::*;
    let keys: &[&str] = match id {
        ThisPc => {
            return vec![Out::Launch {
                target: "explorer.exe".into(),
                args: vec!["shell:MyComputerFolder".into()],
            }]
        }
        Lock => return vec![Out::Lock],
        FileExplorer => &["Win", "E"],
        TaskView => &["Win", "Tab"],
        ShowDesktop => &["Win", "D"],
        SwitchApps => &["Alt", "Tab"],
        Copy => &["Ctrl", "C"],
        Cut => &["Ctrl", "X"],
        Paste => &["Ctrl", "V"],
        Undo => &["Ctrl", "Z"],
        Redo => &["Ctrl", "Y"],
        SelectAll => &["Ctrl", "A"],
        Screenshot => &["Win", "Shift", "S"],
        Run => &["Win", "R"],
        Settings => &["Win", "I"],
        EmojiPanel => &["Win", "Period"],
        CloseWindow => &["Alt", "F4"],
    };
    combo_tap(keys)
}

pub fn media(k: MediaKey) -> Vec<Out> {
    let name = match k {
        MediaKey::PlayPause => "MediaPlayPause",
        MediaKey::Stop => "MediaStop",
        MediaKey::Next => "MediaNext",
        MediaKey::Previous => "MediaPrev",
        MediaKey::VolumeUp => "VolumeUp",
        MediaKey::VolumeDown => "VolumeDown",
        MediaKey::Mute => "VolumeMute",
    };
    combo_tap(&[name])
}

/// Mouse action: (press events, release events).
pub fn mouse(a: MouseAction) -> (Vec<Out>, Vec<Out>) {
    let held = |b: MacroMouseButton| {
        (
            vec![Out::Button {
                button: b,
                down: true,
            }],
            vec![Out::Button {
                button: b,
                down: false,
            }],
        )
    };
    let wheel = |n: i32, h: bool| {
        (
            vec![Out::Wheel {
                notches: n,
                horizontal: h,
            }],
            vec![],
        )
    };
    match a {
        MouseAction::Left => held(MacroMouseButton::Left),
        MouseAction::Right => held(MacroMouseButton::Right),
        MouseAction::Middle => held(MacroMouseButton::Middle),
        MouseAction::Back => held(MacroMouseButton::Back),
        MouseAction::Forward => held(MacroMouseButton::Forward),
        MouseAction::DoubleClick => {
            let b = MacroMouseButton::Left;
            let click = [
                Out::Button {
                    button: b,
                    down: true,
                },
                Out::Button {
                    button: b,
                    down: false,
                },
            ];
            (click.iter().chain(click.iter()).cloned().collect(), vec![])
        }
        MouseAction::ScrollUp => wheel(1, false),
        MouseAction::ScrollDown => wheel(-1, false),
        MouseAction::ScrollLeft => wheel(-1, true),
        MouseAction::ScrollRight => wheel(1, true),
    }
}
