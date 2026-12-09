//! JSON Schemas for every hand-editable file (`schemas/*.schema.json` in the repo).
use serde_json::Value;

fn gen<T: schemars::JsonSchema>(title: &str) -> Value {
    let mut v = schemars::schema_for!(T).to_value();
    v["title"] = Value::String(title.into());
    v
}

/// `(file name, schema)` for each file kind.
pub fn all() -> Vec<(&'static str, Value)> {
    vec![
        (
            "settings.schema.json",
            gen::<crate::settings::Settings>("Settings"),
        ),
        (
            "profile.schema.json",
            gen::<crate::profile::Profile>("Profile"),
        ),
        ("macro.schema.json", gen::<crate::macros::Macro>("Macro")),
        ("theme.schema.json", gen::<crate::theme::Theme>("Theme")),
        (
            "anticheat.schema.json",
            gen::<crate::anticheat::AntiCheatOverrides>("Anti-cheat overrides"),
        ),
        (
            "device.schema.json",
            gen::<radem_proto::device_def::DeviceDef>("Device definition"),
        ),
    ]
}
