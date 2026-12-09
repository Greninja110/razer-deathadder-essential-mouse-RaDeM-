//! Reads `<repo>/brand.toml` and generates `brand.rs` with the name constants.
use serde::Deserialize;
use std::{env, fs, path::PathBuf};

#[derive(Deserialize)]
struct Brand {
    name: String,
    slug: String,
    identifier: String,
    #[serde(default)]
    repository: String,
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let brand_path = manifest.join("../../brand.toml");
    println!("cargo:rerun-if-changed={}", brand_path.display());
    let text = fs::read_to_string(&brand_path).expect("brand.toml not found at repo root");
    let b: Brand = toml::from_str(&text).expect("brand.toml is invalid");
    assert!(
        !b.slug.is_empty()
            && b.slug
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        "brand.toml: slug must be ASCII letters, digits, '-' or '_'"
    );
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("brand.rs");
    fs::write(
        out,
        format!(
            "pub const NAME: &str = {:?};\npub const SLUG: &str = {:?};\npub const IDENTIFIER: &str = {:?};\npub const REPOSITORY: &str = {:?};\n",
            b.name, b.slug, b.identifier, b.repository
        ),
    )
    .unwrap();
}
