//! Studio: a thin window over the engine's local API. Everything it does goes
//! through the API; these commands only find the API and start the engine.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::path::PathBuf;

#[derive(Serialize)]
struct Connection {
    base: String,
    token: String,
    port: u16,
}

fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("RADEM_DATA_DIR") {
        return PathBuf::from(d);
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(radem_brand::SLUG)
}

/// Where the API is and the token to use (read from the data folder each time,
/// so port changes and token rotation are picked up).
#[tauri::command]
fn connection() -> Result<Connection, String> {
    let dir = data_dir();
    let token = std::fs::read_to_string(dir.join("token"))
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    let port = std::fs::read_to_string(dir.join("settings.json"))
        .ok()
        .and_then(|t| radem_core::settings::Settings::from_json(&t).ok())
        .map_or(radem_core::settings::DEFAULT_PORT, |s| s.api.port);
    Ok(Connection {
        base: format!("http://127.0.0.1:{port}"),
        token,
        port,
    })
}

/// Starts the engine: through its logon task (elevated, no UAC prompt) when installed,
/// otherwise the exe next to Studio.
#[tauri::command]
fn start_engine() -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let task = format!("\\{}\\Engine", radem_brand::SLUG);
        let ran = std::process::Command::new("schtasks")
            .args(["/Run", "/TN", &task])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| o.status.success());
        if ran {
            return Ok("task".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let engine = exe.with_file_name(radem_brand::exe("engine"));
        let mut cmd = std::process::Command::new(&engine);
        if let Ok(d) = std::env::var("RADEM_DATA_DIR") {
            cmd.args(["--data-dir", &d]);
        }
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("could not start {}: {e}", engine.display()))?;
        Ok("exe".into())
    }
    #[cfg(not(windows))]
    Err("not supported on this platform".into())
}

/// Opens a folder or URL with the default handler.
#[tauri::command]
fn open_path(target: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        let allowed = target.starts_with("https://") || std::path::Path::new(&target).is_dir();
        if !allowed {
            return Err("only folders and https links can be opened".into());
        }
        std::process::Command::new("explorer.exe")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn data_folder() -> String {
    data_dir().display().to_string()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            connection,
            start_engine,
            open_path,
            data_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Studio");
}
