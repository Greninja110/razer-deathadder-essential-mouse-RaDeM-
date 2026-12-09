//! OpenAPI 3.1 description of the API, served at `/v1/openapi.json`, plus the offline `/docs` page.
//! `ROUTES` is the single list of endpoints; a test checks it matches the router.
use schemars::generate::{SchemaGenerator, SchemaSettings};
use serde_json::{json, Map, Value};

/// (method, path, tag, summary, request body schema, success response schema)
type Route = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
);

pub const ROUTES: &[Route] = &[
    (
        "get",
        "/v1/health",
        "System",
        "Name, version and uptime (no token needed)",
        None,
        None,
    ),
    (
        "get",
        "/v1/status",
        "System",
        "Live status: device, profile, DPI, guard, auto-off",
        None,
        None,
    ),
    (
        "get",
        "/v1/config",
        "System",
        "Settings, profiles and macros in one document",
        None,
        None,
    ),
    (
        "post",
        "/v1/config/reload",
        "System",
        "Reload all files from the data directory",
        None,
        None,
    ),
    (
        "post",
        "/v1/token/rotate",
        "System",
        "Make a new API token (the old one stops working)",
        None,
        None,
    ),
    (
        "get",
        "/v1/logs",
        "System",
        "Last lines of the engine log (?tail=N, default 200)",
        None,
        None,
    ),
    (
        "get",
        "/v1/update",
        "System",
        "Result of the last daily update check (a notice only; nothing is downloaded)",
        None,
        None,
    ),
    (
        "post",
        "/v1/engine/shutdown",
        "System",
        "Stop the engine",
        None,
        None,
    ),
    (
        "get",
        "/v1/events",
        "System",
        "WebSocket event stream; send {\"subscribe\":[\"dpi.*\"]} to filter",
        None,
        None,
    ),
    (
        "get",
        "/v1/device",
        "Device",
        "Connected device and its definition",
        None,
        None,
    ),
    (
        "post",
        "/v1/device/reapply",
        "Device",
        "Write the current settings to the mouse again",
        None,
        None,
    ),
    (
        "get",
        "/v1/devices/definitions",
        "Device",
        "All known device definitions",
        None,
        Some("DeviceDef[]"),
    ),
    (
        "get",
        "/v1/profiles",
        "Profiles",
        "List profiles",
        None,
        Some("Profile[]"),
    ),
    (
        "post",
        "/v1/profiles",
        "Profiles",
        "Create a profile",
        Some("Profile"),
        Some("Profile"),
    ),
    (
        "post",
        "/v1/profiles/import",
        "Profiles",
        "Import a profile file (?overwrite=true to replace)",
        Some("Profile"),
        Some("Profile"),
    ),
    (
        "post",
        "/v1/profiles/next",
        "Profiles",
        "Activate the next profile",
        None,
        None,
    ),
    (
        "post",
        "/v1/profiles/previous",
        "Profiles",
        "Activate the previous profile",
        None,
        None,
    ),
    (
        "get",
        "/v1/profiles/{id}",
        "Profiles",
        "Get a profile",
        None,
        Some("Profile"),
    ),
    (
        "put",
        "/v1/profiles/{id}",
        "Profiles",
        "Replace a profile",
        Some("Profile"),
        Some("Profile"),
    ),
    (
        "patch",
        "/v1/profiles/{id}",
        "Profiles",
        "Change part of a profile (JSON merge patch)",
        Some("object"),
        Some("Profile"),
    ),
    (
        "delete",
        "/v1/profiles/{id}",
        "Profiles",
        "Delete a profile",
        None,
        None,
    ),
    (
        "post",
        "/v1/profiles/{id}/activate",
        "Profiles",
        "Make this the active profile",
        None,
        None,
    ),
    (
        "post",
        "/v1/profiles/{id}/duplicate",
        "Profiles",
        "Copy a profile: body {id, name}",
        Some("object"),
        Some("Profile"),
    ),
    (
        "get",
        "/v1/profiles/{id}/export",
        "Profiles",
        "Download a profile file",
        None,
        Some("Profile"),
    ),
    (
        "put",
        "/v1/profiles/{id}/stages",
        "Profiles",
        "Set DPI stages: body {stages:[{x,y?}], activeStage?}",
        Some("object"),
        Some("Profile"),
    ),
    (
        "get",
        "/v1/profiles/{id}/bindings",
        "Bindings",
        "Button bindings of a profile",
        None,
        Some("Bindings"),
    ),
    (
        "put",
        "/v1/profiles/{id}/bindings/{layer}/{button}",
        "Bindings",
        "Bind a button (layer: standard|hypershift)",
        Some("Action"),
        None,
    ),
    (
        "delete",
        "/v1/profiles/{id}/bindings/{layer}/{button}",
        "Bindings",
        "Reset a button to default",
        None,
        None,
    ),
    (
        "get",
        "/v1/dpi",
        "Performance",
        "Current DPI and stages",
        None,
        None,
    ),
    (
        "put",
        "/v1/dpi",
        "Performance",
        "Set DPI: body {x, y?} (?persist=false = temporary)",
        Some("object"),
        None,
    ),
    (
        "put",
        "/v1/dpi/stage",
        "Performance",
        "Select a stage: body {index}",
        Some("object"),
        None,
    ),
    (
        "post",
        "/v1/dpi/stage/{op}",
        "Performance",
        "Stage up, down or cycle",
        None,
        None,
    ),
    (
        "get",
        "/v1/polling",
        "Performance",
        "Polling rate and supported rates",
        None,
        None,
    ),
    (
        "put",
        "/v1/polling",
        "Performance",
        "Set polling rate: body {hz} (?persist=false)",
        Some("object"),
        None,
    ),
    (
        "get",
        "/v1/lighting",
        "Lighting",
        "Zones, effects and auto-off state",
        None,
        None,
    ),
    (
        "post",
        "/v1/lighting/off",
        "Lighting",
        "Turn all lights off (temporary)",
        None,
        None,
    ),
    (
        "post",
        "/v1/lighting/on",
        "Lighting",
        "Back to the profile's lighting",
        None,
        None,
    ),
    (
        "put",
        "/v1/lighting/{zone}",
        "Lighting",
        "Set zone: body {effect?, brightness?} (?persist=false)",
        Some("object"),
        None,
    ),
    (
        "get",
        "/v1/macros",
        "Macros",
        "List macros",
        None,
        Some("Macro[]"),
    ),
    (
        "post",
        "/v1/macros",
        "Macros",
        "Create a macro",
        Some("Macro"),
        Some("Macro"),
    ),
    (
        "get",
        "/v1/macros/{id}",
        "Macros",
        "Get a macro",
        None,
        Some("Macro"),
    ),
    (
        "put",
        "/v1/macros/{id}",
        "Macros",
        "Create or replace a macro",
        Some("Macro"),
        Some("Macro"),
    ),
    (
        "delete",
        "/v1/macros/{id}",
        "Macros",
        "Delete a macro",
        None,
        None,
    ),
    (
        "post",
        "/v1/macros/record/start",
        "Macros",
        "Start recording keys and mouse buttons",
        None,
        None,
    ),
    (
        "post",
        "/v1/macros/record/stop",
        "Macros",
        "Stop recording; returns {steps}",
        None,
        None,
    ),
    (
        "post",
        "/v1/macros/{id}/run",
        "Macros",
        "Run a macro now",
        None,
        None,
    ),
    (
        "post",
        "/v1/macros/{id}/stop",
        "Macros",
        "Stop a running macro (releases its keys)",
        None,
        None,
    ),
    (
        "get",
        "/v1/input",
        "Input",
        "Remap state: paused, guard, running macros, recording",
        None,
        None,
    ),
    (
        "post",
        "/v1/actions/execute",
        "Input",
        "Run any action now",
        Some("Action"),
        None,
    ),
    (
        "post",
        "/v1/remap/pause",
        "Input",
        "Pause all remapping",
        None,
        None,
    ),
    (
        "post",
        "/v1/remap/resume",
        "Input",
        "Resume remapping",
        None,
        None,
    ),
    (
        "post",
        "/v1/panic",
        "Input",
        "Release all keys, stop macros, pause remapping",
        None,
        None,
    ),
    (
        "get",
        "/v1/stats",
        "Stats",
        "Counters (?from&to ms, groupBy=hour|day|week|month|app|profile|button|stage, tz minutes)",
        None,
        None,
    ),
    (
        "delete",
        "/v1/stats",
        "Stats",
        "Delete all statistics (?confirm=true)",
        None,
        None,
    ),
    (
        "get",
        "/v1/stats/summary",
        "Stats",
        "Today, last 7 days and all-time totals (?tz)",
        None,
        None,
    ),
    (
        "get",
        "/v1/stats/export",
        "Stats",
        "Download everything (?format=csv|json)",
        None,
        None,
    ),
    (
        "get",
        "/v1/settings",
        "Settings",
        "All settings",
        None,
        Some("Settings"),
    ),
    (
        "patch",
        "/v1/settings",
        "Settings",
        "Change settings (JSON merge patch)",
        Some("object"),
        Some("Settings"),
    ),
    (
        "put",
        "/v1/settings/api",
        "Settings",
        "Set API port and LAN access (switches live)",
        Some("Api"),
        None,
    ),
    (
        "post",
        "/v1/settings/autostart",
        "Settings",
        "Start with Windows: body {enabled}",
        Some("object"),
        None,
    ),
    (
        "get",
        "/v1/app-links",
        "Apps",
        "Per-app profile links",
        None,
        Some("AppLink[]"),
    ),
    (
        "post",
        "/v1/app-links",
        "Apps",
        "Link an app to a profile",
        Some("AppLink"),
        Some("AppLink"),
    ),
    (
        "put",
        "/v1/app-links/{exe}",
        "Apps",
        "Change an app link",
        Some("AppLink"),
        Some("AppLink"),
    ),
    (
        "delete",
        "/v1/app-links/{exe}",
        "Apps",
        "Remove an app link",
        None,
        None,
    ),
    (
        "get",
        "/v1/apps/running",
        "Apps",
        "Executables with a visible window",
        None,
        None,
    ),
    (
        "get",
        "/v1/anticheat",
        "Apps",
        "Anti-cheat guard list",
        None,
        None,
    ),
    (
        "put",
        "/v1/anticheat",
        "Apps",
        "Change the guard list: body {added, removed}",
        Some("AntiCheatOverrides"),
        None,
    ),
    (
        "get",
        "/v1/themes",
        "Themes",
        "Built-in and custom themes",
        None,
        Some("Theme[]"),
    ),
    (
        "post",
        "/v1/themes",
        "Themes",
        "Create a theme",
        Some("Theme"),
        None,
    ),
    (
        "put",
        "/v1/themes/active",
        "Themes",
        "Use a theme: body {id}",
        Some("object"),
        None,
    ),
    (
        "get",
        "/v1/themes/{id}",
        "Themes",
        "Get a theme",
        None,
        Some("Theme"),
    ),
    (
        "put",
        "/v1/themes/{id}",
        "Themes",
        "Replace a custom theme",
        Some("Theme"),
        None,
    ),
    (
        "delete",
        "/v1/themes/{id}",
        "Themes",
        "Delete a custom theme",
        None,
        None,
    ),
];

