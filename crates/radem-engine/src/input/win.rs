//! Windows input layer: SendInput injector, the low-level mouse hook, and the
//! keyboard hook that exists only while a macro is being recorded.
use super::{Injector, InputSystem, Out};
use radem_core::macros::MacroMouseButton;
use radem_core::profile::Button;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Tag on every event we inject, so our own hook ignores it (no remap loops).
pub const MAGIC: usize = 0x7879_7A21; // tag on our own SendInput events ("xyz!" in ASCII)

/// Portable key name → (virtual-key code, extended-key flag).
pub fn vk(name: &str) -> Option<(u16, bool)> {
    let one = |c: char| Some((c as u16, false));
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return one(c);
        }
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some((0x70 + n - 1, false));
        }
    }
    if let Some(d) = name.strip_prefix("Num").and_then(|n| n.parse::<u16>().ok()) {
        if d <= 9 && name.len() == 4 {
            return Some((0x60 + d, false));
        }
    }
    let (code, ext) = match name {
        "Ctrl" | "LCtrl" => (0xA2, false),
        "RCtrl" => (0xA3, true),
        "Shift" | "LShift" => (0xA0, false),
        "RShift" => (0xA1, false),
        "Alt" | "LAlt" => (0xA4, false),
        "RAlt" => (0xA5, true),
        "Win" | "LWin" => (0x5B, true),
        "RWin" => (0x5C, true),
        "Enter" => (0x0D, false),
        "Esc" => (0x1B, false),
        "Tab" => (0x09, false),
        "Space" => (0x20, false),
        "Backspace" => (0x08, false),
        "Delete" => (0x2E, true),
        "Insert" => (0x2D, true),
        "Home" => (0x24, true),
        "End" => (0x23, true),
        "PageUp" => (0x21, true),
        "PageDown" => (0x22, true),
        "Left" => (0x25, true),
        "Right" => (0x27, true),
        "Up" => (0x26, true),
        "Down" => (0x28, true),
        "CapsLock" => (0x14, false),
        "NumLock" => (0x90, true),
        "ScrollLock" => (0x91, false),
        "PrintScreen" => (0x2C, true),
        "Pause" => (0x13, false),
        "Menu" => (0x5D, true),
        "Minus" => (0xBD, false),
        "Equals" => (0xBB, false),
        "LeftBracket" => (0xDB, false),
        "RightBracket" => (0xDD, false),
        "Backslash" => (0xDC, false),
        "Semicolon" => (0xBA, false),
        "Quote" => (0xDE, false),
        "Comma" => (0xBC, false),
        "Period" => (0xBE, false),
        "Slash" => (0xBF, false),
        "Backquote" => (0xC0, false),
        "NumAdd" => (0x6B, false),
        "NumSubtract" => (0x6D, false),
        "NumMultiply" => (0x6A, false),
        "NumDivide" => (0x6F, true),
        "NumDecimal" => (0x6E, false),
        "NumEnter" => (0x0D, true),
        "BrowserBack" => (0xA6, true),
        "BrowserForward" => (0xA7, true),
        "BrowserRefresh" => (0xA8, true),
        "BrowserHome" => (0xAC, true),
        "VolumeMute" => (0xAD, true),
        "VolumeDown" => (0xAE, true),
        "VolumeUp" => (0xAF, true),
        "MediaNext" => (0xB0, true),
        "MediaPrev" => (0xB1, true),
        "MediaStop" => (0xB2, true),
        "MediaPlayPause" => (0xB3, true),
        _ => return None,
    };
    Some((code, ext))
}

/// Virtual-key code → portable name (for recording). Generic modifiers map to the plain name.
pub fn key_name(code: u16) -> Option<String> {
    match code {
        0x41..=0x5A | 0x30..=0x39 => return Some((code as u8 as char).to_string()),
        0x70..=0x87 => return Some(format!("F{}", code - 0x6F)),
        0x60..=0x69 => return Some(format!("Num{}", code - 0x60)),
        0x11 | 0xA2 => return Some("Ctrl".into()),
        0x10 | 0xA0 => return Some("Shift".into()),
        0x12 | 0xA4 => return Some("Alt".into()),
        _ => {}
    }
    radem_core::keys::named_keys()
        .iter()
        .find(|n| vk(n).map(|v| v.0) == Some(code))
        .map(|n| n.to_string())
}

fn kbd(vk_code: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk_code),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

/// Injects through `SendInput`.
#[derive(Default)]
pub struct SendInputInjector;

