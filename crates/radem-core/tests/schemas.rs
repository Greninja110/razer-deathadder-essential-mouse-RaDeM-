//! The committed `schemas/*.schema.json` must match the types.
//! Regenerate with `RADEM_UPDATE_SCHEMAS=1 cargo test -p radem-core --test schemas`.
use std::path::PathBuf;

#[test]
fn committed_schemas_are_up_to_date() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
    let update = std::env::var_os("RADEM_UPDATE_SCHEMAS").is_some();
    let mut stale = Vec::new();
    for (name, schema) in radem_core::schema::all() {
        let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        let path = dir.join(name);
        if update {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &text).unwrap();
        } else if std::fs::read_to_string(&path)
            .map(|t| t.replace("\r\n", "\n"))
            .ok()
            .as_deref()
            != Some(text.as_str())
        {
            stale.push(name);
        }
    }
    assert!(
        stale.is_empty(),
        "stale schemas {stale:?}: run with RADEM_UPDATE_SCHEMAS=1"
    );
}

#[test]
fn shipped_files_have_the_required_shape() {
    // Spot-check: the schemas know the required fields.
    let all = radem_core::schema::all();
    let profile = &all
        .iter()
        .find(|(n, _)| *n == "profile.schema.json")
        .unwrap()
        .1;
    let req = profile["required"].as_array().unwrap();
    assert!(req.iter().any(|r| r == "id") && req.iter().any(|r| r == "name"));
}
