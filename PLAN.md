# radem — open-source lightweight replacement for Synapse, for Razer DeathAdder mice

> **Plan v3**, final after the grilling sessions (2026-12-08). The name is **radem** for now; change it in `brand.toml` (section 2).
> The name, logo and art avoid Razer's trademarks, and the mouse illustration is our own drawing.

---

## 0. Goals

| Goal | Target |
|---|---|
| Processes when no window is open | **1** (`radem-engine.exe`, headless, elevated, no webview, no tray) |
| Memory when no window is open | under 10 MB |
| Control surface | **everything** through a local HTTP + WebSocket API (LAN opt-in); Studio is one client of it |
| Features | profiles (DPI stages, polling rate, lighting, bindings), Hypershift, macros, per-app profiles, lighting auto-off, anti-cheat guard, usage stats, JSON themes |
| Scope | Windows 10 22H2 and 11 · general for Razer mice through JSON device definitions · `0x0098` tested |
| Priority | backend first, test-first; GUI at M5 with `/frontend-design` |
| Project | open source on GitHub (MIT), private at first |
| Today's baseline | Synapse 3 = **5 processes, ~507 MB** on your PC |

---

## 1. What the hardware can actually do (from research)

Source: OpenRazer's driver (`razerchromacommon.c`, `razercommon.h`) and its daemon (`mouse.py`).

**Device IDs** (vendor `0x1532`). The app supports all three and detects which one is plugged in:

| PID | Model | Lighting zones |
|---|---|---|
| `0x006E` | DeathAdder Essential | logo + scroll wheel |
| `0x0071` | DeathAdder Essential **White Edition** | logo + scroll wheel |
| `0x0098` | DeathAdder Essential (2021) | logo only |

**Confirmed on your PC: `VID_1532&PID_0098`, DeathAdder Essential (2021), one lighting zone (logo).**

**Facts that shape the design**
- **No onboard memory.** DPI, polling rate and lighting reset when the mouse is replugged or the PC boots. The engine must **reapply settings** on startup, when the mouse is plugged in, and when the PC wakes from sleep.
- **No hardware DPI button and no stored DPI stages.** DPI stages work in software: a button you bind to "Stage up/down/cycle" makes the engine send the new DPI to the mouse.
- **Single-colour LEDs (white).** "Colour" means brightness 0–100 plus an effect: **Static, Breathing or Off**.
- **Button remapping can't be stored on the mouse.** It has to happen in the engine (section 6).

**Protocol** (90-byte HID feature report, sent with report ID 0, so 91 bytes on Windows)

```
off  field
0    status            (0x00 on request; reply: 0x02 OK, 0x01 busy, 0x03 fail, 0x04 timeout, 0x05 not supported)
1    transaction_id    (0x3F for lighting; 0xFF for firmware/device mode; DPI/poll → verify in M0)
2-3  remaining_packets (BE, 0)
4    protocol_type     (0)
5    data_size
6    command_class
7    command_id        (bit7 = direction; 0x8x = get)
8-87 arguments[80]
88   crc               (XOR of bytes 2..87)
89   reserved
```

| Function | class/id | size | args |
|---|---|---|---|
| Set DPI | `04/05` | 7 | `[VARSTORE=1, xHi, xLo, yHi, yLo, 0, 0]`, range 100–6400 |
| Get DPI | `04/85` | 7 | `[1]` → x,y in args 1–4 |
| Set polling rate | `00/05` | 1 | `0x01`=1000, `0x02`=500, `0x08`=125 |
| Get polling rate | `00/85` | 1 | |
| Set brightness | `0F/04` | 3 | `[1, led, 0–255]`, logo LED=`0x04`, scroll LED=`0x01` |
| Get brightness | `0F/84` | 3 | `[1, led]` → args[2] |
| Static | `0F/02` | 9 | `[1, led, 0x01, 0, 0, 0x01, R, G, B]` |
| Breathing | `0F/02` | 9 | `[1, led, 0x02, 0x01, 0, 0x01, R, G, B]` |
| Off | `0F/02` | 6 | `[1, led, 0x00, 0, 0, 0]` |
| Firmware | `00/81` | 2 | |

Send/receive: send the feature report, wait about 600 µs, read the feature report back, and check that class/id match. Retry up to 5 times, 10 ms apart, if the status isn't OK or busy.

