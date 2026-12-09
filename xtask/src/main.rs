//! `cargo xtask rebrand` copies brand.toml into the files that can't read it at runtime.
//! `cargo xtask rebrand --check` only reports files that are out of date (for CI).
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct Brand {
    pub name: String,
    pub slug: String,
    pub identifier: String,
}

/// Replaces the value of the first line that starts with `key` (after trimming), keeping
/// the rest of the file byte-for-byte. `make` builds the new line from the old one.
fn replace_line(text: &str, starts: &str, new_line: &str) -> String {
    let mut done = false;
    text.split_inclusive('\n')
        .map(|line| {
            if !done && line.trim_start().starts_with(starts) {
                done = true;
                let indent = &line[..line.len() - line.trim_start().len()];
                let eol = if line.ends_with("\r\n") {
                    "\r\n"
                } else if line.ends_with('\n') {
                    "\n"
                } else {
                    ""
                };
                format!("{indent}{new_line}{eol}")
            } else {
                line.to_string()
            }
        })
        .collect()
}

/// Replaces the string value of `"key": "..."` everywhere in a JSON file (format kept).
fn json_string(text: &str, key: &str, value: &str) -> String {
    let pat = format!("\"{key}\": \"");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(&pat) {
        let start = i + pat.len();
        out.push_str(&rest[..start]);
        let end = rest[start..]
            .find('"')
            .map(|e| start + e)
            .unwrap_or(rest.len());
        out.push_str(value);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Cargo.toml of a binary: the `[[bin]]` name.
pub fn bin_toml(text: &str, bin: &str) -> String {
    match text.find("[[bin]]") {
        Some(i) => format!(
            "{}{}",
            &text[..i],
            replace_line(&text[i..], "name =", &format!("name = \"{bin}\""))
        ),
        None => text.to_string(),
    }
}

/// apps/radem-studio/src-tauri/tauri.conf.json.
pub fn tauri_conf(text: &str, b: &Brand) -> String {
    let mut t = json_string(text, "productName", &b.name);
    t = json_string(&t, "mainBinaryName", &format!("{}-studio", b.slug));
    t = json_string(&t, "identifier", &b.identifier);
    t = json_string(&t, "title", &b.name);
    // Bundled executables: "../../../target/release/<slug>-engine.exe": "<slug>-engine.exe"
    let mut out = String::new();
    for line in t.split_inclusive('\n') {
        if line.contains("target/release/") && line.contains(".exe") {
            let indent = &line[..line.len() - line.trim_start().len()];
            let eol = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            let comma = if line.trim_end().ends_with(',') {
                ","
            } else {
                ""
            };
            let exe = if line.contains("-engine.exe") {
                format!("{}-engine.exe", b.slug)
            } else {
                format!("{}.exe", b.slug)
            };
            out.push_str(&format!(
                "{indent}\"../../../target/release/{exe}\": \"{exe}\"{comma}{eol}"
            ));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// installer-hooks.nsh.
pub fn nsis_hooks(text: &str, b: &Brand) -> String {
    replace_line(
        text,
        "!define BRAND_SLUG",
        &format!("!define BRAND_SLUG \"{}\"", b.slug),
    )
}

/// index.html <title>.
pub fn index_html(text: &str, b: &Brand) -> String {
    replace_line(text, "<title>", &format!("<title>{}</title>", b.name))
}

/// README.md: the first heading.
pub fn readme(text: &str, b: &Brand) -> String {
    replace_line(text, "# ", &format!("# {}", b.name))
}

/// Rewrites one file's text.
type Transform = Box<dyn Fn(&str) -> String>;

/// Every file the rebrand owns, with its transformation.
pub fn targets(b: &Brand) -> Vec<(&'static str, Transform)> {
    let (b1, b2, b3, b4) = (b.clone(), b.clone(), b.clone(), b.clone());
    let (engine, cli) = (format!("{}-engine", b.slug), b.slug.clone());
    vec![
        (
            "apps/radem-engine/Cargo.toml",
            Box::new(move |t| bin_toml(t, &engine)),
        ),
        (
            "apps/radem-cli/Cargo.toml",
            Box::new(move |t| bin_toml(t, &cli)),
        ),
        (
            "apps/radem-studio/src-tauri/tauri.conf.json",
            Box::new(move |t| tauri_conf(t, &b1)),
        ),
        (
            "apps/radem-studio/src-tauri/installer-hooks.nsh",
            Box::new(move |t| nsis_hooks(t, &b2)),
        ),
        (
            "apps/radem-studio/index.html",
            Box::new(move |t| index_html(t, &b3)),
        ),
        ("README.md", Box::new(move |t| readme(t, &b4))),
    ]
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("rebrand") {
        eprintln!("usage: cargo xtask rebrand [--check]");
        std::process::exit(2);
    }
    let check = args.iter().any(|a| a == "--check");
    let root = root();
    let brand: Brand =
        toml::from_str(&std::fs::read_to_string(root.join("brand.toml")).expect("brand.toml"))
            .expect("brand.toml is invalid");
    let mut stale = vec![];
    for (rel, f) in targets(&brand) {
        let path = root.join(rel);
        let Ok(old) = std::fs::read_to_string(&path) else {
            eprintln!("missing {rel}");
            stale.push(rel);
            continue;
        };
        let new = f(&old);
        if new != old {
            stale.push(rel);
            if !check {
                std::fs::write(&path, new).expect("write");
                println!("updated {rel}");
            }
        }
    }
    if check && !stale.is_empty() {
        eprintln!(
            "out of date with brand.toml (run `cargo xtask rebrand`): {}",
            stale.join(", ")
        );
        std::process::exit(1);
    }
    if !check {
        println!(
            "brand: {} / {} / {}",
            brand.name, brand.slug, brand.identifier
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acme() -> Brand {
        Brand {
            name: "Acme Mouse".into(),
            slug: "acme".into(),
            identifier: "org.acme.mouse".into(),
        }
    }

    #[test]
    fn bin_names_follow_the_slug_and_nothing_else_changes() {
        let t =
            "[package]\nname = \"radem-cli\"\n\n[[bin]]\nname = \"radem\"\npath = \"src/main.rs\"\n";
        assert_eq!(
            bin_toml(t, "acme"),
            "[package]\nname = \"radem-cli\"\n\n[[bin]]\nname = \"acme\"\npath = \"src/main.rs\"\n"
        );
    }

    #[test]
    fn tauri_conf_gets_name_binary_identifier_title_and_resources() {
        let t = r#"{
  "productName": "radem",
  "mainBinaryName": "radem-studio",
  "identifier": "com.radem.app",
  "app": { "windows": [ { "title": "radem" } ] },
  "bundle": {
    "resources": {
      "../../../target/release/radem-engine.exe": "radem-engine.exe",
      "../../../target/release/radem.exe": "radem.exe"
    }
  }
}
"#;
        let r = tauri_conf(t, &acme());
        assert!(r.contains(r#""productName": "Acme Mouse""#));
        assert!(r.contains(r#""mainBinaryName": "acme-studio""#));
        assert!(r.contains(r#""identifier": "org.acme.mouse""#));
        assert!(r.contains(r#""title": "Acme Mouse""#));
        assert!(r.contains(r#""../../../target/release/acme-engine.exe": "acme-engine.exe","#));
        assert!(r.contains("\"../../../target/release/acme.exe\": \"acme.exe\"\n"));
        assert!(!r.contains("radem"));
    }

    #[test]
    fn nsis_html_and_readme() {
        assert_eq!(
            nsis_hooks("; c\n!define BRAND_SLUG \"radem\"\n!macro A\n", &acme()),
            "; c\n!define BRAND_SLUG \"acme\"\n!macro A\n"
        );
        assert_eq!(
            index_html("<head>\n    <title>radem</title>\n", &acme()),
            "<head>\n    <title>Acme Mouse</title>\n"
        );
        assert_eq!(
            readme("# radem\n\nText # not a title\n", &acme()),
            "# Acme Mouse\n\nText # not a title\n"
        );
    }

    #[test]
    fn applying_twice_changes_nothing() {
        let b = acme();
        let t = "[[bin]]\nname = \"radem\"\n";
        let once = bin_toml(t, &b.slug);
        assert_eq!(bin_toml(&once, &b.slug), once);
    }
}
