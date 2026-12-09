//! Seam S4 (edge): FileStore against a real temporary directory.
use radem_core::macros::Macro;
use radem_core::profile::Profile;
use radem_core::settings::Settings;
use radem_engine::store::FileStore;
use radem_engine::Persist;
use std::fs;

#[test]
fn empty_directory_loads_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let (snap, problems) = FileStore::new(dir.path()).load();
    assert_eq!(snap.settings, Settings::default());
    assert!(snap.profiles.is_empty());
    assert!(problems.is_empty());
}

#[test]
fn saves_and_loads_profiles_macros_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = FileStore::new(dir.path());
    let mut s = Settings::default();
    s.api.port = 50000;
    store.save_settings(&s).unwrap();
    store.save_profile(&Profile::new("work", "Work")).unwrap();
    store.save_macro(&Macro::new("hello", "Hello")).unwrap();
    assert!(dir.path().join("profiles").join("work.json").exists());

    let (snap, problems) = FileStore::new(dir.path()).load();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(snap.settings.api.port, 50000);
    assert_eq!(
        snap.profiles
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["work"]
    );
    assert_eq!(snap.macros[0].id, "hello");
}

#[test]
fn invalid_files_are_skipped_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = FileStore::new(dir.path());
    store.save_profile(&Profile::new("good", "Good")).unwrap();
    fs::write(
        dir.path().join("profiles").join("broken.json"),
        "{ not json",
    )
    .unwrap();
    fs::write(dir.path().join("settings.json"), "[]").unwrap();
    let (snap, problems) = FileStore::new(dir.path()).load();
    assert_eq!(snap.profiles.len(), 1);
    assert_eq!(
        snap.settings,
        Settings::default(),
        "bad settings fall back to defaults"
    );
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("broken.json")));
}

#[test]
fn profile_id_comes_from_the_file_not_the_name() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("profiles")).unwrap();
    // A shared file renamed by the user: the id inside must match the file name.
    fs::write(
        dir.path().join("profiles").join("mine.json"),
        Profile::new("theirs", "X").to_json(),
    )
    .unwrap();
    let (snap, problems) = FileStore::new(dir.path()).load();
    assert_eq!(snap.profiles[0].id, "mine");
    assert!(problems.is_empty());
}

#[test]
fn deleting_removes_the_file_and_rejects_path_tricks() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = FileStore::new(dir.path());
    store.save_profile(&Profile::new("work", "Work")).unwrap();
    store.delete_profile("work").unwrap();
    assert!(!dir.path().join("profiles").join("work.json").exists());
    assert!(store.delete_profile("../settings").is_err());
    assert!(store.save_profile(&Profile::new("../evil", "E")).is_err());
}

#[test]
fn saves_are_atomic_no_temp_files_left() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = FileStore::new(dir.path());
    for i in 0..5 {
        let mut p = Profile::new("work", "Work");
        p.performance.active_stage = i % 3;
        store.save_profile(&p).unwrap();
    }
    let leftovers: Vec<_> = fs::read_dir(dir.path().join("profiles"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, ["work.json"]);
}

#[test]
fn data_from_an_older_app_name_is_copied_once() {
    let base = tempfile::tempdir().unwrap();
    let old = base.path().join("xyz");
    fs::create_dir_all(old.join("profiles")).unwrap();
    fs::write(old.join("settings.json"), "{}").unwrap();
    fs::write(old.join("profiles").join("work.json"), "{\"id\":\"work\"}").unwrap();
    let new = base.path().join("radem");

    assert!(radem_engine::store::migrate_from(&new, &old).unwrap());
    assert_eq!(
        fs::read_to_string(new.join("profiles").join("work.json")).unwrap(),
        "{\"id\":\"work\"}"
    );
    assert!(new.join("settings.json").exists());
    assert!(
        old.join("settings.json").exists(),
        "the old folder is left alone"
    );

    // Never again once the new folder exists (it would overwrite newer data).
    fs::write(old.join("settings.json"), "{\"changed\":true}").unwrap();
    assert!(!radem_engine::store::migrate_from(&new, &old).unwrap());
    assert_eq!(fs::read_to_string(new.join("settings.json")).unwrap(), "{}");

    // Nothing to migrate: no-op.
    let none = base.path().join("none");
    assert!(!radem_engine::store::migrate_from(&base.path().join("other"), &none).unwrap());
}