**Still to confirm on the real mouse (M0):** the exact PID, which HID interface accepts feature reports, the transaction ID for DPI and polling rate (try `0x3F`, then `0x1F`, then `0xFF`), whether brightness 0 counts as off, and the DPI step size.

---

## 2. Architecture

```
                   ┌───────────────────────────────────────────────────────────────┐
                   │          radem-engine.exe   (elevated, headless, 1 process)       │
  USB HID  ◄──────►│  Device actor ── owns the mouse; serialises every HID command  │
  Raw Input ──────►│  Stats collector (sensor deltas, clicks, wheel) → stats.db     │
                   │  State store (single source of truth) ── persists JSON files   │
                   │  Profile engine · Binding resolver · Macro runner             │
                   │  Input hook thread (WH_MOUSE_LL; WH_KEYBOARD_LL only while     │
                   │                     recording a macro)                         │
                   │  Watchers: hotplug · sleep/resume · display off · idle ·       │
                   │            foreground app · anti-cheat guard · file changes    │
                   │  HTTP + WebSocket API (axum) 127.0.0.1:<port>  [+ LAN opt-in]  │
                   └──────────────▲───────────────────────────▲────────────────────┘
                        ┌─────────┴─────────┐       ┌──────────┴─────────────────┐
                        │ radem-studio.exe    │       │ radem (CLI), curl, scripts,   │
                        │ Tauri 2, NOT      │       │ phone / other PC (LAN),     │
                        │ elevated          │       │ Stream Deck, AutoHotkey …   │
                        └───────────────────┘       └────────────────────────────┘
```

**Main decisions**
- **One API for everyone.** Studio uses exactly the same API as external apps, so the API is always complete.
- **Actor model inside the engine.** One task owns the HID device and one store owns the state; everything else sends messages to them. This rules out races between, for example, the API changing DPI while a button press changes the stage.
- **Two executables.** The engine is the only thing that stays running, and it has no webview. Studio (WebView2) exits completely when you close it. Studio runs **non-elevated**; if the engine isn't running, Studio starts it through its scheduled task, so there's no UAC prompt.
- **No tray, no DPI popup, no global keyboard hotkeys in v1.** These are dropped, to be added only if you ask later.
- **Windows-only in v1**, Windows 10 22H2 and Windows 11. `radem-proto` and `radem-core` have no Windows dependencies, so a Linux or macOS port would only need a new engine/input layer.

### Branding: change the name in one place
`brand.toml` at the repo root:
```toml
name        = "radem"          # display name (window titles, Start menu, API "server" header, README badge)
slug        = "radem"          # exe prefix, %APPDATA% folder, task name, firewall rule name
identifier  = "com.radem.app"  # Tauri bundle identifier
```
- `crates/radem-brand`'s `build.rs` reads it and generates `pub const NAME/SLUG/IDENTIFIER`. **All runtime strings come from these constants.**
- `cargo xtask rebrand` copies the values into the places that can't read them at runtime (bin names in `Cargo.toml`, `tauri.conf.json`, NSIS script, README). CI fails if they get out of sync (`cargo xtask rebrand --check`).
- Below, crate and exe names use the current slug, `radem`.

### Cargo workspace
```
razer-replacement/
├─ brand.toml
├─ Cargo.toml                     (workspace)
├─ xtask/                         rebrand, schema generation, packaging helpers
├─ crates/
│  ├─ radem-brand/    generated name constants
│  ├─ radem-proto/    report build/parse, CRC, device discovery, Transport trait (hidapi + mock),
│  │                device-definition loader (devices/*.json)
│  ├─ radem-core/     domain model: Profile, Stage, Lighting, Binding, Action, Macro, Theme, Settings,
│  │                AppLink, validation, defaults, migration, JSON Schemas (pure, no I/O)
│  ├─ radem-stats/    counters, hourly bucketing, SQLite store, queries, export
│  ├─ radem-engine/   actors, watchers, input hook, raw input, executor, macro runner, anti-cheat guard
│  ├─ radem-api/      axum router, auth, LAN/firewall, DTOs, OpenAPI (utoipa), WebSocket events
│  └─ radem-client/   typed Rust API client (CLI + Studio)
├─ apps/
│  ├─ radem-engine/   main(): single instance, logging, start-up   → radem-engine.exe
│  ├─ radem-studio/   Tauri 2 (src-tauri + ui/)                    → radem-studio.exe
│  ├─ radem-cli/      `radem dpi 1600`, `radem profile use gaming` …   → radem.exe
│  └─ radem-probe/    hardware verification / new-device helper    → radem-probe.exe
├─ devices/         built-in device definitions (*.json)
├─ themes/          built-in themes (*.json)
├─ anticheat/       built-in anti-cheat exe list (json)
├─ locales/en.json  all user-facing strings
├─ docs/            API guide, adding-a-device guide, manual test checklists, milestone reports
├─ .github/workflows/ci.yml
├─ LICENSE (MIT) · README.md · PLAN.md
```