fn schema_ref(name: &str) -> Value {
    if name == "object" {
        return json!({ "type": "object" });
    }
    match name.strip_suffix("[]") {
        Some(item) => json!({ "type": "array", "items": schema_ref(item) }),
        None => json!({ "$ref": format!("#/components/schemas/{name}") }),
    }
}

fn components() -> Map<String, Value> {
    let mut settings = SchemaSettings::draft2020_12();
    settings.definitions_path = "/components/schemas/".into();
    let mut g = SchemaGenerator::new(settings);
    g.subschema_for::<radem_core::profile::Profile>();
    g.subschema_for::<radem_core::settings::Settings>();
    g.subschema_for::<radem_core::macros::Macro>();
    g.subschema_for::<radem_core::theme::Theme>();
    g.subschema_for::<radem_core::anticheat::AntiCheatOverrides>();
    g.subschema_for::<radem_proto::device_def::DeviceDef>();
    g.subschema_for::<radem_core::action::Action>();
    g.take_definitions(true)
}

pub fn spec() -> Value {
    let error = json!({
        "description": "Error",
        "content": { "application/json": { "schema": {
            "type": "object",
            "properties": { "error": { "type": "object", "properties": { "code": { "type": "string" }, "message": { "type": "string" } } } }
        } } }
    });
    let mut paths = Map::new();
    for (method, path, tag, summary, req, res) in ROUTES {
        let mut op = json!({
            "tags": [tag],
            "summary": summary,
            "responses": {
                "200": res.map_or_else(
                    || json!({ "description": "OK" }),
                    |r| json!({ "description": "OK", "content": { "application/json": { "schema": schema_ref(r) } } }),
                ),
                "default": error,
            },
        });
        let params: Vec<Value> = path
            .split('/')
            .filter_map(|seg| seg.strip_prefix('{')?.strip_suffix('}'))
            .map(|name| json!({ "name": name, "in": "path", "required": true, "schema": { "type": "string" } }))
            .collect();
        if !params.is_empty() {
            op["parameters"] = Value::Array(params);
        }
        if let Some(r) = req {
            op["requestBody"] = json!({ "required": true, "content": { "application/json": { "schema": schema_ref(r) } } });
        }
        if *path == "/v1/health" {
            op["security"] = json!([]);
        }
        paths.entry(path.to_string()).or_insert_with(|| json!({}))[method] = op;
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": format!("{} API", radem_brand::NAME),
            "version": radem_brand::VERSION,
            "description": "Local control API for the mouse engine. Send `Authorization: Bearer <token>`; \
                the token is in the data folder (`token` file) or `radem token show`. Mutating endpoints accept \
                `?persist=false` for temporary changes.",
            "license": { "name": "MIT" },
        },
        "servers": [{ "url": format!("http://127.0.0.1:{}", radem_core::settings::DEFAULT_PORT) }],
        "security": [{ "bearer": [] }],
        "paths": paths,
        "components": {
            "securitySchemes": { "bearer": { "type": "http", "scheme": "bearer" } },
            "schemas": components(),
        },
    })
}