impl SendInputInjector {
    fn inputs(out: &Out) -> Vec<INPUT> {
        match out {
            Out::Key { key, down } => {
                let Some((code, ext)) = vk(key) else {
                    tracing::warn!("unknown key {key:?}");
                    return vec![];
                };
                let mut f = KEYBD_EVENT_FLAGS(0);
                if ext {
                    f |= KEYEVENTF_EXTENDEDKEY;
                }
                if !down {
                    f |= KEYEVENTF_KEYUP;
                }
                vec![kbd(code, 0, f)]
            }
            Out::Text(t) => t
                .encode_utf16()
                .flat_map(|u| {
                    [
                        kbd(0, u, KEYEVENTF_UNICODE),
                        kbd(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                    ]
                })
                .collect(),
            Out::Button { button, down } => {
                let (flags, data) = match (button, down) {
                    (MacroMouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
                    (MacroMouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
                    (MacroMouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
                    (MacroMouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
                    (MacroMouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                    (MacroMouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
                    (MacroMouseButton::Back, true) => (MOUSEEVENTF_XDOWN, 1),
                    (MacroMouseButton::Back, false) => (MOUSEEVENTF_XUP, 1),
                    (MacroMouseButton::Forward, true) => (MOUSEEVENTF_XDOWN, 2),
                    (MacroMouseButton::Forward, false) => (MOUSEEVENTF_XUP, 2),
                };
                vec![mouse(flags, 0, 0, data)]
            }
            Out::Wheel {
                notches,
                horizontal,
            } => {
                let f = if *horizontal {
                    MOUSEEVENTF_HWHEEL
                } else {
                    MOUSEEVENTF_WHEEL
                };
                vec![mouse(f, 0, 0, notches * 120)]
            }
            Out::MoveBy { dx, dy } => vec![mouse(MOUSEEVENTF_MOVE, *dx, *dy, 0)],
            Out::MoveTo { x, y } => unsafe {
                let (vx, vy) = (
                    GetSystemMetrics(SM_XVIRTUALSCREEN),
                    GetSystemMetrics(SM_YVIRTUALSCREEN),
                );
                let (vw, vh) = (
                    GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2),
                    GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2),
                );
                let nx = ((x - vx) as i64 * 65535 / (vw - 1) as i64) as i32;
                let ny = ((y - vy) as i64 * 65535 / (vh - 1) as i64) as i32;
                vec![mouse(
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    nx,
                    ny,
                    0,
                )]
            },
            Out::Launch { .. } | Out::Lock => vec![],
        }
    }
}

impl Injector for SendInputInjector {
    fn send(&mut self, out: &Out) {
        match out {
            Out::Lock => unsafe {
                let _ = LockWorkStation();
            },
            Out::Launch { target, args } => {
                if let Err(e) = launch_unelevated(target, args) {
                    tracing::warn!("launch {target:?} failed: {e}");
                }
            }
            other => {
                let inputs = Self::inputs(other);
                if !inputs.is_empty() {
                    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
                }
            }
        }
    }
}

fn quote(s: &str) -> String {
    if s.contains([' ', '\t', '"']) || s.is_empty() {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_string()
    }
}

/// Starts a program, folder or URL as the desktop user (not elevated, even when the
/// engine is): the new process is parented to the shell (explorer.exe).
pub fn launch_unelevated(target: &str, args: &[String]) -> windows::core::Result<()> {
    let is_program = target.to_ascii_lowercase().ends_with(".exe");
    let cmdline = if is_program {
        std::iter::once(quote(target))
            .chain(args.iter().map(|a| quote(a)))
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        format!("explorer.exe {}", quote(target))
    };
    let mut wide: Vec<u16> = cmdline.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        let shell: HANDLE = OpenProcess(PROCESS_CREATE_PROCESS, false, pid)?;
        let mut size = 0usize;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
        let mut buf = vec![0u8; size];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr() as _);
        let res = (|| {
            InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
                Some(&shell as *const HANDLE as *const _),
                std::mem::size_of::<HANDLE>(),
                None,
                None,
            )?;
            let mut si = STARTUPINFOEXW::default();
            si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
            si.lpAttributeList = list;
            let mut pi = PROCESS_INFORMATION::default();
            CreateProcessW(
                PCWSTR::null(),
                Some(PWSTR(wide.as_mut_ptr())),
                None,
                None,
                false,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                None,
                PCWSTR::null(),
                &si.StartupInfo,
                &mut pi,
            )?;
            let _ = CloseHandle(pi.hProcess);
            let _ = CloseHandle(pi.hThread);
            Ok(())
        })();
        DeleteProcThreadAttributeList(list);
        let _ = CloseHandle(shell);
        res
    }
}

// ------------------------------------------------------------------ hooks

static SYS: OnceLock<Arc<InputSystem>> = OnceLock::new();
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
const WM_APP_KB_ON: u32 = WM_APP + 1;
const WM_APP_KB_OFF: u32 = WM_APP + 2;

fn button_of(msg: u32, mouse_data: u32) -> Option<(Button, bool)> {
    let x = || {
        if (mouse_data >> 16) as u16 == 1 {
            Button::Back
        } else {
            Button::Forward
        }
    };
    Some(match msg {
        WM_LBUTTONDOWN => (Button::Left, true),
        WM_LBUTTONUP => (Button::Left, false),
        WM_RBUTTONDOWN => (Button::Right, true),
        WM_RBUTTONUP => (Button::Right, false),
        WM_MBUTTONDOWN => (Button::Middle, true),
        WM_MBUTTONUP => (Button::Middle, false),
        WM_XBUTTONDOWN => (x(), true),
        WM_XBUTTONUP => (x(), false),
        _ => return None,
    })
}

fn macro_button(b: Button) -> Option<MacroMouseButton> {
    Some(match b {
        Button::Left => MacroMouseButton::Left,
        Button::Right => MacroMouseButton::Right,
        Button::Middle => MacroMouseButton::Middle,
        Button::Back => MacroMouseButton::Back,
        Button::Forward => MacroMouseButton::Forward,
        _ => return None,
    })
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let Some(sys) = SYS.get() {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let ours = info.dwExtraInfo == MAGIC;
            let injected = info.flags & LLMHF_INJECTED != 0;
            if !ours && !injected {
                let msg = wparam.0 as u32;
                let swallow = if msg == WM_MOUSEWHEEL {
                    let delta = (info.mouseData >> 16) as u16 as i16;
                    sys.on_wheel(if delta > 0 {
                        Button::WheelUp
                    } else {
                        Button::WheelDown
                    })
                } else if let Some((b, down)) = button_of(msg, info.mouseData) {
                    if sys.is_recording() {
                        if let Some(mb) = macro_button(b) {
                            sys.record_button(mb, down, info.time as u64);
                        }
                    }
                    sys.on_button(b, down)
                } else {
                    false
                };
                if swallow {
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    thread_local! {
        static DOWN: std::cell::RefCell<std::collections::HashSet<u32>> = Default::default();
    }
    if code == HC_ACTION as i32 {
        if let Some(sys) = SYS.get() {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if info.flags.0 & LLKHF_INJECTED.0 == 0 {
                let msg = wparam.0 as u32;
                let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                // Ignore auto-repeat.
                let first = DOWN.with(|d| {
                    if down {
                        d.borrow_mut().insert(info.vkCode)
                    } else {
                        d.borrow_mut().remove(&info.vkCode)
                    }
                });
                if first {
                    if let Some(name) = key_name(info.vkCode as u16) {
                        sys.record_key(&name, down, info.time as u64);
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Starts the hook thread (WH_MOUSE_LL for the life of the process; WH_KEYBOARD_LL while recording).
pub fn start(sys: Arc<InputSystem>) -> std::io::Result<()> {
    if SYS.set(sys.clone()).is_err() {
        return Ok(());
    }
    sys.set_record_hook(|on| {
        let tid = HOOK_THREAD.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(
                    tid,
                    if on { WM_APP_KB_ON } else { WM_APP_KB_OFF },
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    });
    std::thread::Builder::new()
        .name("input-hook".into())
        .spawn(|| unsafe {
            // High priority so the hook always answers quickly.
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            let hmod: HINSTANCE = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default();
            let hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(hmod), 0) {
                Ok(h) => h,
                Err(e) => {
                    tracing::error!("mouse hook failed: {e}");
                    return;
                }
            };
            let mut msg = MSG::default();
            // Create the queue before announcing the thread id.
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
            tracing::info!("input hook installed");
            let mut kb: Option<HHOOK> = None;
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                match msg.message {
                    WM_APP_KB_ON if kb.is_none() => {
                        kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(hmod), 0)
                            .ok();
                    }
                    WM_APP_KB_OFF => {
                        if let Some(h) = kb.take() {
                            let _ = UnhookWindowsHookEx(h);
                        }
                    }
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            let _ = UnhookWindowsHookEx(hook);
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{key_name, vk};

    #[test]
    fn every_key_name_maps_and_round_trips() {
        for n in radem_core::keys::named_keys() {
            assert!(vk(n).is_some(), "{n}");
        }
        for n in ["A", "Z", "0", "9", "F1", "F24", "Num0", "Num9"] {
            let code = vk(n).unwrap().0;
            assert_eq!(key_name(code).as_deref(), Some(n));
        }
        assert_eq!(key_name(0xA2).as_deref(), Some("Ctrl"));
        assert!(vk("F25").is_none() && vk("Nope").is_none());
    }
}