**Main crates:** `hidapi`, `windows`, `tokio`, `axum` + `tower-http`, `utoipa`, `serde`/`serde_json`, `schemars`, `rusqlite` (bundled), `notify`, `arc-swap`, `tracing` + `tracing-appender`, `thiserror`/`anyhow`.

---

## 3. Device definitions (general across Razer mice)

Each supported mouse is one JSON file in the repo, `devices/<id>.json`. These files are built into the exe. You can also drop extra files into `%APPDATA%\radem\devices\`, which are loaded at startup and override built-ins with the same PID. That lets anyone **try a new DeathAdder or Razer model without recompiling**, and a GitHub contribution is just "one JSON file + probe output".

```jsonc
{
  "id": "deathadder-essential-2021",
  "name": "DeathAdder Essential (2021)",
  "vid": "0x1532", "pid": "0x0098",
  "status": "tested",                       // tested | community | experimental
  "dpi": { "min": 100, "max": 6400, "step": 50 },
  "pollingRates": [125, 500, 1000],
  "lighting": {
    "zones": [ { "id": "logo", "led": "0x04" } ],
    "effects": ["static", "breathing", "off"],
    "color": "fixed"                        // fixed (single colour) | rgb
  },
  "buttons": ["left","right","middle","wheelUp","wheelDown","back","forward"],
  "protocol": {
    "reportLen": 90, "interface": "auto",
    "txn": { "default": "0x3F", "dpi": "0x3F", "poll": "0x3F", "firmware": "0xFF" },  // confirmed in M0
    "brightness": "extended",               // extended (0x0F) | standard (0x03)
    "effects":    "extended"
  },
  "image": "deathadder"                     // which illustration Studio draws
}
```

v1 ships `0x0098` as **tested**, and `0x006E` and `0x0071` as **experimental**, built from OpenRazer's documentation. Other models can be added the same way later.

---

## 4. Data & files

```
%APPDATA%\radem\
  settings.json          app settings (below)
  profiles\<id>.json     one file per profile  (shareable)
  macros\<id>.json       one file per macro    (shareable)
  themes\<id>.json       user themes (built-ins are copied here as read-only references)
  devices\*.json         optional user device definitions
  anticheat.json         user overrides of the anti-cheat list
  stats.db               SQLite usage statistics
  api-token              random 256-bit token (ACL: your user account only)
  backups\               rolling backups of the JSON files before migrations/imports (last 10)
  logs\                  rolling logs (7 days)