/// A tiny self-contained docs page (no CDN, works offline).
pub const DOCS_HTML: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>API docs</title>
<meta name="viewport" content="width=device-width,initial-scale=1">
<style>
body{font:15px/1.5 system-ui,sans-serif;margin:0;background:#0f1114;color:#e6e9ef}
main{max-width:920px;margin:0 auto;padding:32px 20px}
h1{font-size:22px;margin:0 0 4px}p{color:#8b93a1}
h2{font-size:15px;text-transform:uppercase;letter-spacing:.08em;color:#7cc4ff;margin:28px 0 8px}
.op{display:flex;gap:12px;padding:8px 10px;border-bottom:1px solid #2c313a}
.m{font:600 12px ui-monospace,monospace;width:58px;flex:none;text-transform:uppercase;padding-top:2px}
.get{color:#5fd39a}.post{color:#7cc4ff}.put{color:#f2c14e}.patch{color:#c49bff}.delete{color:#ff6b6b}
code{font:13px ui-monospace,Consolas,monospace}.s{color:#8b93a1}
</style></head><body><main><h1 id="t">API</h1><p id="d"></p><div id="ops"></div>
<p>Full machine-readable spec: <a style="color:#7cc4ff" href="/v1/openapi.json">/v1/openapi.json</a></p></main>
<script>
fetch('/v1/openapi.json').then(r=>r.json()).then(s=>{
 document.getElementById('t').textContent=s.info.title+' '+s.info.version;
 document.getElementById('d').textContent=s.info.description;
 const by={};
 for(const [p,ms] of Object.entries(s.paths))for(const [m,o] of Object.entries(ms))(by[o.tags[0]]??=[]).push([m,p,o.summary]);
 const root=document.getElementById('ops');
 for(const [tag,ops] of Object.entries(by)){
  const h=document.createElement('h2');h.textContent=tag;root.append(h);
  for(const [m,p,sum] of ops){const d=document.createElement('div');d.className='op';
   const a=document.createElement('span');a.className='m '+m;a.textContent=m;
   const b=document.createElement('div');const c=document.createElement('code');c.textContent=p;
   const t=document.createElement('div');t.className='s';t.textContent=sum;b.append(c,t);d.append(a,b);root.append(d);}
 }});
</script></body></html>"#;

#[cfg(test)]
mod tests {
    use super::ROUTES;
    use std::collections::BTreeSet;

    /// Every `.route(...)` in the router must be documented, and nothing else.
    #[test]
    fn spec_matches_router() {
        let src = include_str!("routes/mod.rs");
        let mut in_router = BTreeSet::new();
        for chunk in src.split(".route(").skip(1) {
            let path = chunk.split('"').nth(1).unwrap();
            let rest = &chunk[..chunk.find(".route(").unwrap_or(chunk.len())];
            let rest = &rest[..rest.find(".fallback").unwrap_or(rest.len())];
            for m in ["get", "post", "put", "patch", "delete"] {
                if rest.contains(&format!("{m}(")) {
                    in_router.insert((m.to_string(), path.to_string()));
                }
            }
        }
        // Served outside the guarded API list.
        in_router.remove(&("get".into(), "/v1/openapi.json".into()));
        in_router.remove(&("get".into(), "/docs".into()));
        let documented: BTreeSet<_> = ROUTES
            .iter()
            .map(|r| (r.0.to_string(), r.1.to_string()))
            .collect();
        let missing: Vec<_> = in_router.difference(&documented).collect();
        let extra: Vec<_> = documented.difference(&in_router).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "undocumented: {missing:?}\nnot routed: {extra:?}"
        );
    }

    #[test]
    fn components_resolve() {
        let spec = super::spec();
        let text = spec.to_string();
        for name in [
            "Profile",
            "Settings",
            "Macro",
            "Theme",
            "DeviceDef",
            "Action",
            "Bindings",
            "Api",
            "AppLink",
        ] {
            assert!(
                spec["components"]["schemas"].get(name).is_some(),
                "{name} missing"
            );
        }
        assert!(!text.contains("#/$defs/"), "all refs point at components");
    }
}
