//! Where the engine saves changes. `FileStore` writes `%APPDATA%\<slug>\…`;
//! `MemPersist` keeps them in memory for tests.
use radem_core::macros::Macro;
use radem_core::profile::Profile;
use radem_core::settings::Settings;
use std::sync::{Arc, Mutex};

pub trait Persist: Send {
    fn save_settings(&mut self, s: &Settings) -> std::io::Result<()>;
    fn save_profile(&mut self, p: &Profile) -> std::io::Result<()>;
    fn delete_profile(&mut self, id: &str) -> std::io::Result<()>;
    fn save_macro(&mut self, m: &Macro) -> std::io::Result<()>;
    fn delete_macro(&mut self, id: &str) -> std::io::Result<()>;
}

#[derive(Default)]
struct MemInner {
    settings: Option<Settings>,
    profiles: std::collections::BTreeMap<String, Profile>,
    macros: std::collections::BTreeMap<String, Macro>,
    saves: usize,
}

/// In-memory persistence; clones share state so tests can inspect what was saved.
#[derive(Clone, Default)]
pub struct MemPersist(Arc<Mutex<MemInner>>);

impl MemPersist {
    fn lock(&self) -> std::sync::MutexGuard<'_, MemInner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn settings(&self) -> Option<Settings> {
        self.lock().settings.clone()
    }
    pub fn profile(&self, id: &str) -> Option<Profile> {
        self.lock().profiles.get(id).cloned()
    }
    pub fn macro_(&self, id: &str) -> Option<Macro> {
        self.lock().macros.get(id).cloned()
    }
    /// Number of save/delete operations performed.
    pub fn saves(&self) -> usize {
        self.lock().saves
    }
}

impl Persist for MemPersist {
    fn save_settings(&mut self, s: &Settings) -> std::io::Result<()> {
        let mut i = self.lock();
        i.settings = Some(s.clone());
        i.saves += 1;
        Ok(())
    }
    fn save_profile(&mut self, p: &Profile) -> std::io::Result<()> {
        let mut i = self.lock();
        i.profiles.insert(p.id.clone(), p.clone());
        i.saves += 1;
        Ok(())
    }
    fn delete_profile(&mut self, id: &str) -> std::io::Result<()> {
        let mut i = self.lock();
        i.profiles.remove(id);
        i.saves += 1;
        Ok(())
    }
    fn save_macro(&mut self, m: &Macro) -> std::io::Result<()> {
        let mut i = self.lock();
        i.macros.insert(m.id.clone(), m.clone());
        i.saves += 1;
        Ok(())
    }
    fn delete_macro(&mut self, id: &str) -> std::io::Result<()> {
        let mut i = self.lock();
        i.macros.remove(id);
        i.saves += 1;
        Ok(())
    }
}
