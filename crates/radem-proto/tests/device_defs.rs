//! Device definitions: JSON files describing each supported mouse.
use radem_proto::command::Led;
use radem_proto::device_def::{builtin_devices, DeviceDef, LightingColor};

#[test]
fn builtin_definitions_include_the_tested_essential_2021() {
    let defs = builtin_devices();
    let d = defs
        .iter()
        .find(|d| d.pid == 0x0098)
        .expect("0x0098 is built in");
    assert_eq!(d.vid, 0x1532);
    assert_eq!(d.name, "DeathAdder Essential (2021)");
    assert_eq!((d.dpi.min, d.dpi.max, d.dpi.step), (100, 6400, 1));
    assert_eq!(d.polling_rates, vec![125, 500, 1000]);
    assert_eq!(d.lighting.zones.len(), 1);
    assert_eq!(d.lighting.zones[0].id, "logo");
    assert_eq!(d.lighting.zones[0].led, Led(0x04));
    assert_eq!(d.lighting.color, LightingColor::Fixed);
    assert_eq!(d.protocol.txn.to_protocol().txn_default, 0x3F);
    assert_eq!(d.protocol.interface, 0);
    assert_eq!(d.buttons.len(), 7);
}

#[test]
fn all_builtin_pids_are_unique() {
    let defs = builtin_devices();
    let mut pids: Vec<u16> = defs.iter().map(|d| d.pid).collect();
    pids.sort();
    pids.dedup();
    assert_eq!(pids.len(), defs.len());
    assert!(defs.len() >= 3);
}

const MINIMAL: &str = r#"{
  "id": "x", "name": "X", "vid": "0x1532", "pid": "0x00AA", "status": "experimental",
  "dpi": { "min": 100, "max": 800, "step": 50 }, "pollingRates": [1000],
  "lighting": { "zones": [], "effects": [], "color": "rgb" },
  "buttons": ["left"],
  "protocol": { "interface": 0, "usagePage": "0x0001", "usage": "0x0002",
                "txn": { "default": "0x1F", "firmware": "0xFF" } }
}"#;

#[test]
fn parses_a_user_supplied_definition() {
    let d = DeviceDef::from_json(MINIMAL).unwrap();
    assert_eq!(d.pid, 0xAA);
    assert_eq!(d.lighting.color, LightingColor::Rgb);
    assert_eq!(d.protocol.txn.to_protocol().txn_default, 0x1F);
}

#[test]
fn rejects_bad_hex_and_impossible_dpi_ranges() {
    assert!(DeviceDef::from_json(&MINIMAL.replace("0x00AA", "banana")).is_err());
    assert!(DeviceDef::from_json(&MINIMAL.replace(r#""min": 100"#, r#""min": 900"#)).is_err());
    assert!(DeviceDef::from_json(&MINIMAL.replace(r#""step": 50"#, r#""step": 0"#)).is_err());
}
