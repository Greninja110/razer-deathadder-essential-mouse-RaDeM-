use std::path::Path;

fn main() {
    // tauri.conf.json bundles the engine and CLI from target/release, and tauri-build
    // checks that those files exist on *every* build. `cargo tauri build` compiles them
    // first (beforeBuildCommand); for debug builds, clippy and CI, put empty
    // placeholders there so the check passes. They are replaced by the real build.
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string("tauri.conf.json").expect("tauri.conf.json"))
            .expect("tauri.conf.json is valid JSON");
    if let Some(resources) = conf["bundle"]["resources"].as_object() {
        for src in resources.keys() {
            let p = Path::new(src);
            if !p.exists() {
                if let Some(dir) = p.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(p, b"");
            }
        }
    }
    println!("cargo:rerun-if-changed=tauri.conf.json");
    tauri_build::build()
}
