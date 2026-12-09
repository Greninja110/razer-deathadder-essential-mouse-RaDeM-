//! On-disk storage: `settings.json`, `profiles/<id>.json`, `macros/<id>.json`.
use crate::engine::Snapshot;
use crate::persist::Persist;
use radem_core::macros::Macro;
use radem_core::profile::Profile;
use radem_core::settings::Settings;
use radem_core::validate::is_valid_id;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct FileStore {
    root: PathBuf,
}

fn bad_id(id: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("invalid id {id:?}"))
}

/// Writes `data` to `path` atomically (temp file + rename).
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}

impl FileStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn item_path(&self, dir: &str, id: &str) -> io::Result<PathBuf> {
        if !is_valid_id(id) {
            return Err(bad_id(id));
        }
        Ok(self.root.join(dir).join(format!("{id}.json")))
    }

    /// Loads everything. Unreadable/invalid files are skipped and described in the
    /// returned problem list.
    pub fn load(&self) -> (Snapshot, Vec<String>) {
        let mut problems = Vec::new();
        let settings = match fs::read_to_string(self.root.join("settings.json")) {
            Ok(t) => Settings::from_json(&t).unwrap_or_else(|e| {
                problems.push(format!("settings.json: {e}"));
                Settings::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Settings::default(),
            Err(e) => {
                problems.push(format!("settings.json: {e}"));
                Settings::default()
            }
        };
        let profiles = self.load_dir("profiles", &mut problems, |id, t| {
            Profile::from_json(t).map(|mut p| {
                p.id = id.to_string();
                p
            })
        });
        let macros = self.load_dir("macros", &mut problems, |id, t| {
            Macro::from_json(t).map(|mut m| {
                m.id = id.to_string();
                m
            })
        });
        (
            Snapshot {
                settings,
                profiles,
                macros,
            },
            problems,
        )
    }

    fn load_dir<T>(
        &self,
        dir: &str,
        problems: &mut Vec<String>,
        parse: impl Fn(&str, &str) -> Result<T, radem_core::CoreError>,
    ) -> Vec<T> {
        let Ok(entries) = fs::read_dir(self.root.join(dir)) else {
            return vec![];
        };
        let mut names: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        names.sort();
        let mut out = Vec::new();
        for path in names {
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let file = path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            let id = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !is_valid_id(&id) {
                problems.push(format!(
                    "{dir}/{file}: file name is not a valid id (use a-z, 0-9, - and _)"
                ));
                continue;
            }
            match fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| parse(&id, &t).map_err(|e| e.to_string()))
            {
                Ok(v) => out.push(v),
                Err(e) => problems.push(format!("{dir}/{file}: {e}")),
            }
        }
        out
    }
}

impl Persist for FileStore {
    fn save_settings(&mut self, s: &Settings) -> io::Result<()> {
        write_atomic(&self.root.join("settings.json"), s.to_json().as_bytes())
    }
    fn save_profile(&mut self, p: &Profile) -> io::Result<()> {
        write_atomic(&self.item_path("profiles", &p.id)?, p.to_json().as_bytes())
    }
    fn delete_profile(&mut self, id: &str) -> io::Result<()> {
        fs::remove_file(self.item_path("profiles", id)?)
    }
    fn save_macro(&mut self, m: &Macro) -> io::Result<()> {
        write_atomic(&self.item_path("macros", &m.id)?, m.to_json().as_bytes())
    }
    fn delete_macro(&mut self, id: &str) -> io::Result<()> {
        fs::remove_file(self.item_path("macros", id)?)
    }
}

/// One-time move to a new app name: if `new` doesn't exist yet and `old` does, copies
/// `old` (recursively) to `new`. The old folder is left in place. Returns whether it copied.
pub fn migrate_from(new: &Path, old: &Path) -> io::Result<bool> {
    if new.exists() || !old.is_dir() {
        return Ok(false);
    }
    fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let dest = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &dest)?;
            } else {
                fs::copy(entry.path(), dest)?;
            }
        }
        Ok(())
    }
    // Copy into a temporary sibling, then rename: a half-finished copy never looks done.
    let tmp = new.with_extension("migrating");
    let _ = fs::remove_dir_all(&tmp);
    copy_dir(old, &tmp)?;
    fs::rename(&tmp, new)?;
    Ok(true)
}