```

**settings.json**
```jsonc
{
  "version": 1,
  "activeProfile": "productive",
  "fallbackProfile": "productive",
  "startWithWindows": true,
  "activeTheme": "graphite-ice",
  "api": { "port": 29821, "lan": { "enabled": false } },
  "stats": { "enabled": true, "perApp": true },
  "updates": { "checkDaily": true },
  "appLinks": [ { "exe": "code.exe", "profile": "productive" } ],
  "language": "en"
}
```

**profiles/<id>.json**
```jsonc
{
  "version": 1, "id": "productive", "name": "Productive", "icon": "💼",
  "device": "deathadder-essential-2021",
  "performance": {
    "pollingRate": 1000,
    "stages": [ { "x": 400 }, { "x": 800 }, { "x": 1600 }, { "x": 3200 }, { "x": 6400 } ],
    "activeStage": 2,
    "stagesEnabled": true
  },
  "lighting": {
    "zones": { "logo": { "effect": "static", "brightness": 100 } },
    "linkZones": true,
    "offWhenDisplayOff": true,
    "offWhenIdleMinutes": null
  },
  "bindings": {
    "standard":   { "middle":  { "type": "shortcut", "id": "switchApps" },
                    "back":    { "type": "keys", "keys": ["Ctrl","V"], "mode": "tap" },
                    "forward": { "type": "keys", "keys": ["Ctrl","C"], "mode": "tap" } },
    "hypershift": { "middle":  { "type": "shortcut", "id": "thisPC" } }
  }
}
```

Rules for these files:
- `activeStage` and `activeProfile` are **remembered** across restarts, including when the stage was changed with a mouse button.
- A missing binding means "Default".
- `stage.y` is optional; when it's missing, Y uses the same value as X.
- Unknown keys are kept rather than dropped.
- Migration is `vN → vN+1`, with a backup taken first.
- JSON Schemas are generated, so VS Code can autocomplete and validate the files.
- **Hand-editing is supported.** The engine watches the files, validates them and applies them live. If a file is invalid, it keeps the last good state and reports the error through the API.

**Default presets:** none for now. You'll send your Razer screenshots later and I'll convert them into profile files.

---

## 5. Engine runtime behaviour

1. **Startup:**
   - single-instance mutex
   - load and validate the files (restore from backup if one is corrupt)
   - load device definitions
   - start the API
   - open the device and apply the active profile, then verify by reading it back
2. **Hotplug:** `RegisterDeviceNotification` (HID interface GUID) on a message-only window. When the mouse appears, wait about 300 ms and reapply. When it disappears, set `connected=false`; the hooks stay installed but idle.
3. **Sleep and wake:** on `PBT_APMRESUMEAUTOMATIC`, reapply.
4. **Lighting auto-off:**
   - `GUID_CONSOLE_DISPLAY_STATE` turns the LEDs off when the display goes off.
   - Idle: poll `GetLastInputInfo` every 5 s and turn off after the set time.
   - These are temporary overrides; restore on input.
5. **Per-app profiles:** `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` maps the window to its exe name, then through `appLinks` to a profile. When no app matches, the engine returns to the profile you chose manually.
6. **Anti-cheat guard:** when the focused exe is on the anti-cheat list (built-in `anticheat/list.json` + your `anticheat.json` overrides):
   - **paused:** button remaps, macros, and API actions that inject input
   - **still applied:** DPI, polling rate, lighting and profile switches
   - an `inputGuard.engaged` event is sent
   - the built-in list covers Riot Vanguard, FACEIT, ESEA, EasyAntiCheat and BattlEye titles, Ricochet and similar; it's maintained in the repo
7. **Persist vs transient:** every API change is either saved (the default) or `?persist=false`, live only, which is used for slider previews and scripts.
8. **Autostart elevated:** a Task Scheduler logon task with "Run with highest privileges". Studio registers or unregisters it, and starts the engine through it.
9. **Not a Windows Service.** Services can't hook or inject input on the user's desktop.
10. **Update notice:** at most once a day, a GET to GitHub Releases' latest version. If there's a newer version, an `update.available` event is sent and Studio shows a banner. **Nothing is downloaded or installed automatically.** Can be turned off.
11. **No telemetry.** Nothing leaves the PC except the update check and API traffic you enable.

---

## 6. Hardware layer (`radem-proto`)

- `discover()`: lists VID `1532` HID devices, matches them to device definitions, finds the interface that accepts a 91-byte feature report, and returns `Device { def, path }`.
- `Device::send(cmd)`: builds the report and CRC, `send_feature_report`, waits about 600 µs, `get_feature_report`, validates class/id/status, retries 5 times with 10 ms backoff. Errors are typed: `Disconnected`, `Busy`, `NotSupported`, `Timeout`, `Io`.
- Typed API: `set_dpi`, `dpi`, `set_poll_rate`, `poll_rate`, `set_brightness`, `brightness`, `set_effect`, `firmware`. The device definition decides which command variant and transaction ID to use.
- **Coalescing queue:** during a burst (such as a slider drag), only the latest value per (command, zone) is sent.
- **`MockTransport`**: a simulated mouse with state and replies, used in tests.
- **radem-probe.exe:**
  - lists every Razer interface
  - reads firmware, DPI, polling rate and brightness
  - tries the possible transaction IDs
  - prints a ready-to-commit device JSON

  It's also the tool for contributors adding a new mouse.

---

## 7. Input: remapping, Hypershift, macros

**Buttons:** `left`, `right`, `middle`, `wheelUp`, `wheelDown`, `back` (X1), `forward` (X2), as listed in the device definition. `left` is locked in the Standard layer so you can't lock yourself out; it can be remapped in Hypershift.

**How it works**
- A dedicated hook thread runs `WH_MOUSE_LL`. The callback only does constant-time work: look up the binding in an `arc-swap` snapshot, then pass the event through or swallow it and queue it. Windows removes hooks that respond too slowly, so the callback never blocks.
- An executor runs actions with `SendInput`. Every injected event is tagged in `dwExtraInfo` and the hook ignores tagged events, so remaps can't loop.
- **Down/up pairing:** each button-down records exactly what was pressed, and the matching button-up releases exactly that, even if the profile or layer changed in between. This prevents stuck keys.
- **Hypershift:** while the bound button is held, the Hypershift layer is active. A button with no Hypershift binding falls back to its Standard binding.
- **Panic:** Ctrl+Alt+Pause (a fixed safety combo, not a customisable hotkey) and `POST /v1/panic` both release every key we pressed, stop all macros and pause remapping.
- The hook is global. That's fine because you have only one mouse; this is documented as a known limitation.

**Action types**

| Type | Details |
|---|---|
| `default` | the button's normal function |
| `keys` | key or combo, `mode: tap` (press and release) or `hold` (held while the button is held) |
| `mouse` | left, right, middle, back, forward, double-click, scroll up/down/left/right |
| `sensitivity` | stage up, stage down, cycle, set stage N, clutch (hold for X DPI, release to restore) |
| `profile` | next, previous, specific |
| `launch` | program (with arguments), folder, URL |
| `media` | play/pause, next, previous, volume up/down, mute |
| `shortcut` | This PC, Task View, Show desktop, Switch apps, Copy, Cut, Paste, Undo, Redo, Screenshot, Lock, Run, Settings, Emoji panel |
| `text` | types a Unicode string |
| `macro` | runs a macro |
| `hypershift` | hold to activate the Hypershift layer |
| `disable` | button does nothing |

**Macros (v1)**
- **Recording** through the API: a temporary `WH_KEYBOARD_LL` hook captures key down/up, mouse buttons and delays. The hook is removed when recording stops.
- **Steps:** `keyDown`, `keyUp`, `keyTap`, `mouseDown`, `mouseUp`, `click`, `scroll`, `delay`, `text`, `moveBy`/`moveTo`.
- **Playback modes:** `once`, `repeat{count}`, `whileHeld` (loops while the button is held), `toggle` (press to start, press again to stop).
- **Delays:** `recorded`, `fixed{ms}` or `none`.
- **Runner:** each run has a cancellation token. Stopping a macro always releases every key it holds. Only one instance of each macro runs at a time, and there's a limit on how many macros run in parallel.

---

## 8. Usage statistics (local only)

**What's tracked (mouse only, never the keyboard)**
- clicks for each button
- wheel steps, up and down separately
- **distance in metres**, from Raw Input sensor counts ÷ the DPI active at the time, using only our mouse's device handle
- active minutes
- time spent in each DPI stage and each profile
- triggers of each remap and each macro
- peak clicks per second

**Per-app breakdown** uses exe names only, never window titles. It can be turned off (`stats.perApp`).

**Storage:**
- counters are kept in memory and written to `stats.db` (SQLite) **every 5 minutes** and on shutdown
- rows are hourly buckets keyed by (hour, profile, app)
- kept forever, roughly 5 MB per year

**Access**
- `GET /v1/stats?from&to&groupBy=hour|day|week|month|app|profile|button|stage`
- `GET /v1/stats/summary`: today, this week, all time
- WebSocket `stats.tick` every second (clicks per second, distance today)
- `GET /v1/stats/export?format=csv|json`
- `DELETE /v1/stats`, which requires `?confirm=true`
- Studio gets a **Stats** tab
- **No click heatmap.**

**On by default.** Can be switched off and all history deleted.

---

## 9. API (`radem-api`)

### Transport & security
- **Local:** always listens on `127.0.0.1:<port>`. The port (default **29821**, chosen outside WSL mirrored-networking's reserved range 44620–48715 and the Windows dynamic range 49152+) is set in Settings. A port change restarts the server live. If the new port is taken, the engine keeps the old port and returns an error.
- **LAN (opt-in, off by default):** when enabled, the engine also listens on `0.0.0.0:<port>` and creates a Windows Firewall rule **for Private networks only**, which is removed when LAN is disabled. Plain HTTP in v1. No mDNS discovery (you type the PC's IP).
- **Auth:** `Authorization: Bearer <token>` on every endpoint except `/v1/health`. LAN requests always need the token. `radem token show|rotate`.
- **Browser protection:**
  - requests with an `Origin` header that isn't allowlisted are rejected
  - the `Host` header must be localhost, 127.0.0.1 or the machine's LAN IP or hostname (blocks DNS rebinding)
  - no permissive CORS
- Errors look like `{ "error": { "code": "DEVICE_DISCONNECTED", "message": "…" } }` with proper HTTP status codes.
- The OpenAPI 3.1 spec is at `/v1/openapi.json`, with offline docs at `/docs`.

### Endpoints (v1)

| Area | Endpoints |
|---|---|
| Health/status | `GET /v1/health` · `GET /v1/status` |
| Device | `GET /v1/device` · `POST /v1/device/reapply` · `GET /v1/devices/definitions` |
| Profiles | `GET/POST /v1/profiles` · `GET/PUT/PATCH/DELETE /v1/profiles/{id}` · `POST /v1/profiles/{id}/activate` · `…/duplicate` · `POST /v1/profiles/next` · `…/previous` · `GET /v1/profiles/{id}/export` · `POST /v1/profiles/import` |
| DPI & stages | `GET/PUT /v1/dpi` · `PUT /v1/dpi/stage` · `POST /v1/dpi/stage/up` · `…/down` · `PUT /v1/profiles/{id}/stages` |
| Polling | `GET/PUT /v1/polling` |
| Lighting | `GET /v1/lighting` · `PUT /v1/lighting/{zone}` · `POST /v1/lighting/off` · `…/on` |
| Bindings | `GET /v1/profiles/{id}/bindings` · `PUT/DELETE /v1/profiles/{id}/bindings/{layer}/{button}` |
| Actions | `POST /v1/actions/execute` (run any action now) |
| Macros | `GET/POST /v1/macros` · `GET/PUT/DELETE /v1/macros/{id}` · `POST /v1/macros/{id}/run` · `…/stop` · `POST /v1/macros/record/start` · `…/stop` |
| Input | `POST /v1/remap/pause` · `…/resume` · `POST /v1/panic` |
| Apps | `GET/POST /v1/app-links` · `PUT/DELETE /v1/app-links/{exe}` · `GET /v1/apps/running` · `GET/PUT /v1/anticheat` |
| Stats | see section 8 |
| Settings | `GET/PATCH /v1/settings` · `POST /v1/settings/autostart` · `PUT /v1/settings/api` (port, LAN) |
| Themes | `GET/POST /v1/themes` · `GET/PUT/DELETE /v1/themes/{id}` · `PUT /v1/themes/active` |
| Engine | `POST /v1/engine/shutdown` · `GET /v1/logs?tail=N` · `GET /v1/update` |
| Events | `GET /v1/events` (WebSocket, with topic subscription) |

Mutating endpoints accept `?persist=false` for transient changes.

**Events:** `device.connected`, `device.disconnected`, `profile.activated`, `profile.updated`, `dpi.changed`, `stage.changed`, `lighting.changed`, `lighting.autoOff`, `macro.started`, `macro.stopped`, `macro.recordStep`, `remap.paused`, `inputGuard.engaged`, `foreground.changed`, `stats.tick`, `theme.changed`, `config.reloaded`, `config.invalid`, `update.available`, `error`. There's also an opt-in `button.pressed` stream.

---

## 10. Themes (JSON-driven)

- Theme files are validated against a JSON Schema.
- **Tokens:**
  - colours: `bg`, `surface1`, `surface2`, `border`, `text`, `textMuted`, `accent`, `accentContrast`, `hypershift`, `success`, `warning`, `danger`, `ledGlow`
  - plus `radius` and `font.ui` / `font.mono`
- The engine serves the themes and watches the folder, so editing a file updates the open window live through the `theme.changed` event.
- **Settings → Appearance:** presets, *Duplicate to edit*, a colour picker for each token, a live preview, a WCAG contrast warning, import/export and reset.
- **Built-in presets:** Graphite Ice (default), Porcelain (light), Ember, Mint Terminal, Midnight Violet, OLED Black, High Contrast. The final palettes will be set with `/frontend-design` at M5.

---

## 11. Studio (GUI): structure fixed now, visuals at M5 with `/frontend-design`
- **Tabs:** Buttons · Sensitivity · Lighting · Macros · Apps · Stats · Settings. Profiles are in a left rail.
- Every control calls the API, with live previews using `persist=false`. Changes apply instantly with Undo; there's no Save/Cancel step.
- **States to design:** mouse disconnected, engine not running, config invalid, anti-cheat guard engaged, update available, first run.
- **Stack:** Tauri 2 + Vite + Svelte 5 + TypeScript. The TypeScript API client is generated from the OpenAPI spec. All text comes from `locales/en.json`.

---

## 12. Milestones

I'll work through **all milestones in order without stopping**. At the end of each one, I commit and write a report to `docs/reports/M<n>.md` and post a summary to you. The report covers what was built, test results, what's known to be missing, and any **manual tests I need you to do**. I only pause when a step needs you (a physical mouse action, visual checks). **No UAC prompts until M7.** Until then the engine runs non-elevated, with Razer still installed; only Razer's user-level apps are closed for hardware tests.

| # | Deliverable | Done when |
|---|---|---|
| **M0** | git init, `brand.toml`, workspace skeleton, CI; `radem-probe.exe` (**Razer stays installed; no UAC**) | The probe confirms the interface, transaction IDs and DPI step; `devices/deathadder-essential-2021.json` is committed |
| **M1** | `radem-proto` + `radem-core` (models, validation, schemas, migration, device loader) | Unit tests green; all protocol commands pass against the mock; the probe's read and write tests pass on your mouse |
| **M2** | Engine core: device actor, store and files, hotplug, sleep/resume, auto-off, elevated autostart task | Settings apply on boot, replug and wake; 1 process, under 10 MB |
| **M3** | API + WebSocket + OpenAPI + token + LAN/firewall + `radem` CLI | Every endpoint is covered by integration tests (mock device); curl and CLI work |
| **M4** | Input: hook, executor, all actions, Hypershift, macros (record and play), panic, per-app profiles, anti-cheat guard; **stats** (raw input, SQLite) | Stress test: 10k clicks, no stuck keys; remaps work in admin windows; stats match a manual count |
| **M5** | Studio GUI (`/frontend-design`) + theme system and editor | Every feature can be used from the GUI |
| **M6** | Your Razer presets imported, NSIS installer and uninstaller (asks to keep data, default Keep), first-run flow, README, docs, update notice | Install, reboot, everything works; uninstall is clean |
| **M7** | **Deploy (with you, UAC prompts):** ~~remove Razer completely~~ (done early, 2026-12-08, `scripts/uninstall-razer.ps1`); install radem; elevated autostart task; LAN firewall rule; full manual test pass on plain drivers | Razer is gone (0 processes, no drivers); everything works elevated after a reboot |

**Build flow:** the code is at `D:\razer-replacement`. I build and test with the Windows toolchain through WSL interop (`cmd.exe /c cargo …`, cargo 1.100.0).

---

## 13. Testing (test-first, using the `tdd` skill)
- **Test-first (red → green → refactor)** for everything that can be tested:
  - **proto:** byte-exact reports and CRC checked against OpenRazer's examples, retry and error mapping, coalescing
  - **core:** validation, migration, binding resolution, stage logic
  - **stats:** bucketing and queries
  - **engine:** a fake clock for macro timing, down/up pairing, the anti-cheat guard
  - **API:** integration tests over real HTTP against the mock device and a fake input injector
- **API contract:** an OpenAPI snapshot test.
- **CI:** GitHub Actions on `windows-latest` runs fmt, clippy (warnings are errors), tests and the rebrand check.
- **Manual checklists** (`docs/testing/M<n>.md`) for real hardware, hooks, UAC, sleep/wake and admin windows. **You run these when I ask**, and I record the results in the milestone report.

## 14. Release & project hygiene
- MIT license. The repo is private at first, public later. Protocol code is written from documented facts, not copied from OpenRazer's GPL code; the README credits OpenRazer.
- v1 is **unsigned**, and the README explains the SmartScreen warning. SignPath's free signing for open-source projects can come later.
- Conventional commits, a `CHANGELOG.md`, and an NSIS installer attached to GitHub Releases.
- `docs/adding-a-device.md`: probe your mouse → write the JSON → open a PR.
