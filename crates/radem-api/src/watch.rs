//! Watches the data directory so hand-edited files take effect without a restart.
use crate::ApiState;
use notify::{RecursiveMode, Watcher};
use radem_core::anticheat::{self, AntiCheatOverrides};
use radem_engine::store::FileStore;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(300);

pub struct ConfigWatcher {
    _watcher: notify::RecommendedWatcher,
}

#[derive(Default)]
struct Changed {
    config: bool,
    themes: bool,
    anticheat: bool,
}

fn classify(root: &Path, path: &Path, c: &mut Changed) {
    let Ok(rel) = path.strip_prefix(root) else {
        return;
    };
    let first = rel
        .components()
        .next()
        .map(|x| x.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    let is_json = path.extension().is_some_and(|e| e == "json");
    match first.as_str() {
        "themes" if is_json => c.themes = true,
        "profiles" | "macros" if is_json => c.config = true,
        "settings.json" => c.config = true,
        "anticheat.json" => c.anticheat = true,
        _ => {}
    }
}

impl ConfigWatcher {
    pub fn start(state: ApiState) -> notify::Result<Self> {
        let root: PathBuf = state
            .data_dir
            .clone()
            .ok_or_else(|| notify::Error::generic("no data directory"))?;
        std::fs::create_dir_all(&root).map_err(notify::Error::io)?;
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let mut watcher =
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if let Ok(ev) = res {
                    if ev.kind.is_access() {
                        return;
                    }
                    for p in ev.paths {
                        let _ = tx.send(p);
                    }
                }
            })?;
        watcher.watch(&root, RecursiveMode::Recursive)?;
        std::thread::Builder::new()
            .name("config-watch".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut c = Changed::default();
                    classify(&root, &first, &mut c);
                    // Collect the burst (editors write in several steps).
                    while let Ok(p) = rx.recv_timeout(DEBOUNCE) {
                        classify(&root, &p, &mut c);
                    }
                    apply(&state, &root, c);
                }
            })
            .map_err(notify::Error::io)?;
        Ok(Self { _watcher: watcher })
    }
}

fn apply(state: &ApiState, root: &Path, c: Changed) {
    if c.config {
        let (snap, problems) = FileStore::new(root).load();
        if !problems.is_empty() {
            tracing::warn!("config problems: {problems:?}");
            state.emit(json!({ "type": "config.invalid", "problems": problems }));
        }
        match state.engine.call(move |e| e.reload_if_changed(snap)) {
            Ok(true) => tracing::info!("reloaded hand-edited configuration"),
            Ok(false) => {}
            Err(_) => return,
        }
    }
    if c.anticheat {
        let o: AntiCheatOverrides = std::fs::read_to_string(root.join("anticheat.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let set = anticheat::builtin().effective(&o);
        let _ = state.engine.call(move |e| e.set_anticheat(set));
    }
    if c.themes {
        state.emit(json!({ "type": "theme.changed" }));
    }
}
