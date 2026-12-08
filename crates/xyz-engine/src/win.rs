//! Windows watchers: device changes, sleep/resume, display power, focused app, idle time.
//! Runs a message-only window on the calling thread.
use crate::engine::Input;
use crate::runtime::EngineHandle;
use std::sync::OnceLock;
use windows::core::{w, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{RegisterPowerSettingNotification, POWERBROADCAST_SETTING};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;

/// GUID_DEVINTERFACE_HID
const HID_GUID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
const IDLE_TIMER: usize = 1;
const IDLE_POLL_MS: u32 = 5_000;
const PBT_APMRESUMEAUTOMATIC: u32 = 0x12;
const PBT_POWERSETTINGCHANGE: u32 = 0x8013;
const DBT_DEVICEARRIVAL: u32 = 0x8000;
const DBT_DEVICEREMOVECOMPLETE: u32 = 0x8004;

struct Ctx {
    handle: EngineHandle,
    rescan: Box<dyn Fn() + Send + Sync>,
}

static CTX: OnceLock<Ctx> = OnceLock::new();
/// Thread running the message loop (0 = not running).
static LOOP_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn ctx() -> &'static Ctx {
    CTX.get().expect("watchers initialised")
}

/// Name of the executable owning `hwnd`, e.g. `Code.exe`.
pub fn process_name_of_window(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let h: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_string)
    }
}

/// Executable names of processes with a visible, titled top-level window, sorted.
pub fn running_apps() -> Vec<String> {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let out = &mut *(lparam.0 as *mut Vec<String>);
        if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
            if let Some(exe) = process_name_of_window(hwnd) {
                out.push(exe);
            }
        }
        true.into()
    }
    let mut out: Vec<String> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out.sort_by_key(|a| a.to_ascii_lowercase());
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _obj: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if let Some(exe) = process_name_of_window(hwnd) {
        ctx().handle.input_async(Input::Foreground { exe });
    }
}

fn idle_seconds() -> u64 {
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if !GetLastInputInfo(&mut info).as_bool() {
            return 0;
        }
        u64::from(GetTickCount().wrapping_sub(info.dwTime)) / 1000
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DEVICECHANGE => {
            let code = wparam.0 as u32;
            if code == DBT_DEVICEARRIVAL || code == DBT_DEVICEREMOVECOMPLETE {
                (ctx().rescan)();
            }
            LRESULT(1)
        }
        WM_POWERBROADCAST => {
            match wparam.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => {
                    ctx().handle.input_async(Input::Resumed);
                    (ctx().rescan)();
                }
                PBT_POWERSETTINGCHANGE => {
                    let s = &*(lparam.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && s.DataLength >= 4 {
                        // 0 = off, 1 = on, 2 = dimmed
                        let state = u32::from_le_bytes(*(s.Data.as_ptr() as *const [u8; 4]));
                        ctx()
                            .handle
                            .input_async(Input::DisplayPower { on: state != 0 });
                    }
                }
                _ => {}
            }
            LRESULT(1)
        }
        WM_TIMER if wparam.0 == IDLE_TIMER => {
            ctx().handle.input_async(Input::IdleSeconds(idle_seconds()));
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            ctx().handle.stop();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Installs all watchers and runs the message loop until `WM_QUIT`.
/// `rescan` is called whenever devices may have changed.
pub fn run(
    handle: EngineHandle,
    rescan: impl Fn() + Send + Sync + 'static,
) -> windows::core::Result<()> {
    let _ = CTX.set(Ctx {
        handle,
        rescan: Box::new(rescan),
    });
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let class = w!("xyzEngineWatcher");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance.into()),
            None,
        )?;

        let mut filter = DEV_BROADCAST_DEVICEINTERFACE_W {
            dbcc_size: std::mem::size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
            dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
            dbcc_classguid: HID_GUID,
            ..Default::default()
        };
        RegisterDeviceNotificationW(
            HANDLE(hwnd.0),
            &mut filter as *mut _ as *const core::ffi::c_void,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )?;
        RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )?;
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        SetTimer(Some(hwnd), IDLE_TIMER, IDLE_POLL_MS, None);

        // Report the window focused right now.
        if let Some(exe) = process_name_of_window(GetForegroundWindow()) {
            ctx().handle.input_async(Input::Foreground { exe });
        }

        LOOP_THREAD.store(
            windows::Win32::System::Threading::GetCurrentThreadId(),
            std::sync::atomic::Ordering::SeqCst,
        );
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

/// Ends the message loop started by [`run`]; safe to call from any thread.
pub fn quit() {
    let tid = LOOP_THREAD.load(std::sync::atomic::Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
