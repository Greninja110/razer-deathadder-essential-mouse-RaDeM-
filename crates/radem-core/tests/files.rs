//! Seam S3: settings, macros, themes and the anti-cheat list.
use radem_core::anticheat::{AntiCheatList, AntiCheatOverrides};
use radem_core::macros::{DelayMode, Macro, Playback, Step};
use radem_core::settings::Settings;
use radem_core::theme::{contrast_ratio, Theme};

#[test]
fn settings_defaults_and_validation() {
    let s = Settings::from_json(r#"{ "version": 1 }"#).unwrap();
    assert_eq!(s.api.port, 29821);
    assert!(!s.api.lan.enabled, "LAN is off by default");
    assert!(s.stats.enabled && s.stats.per_app);
    assert!(s.updates.check_daily);
    assert!(s.validate().is_ok());

    let mut bad = s.clone();
    bad.api.port = 80;
    assert!(bad.validate().unwrap_err().to_string().contains("port"));
}

#[test]
fn app_links_match_exe_names_case_insensitively() {
    let s = Settings::from_json(
        r#"{ "version": 1, "appLinks": [ { "exe": "Code.exe", "profile": "productive" },
                                         { "exe": "game.exe", "profile": "gaming", "disableRemap": true } ] }"#,
    )
    .unwrap();
    assert_eq!(
        s.link_for_exe("code.exe").map(|l| l.profile.as_str()),
        Some("productive")
    );
    assert!(s.link_for_exe("GAME.EXE").unwrap().disable_remap);
    assert!(s.link_for_exe("notepad.exe").is_none());
}

const GREETING: &str = r#"{
  "version": 1, "id": "greet", "name": "Greeting",
  "steps": [ { "keyDown": "H" }, { "delay": 30 }, { "keyUp": "H" }, { "text": "ello!" },
             { "click": "left" }, { "scroll": -3 }, { "moveBy": { "dx": 5, "dy": -2 } } ],
  "playback": { "mode": "repeat", "count": 3 },
  "delays": { "mode": "fixed", "ms": 15 }
}"#;

#[test]
fn macros_load_with_all_step_kinds() {
    let m = Macro::from_json(GREETING).unwrap();
    assert_eq!(m.steps.len(), 7);
    assert_eq!(m.steps[0], Step::KeyDown("H".into()));
    assert_eq!(m.steps[1], Step::Delay(30));
    assert_eq!(m.playback, Playback::Repeat { count: 3 });
    assert_eq!(m.delays, DelayMode::Fixed { ms: 15 });
    assert!(m.validate().is_ok());
    assert_eq!(Macro::from_json(&m.to_json()).unwrap(), m);
}

#[test]
fn macro_delay_modes() {
    assert_eq!(DelayMode::Recorded.effective(30), 30);
    assert_eq!(DelayMode::Fixed { ms: 15 }.effective(30), 15);
    assert_eq!(DelayMode::None.effective(30), 0);
}

#[test]
fn macro_validation() {
    let bad = GREETING
        .replace(r#""keyDown": "H""#, r#""keyDown": "Banana""#)
        .replace(r#""count": 3"#, r#""count": 0"#);
    let e = Macro::from_json(&bad)
        .unwrap()
        .validate()
        .unwrap_err()
        .to_string();
    assert!(e.contains("Banana"), "{e}");
    assert!(e.contains("count"), "{e}");
    let long_delay = GREETING.replace(r#""delay": 30"#, r#""delay": 3600000"#);
    assert!(Macro::from_json(&long_delay).unwrap().validate().is_err());
}

#[test]
fn wcag_contrast_reference_values() {
    assert!((contrast_ratio("#000000", "#FFFFFF").unwrap() - 21.0).abs() < 0.01);
    assert!((contrast_ratio("#FFFFFF", "#FFFFFF").unwrap() - 1.0).abs() < 0.01);
    // WCAG reference: #777777 on white ≈ 4.48:1 (just fails AA).
    assert!((contrast_ratio("#777777", "#FFFFFF").unwrap() - 4.48).abs() < 0.01);
    assert!(contrast_ratio("#12345", "#FFFFFF").is_none());
}

const THEME: &str = r##"{
  "version": 1, "id": "graphite-ice", "name": "Graphite Ice", "mode": "dark",
  "colors": {
    "bg": "#0E0F11", "surface1": "#16181B", "surface2": "#1D2024", "border": "#2A2E33",
    "text": "#E9ECEF", "textMuted": "#8A929B", "accent": "#8FD3FF", "accentContrast": "#0B1A24",
    "hypershift": "#FF8A3D", "success": "#5EE3A1", "warning": "#FFC857", "danger": "#FF5D6C", "ledGlow": "#FFFFFF"
  },
  "radius": 10, "font": { "ui": "Inter Tight", "mono": "JetBrains Mono" }
}"##;

#[test]
fn themes_validate_tokens_and_warn_on_low_contrast() {
    let t = Theme::from_json(THEME).unwrap();
    assert!(t.validate().is_ok());
    assert!(t.contrast_warnings().is_empty());

    let missing =
        Theme::from_json(&THEME.replace(r##""ledGlow": "#FFFFFF""##, r##""ledGlow": "red""##))
            .unwrap();
    assert!(missing
        .validate()
        .unwrap_err()
        .to_string()
        .contains("ledGlow"));

    let low = Theme::from_json(&THEME.replace(r##""text": "#E9ECEF""##, r##""text": "#202224""##))
        .unwrap();
    assert!(low.contrast_warnings().iter().any(|w| w.contains("text")));
}

#[test]
fn anticheat_list_merges_user_overrides() {
    let builtin = AntiCheatList::from_json(
        r#"{ "version": 1, "entries": [
            { "exe": "VALORANT-Win64-Shipping.exe", "name": "VALORANT", "system": "Riot Vanguard" },
            { "exe": "cs2.exe", "name": "Counter-Strike 2", "system": "FACEIT / VAC" } ] }"#,
    )
    .unwrap();
    let overrides = AntiCheatOverrides {
        added: vec!["MyGame.exe".into()],
        removed: vec!["CS2.exe".into()],
    };
    let set = builtin.effective(&overrides);
    assert!(set.matches("valorant-win64-shipping.exe"));
    assert!(set.matches("mygame.EXE"));
    assert!(!set.matches("cs2.exe"), "user removed it");
    assert!(!set.matches("notepad.exe"));
}

#[test]
fn builtin_anticheat_list_loads() {
    let set = radem_core::anticheat::builtin().effective(&AntiCheatOverrides::default());
    assert!(set.matches("valorant-win64-shipping.exe"));
}

#[test]
fn builtin_themes_are_valid_and_readable() {
    let themes = radem_core::theme::builtin_themes();
    assert_eq!(themes.len(), 7);
    assert_eq!(themes[0].id, "graphite-ice", "default first");
    for t in &themes {
        t.validate().unwrap();
        assert!(
            t.contrast_warnings().is_empty(),
            "{}: {:?}",
            t.id,
            t.contrast_warnings()
        );
    }
}
