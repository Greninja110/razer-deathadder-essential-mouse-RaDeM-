# RaDeM

**RaDeM** (**Ra**zer **De**athAdder **M**ouse) is a small, open-source replacement for Razer Synapse on Windows,
made for the **Razer DeathAdder Essential**.

Synapse 3 runs five background processes and uses about 500 MB of RAM to change a mouse's DPI.
RaDeM runs **one background engine of about 10 MB**, with no account, no cloud and no telemetry.
Its settings window, **Studio**, only runs while you have it open.

![The Buttons tab](docs/screenshots/buttons.png)

## Features
- **Profiles:**
  - DPI stages (1–5, with separate X/Y if you want), polling rate, lighting and button actions in each profile
  - import and export as JSON
- **Per-app profiles:** a profile switches in automatically when its app is in front.
- **Button remapping**, for every button except the Standard-layer left click (so you can never lock yourself out):
  - keyboard keys and combos (tap or hold), mouse functions, double click
  - DPI stage up/down/cycle and a "sniper" clutch, profile switching
  - launching programs, folders or websites, media keys, 17 Windows shortcuts (Switch Apps, Copy, Paste, This PC, …)
  - typing text, macros
  - **Hypershift:** a second layer while you hold a chosen button
  - **live feedback:** press a button on the mouse and it lights up in Studio
- **Macros:** record them or build them step by step; play once, N times, while held, or toggle on/off.
- **Lighting:** static, breathing or off, with brightness. It can switch off automatically when the display sleeps or the PC is idle.
- **Anti-cheat guard:** while a known competitive game is focused (Valorant, CS2, Fortnite, …), remaps and macros pause, so no injected input ever reaches the game. DPI and lighting keep working.
- **Panic combo:** **Ctrl+Alt+Pause** releases everything and pauses remapping.
- **Usage statistics, kept on your PC only:** clicks, distance moved, active time, by button, app and profile. Export to CSV or JSON.
- **Local API:**
  - HTTP and WebSocket, so scripts, Stream Deck and the like can control everything Studio can
  - token-protected; LAN access is opt-in
  - interactive docs served at `/docs`
- **Themes:** 7 built-in, plus your own as JSON files, with a colour editor.
- **Command line:** `radem status`, `radem dpi 1600`, `radem profile use game`, `radem events`, …

## Supported mice
| Mouse | USB ID | Status |
|---|---|---|
| DeathAdder Essential (2021) | 1532:0098 | Tested |
| DeathAdder Essential | 1532:006E | Experimental |
| DeathAdder Essential (White Edition) | 1532:0071 | Experimental |

Most Razer mice speak the same protocol. Adding one takes a small JSON file: see [adding a device](docs/adding-a-device.md).

## Install
1. Download `RaDeM_x.y.z_x64-setup.exe` from [Releases](https://github.com/Greninja110/razer-deathadder-essential-mouse-RaDeM-/releases) and run it.
2. Choose **for anyone using this computer** (recommended, `C:\Program Files\RaDeM`) or **only for me**.
3. Accept the one admin (UAC) prompt. It registers a sign-in task that starts the engine with the rights it needs, so remaps also work inside admin windows, with no prompt at each boot. Studio itself never runs as admin.

The installer isn't code-signed yet, so Windows SmartScreen may say *"Windows protected your PC"*.
Click **More info → Run anyway**, or build it yourself (below).

**Uninstall:** use *Settings → Apps*. Your profiles are kept unless you tick *"Delete the application data"*.

### Coming from Razer Synapse? Read this
- **Uninstall Synapse first.** Two programs talking to the mouse at once fight over it.
  `scripts/uninstall-razer.ps1` removes Synapse completely, including its drivers and the auto-reinstall (run it as admin).
- **Side buttons or the wheel click do nothing after removing Synapse?** Synapse writes your last profile *into the
  mouse*. Any binding that needed Synapse (Copy, Paste, Switch Apps, …) is stored as "off", so the button sends nothing
  at all once Synapse is gone. Restore the factory buttons once with the probe tool:
  ```
  cargo run -p radem-probe -- --read-buttons     # shows what the mouse has stored (read-only)
  cargo run -p radem-probe -- --reset-buttons    # wheel click, back and forward → normal mouse buttons
  ```
  After that, RaDeM does all remapping in software, and your profiles control the buttons.

## Where things are
| What | Where |
|---|---|
| Settings, profiles, macros, themes, API token | `%APPDATA%\radem\` (plain JSON; edit while running, changes apply live) |
| Statistics | `%APPDATA%\radem\stats.db` (SQLite) |
| Logs | `%LOCALAPPDATA%\radem\logs\` |
| API | `http://127.0.0.1:29821`, token in `%APPDATA%\radem\token`, docs at `http://127.0.0.1:29821/docs` |

## Using the API
```powershell
$t = Get-Content "$env:APPDATA\radem\token"
$h = @{ Authorization = "Bearer $t" }
Invoke-RestMethod http://127.0.0.1:29821/v1/status -Headers $h
Invoke-RestMethod http://127.0.0.1:29821/v1/dpi -Method Put -Headers $h -ContentType application/json -Body '{"x":1600}'
```
See [docs/api.md](docs/api.md) for authentication, LAN access, live events and every endpoint.

## Privacy
Nothing leaves your PC except:
- **the once-a-day update check**, which you can turn off in Settings. It's a single request to GitHub's releases API, and it only *shows* a notice; nothing is downloaded or installed.
- **API traffic**, if you enable LAN access.

## Building from source
You need Windows 10/11, [Rust](https://rustup.rs) (stable), [Node.js](https://nodejs.org) 20+ and the Tauri CLI
(`cargo install tauri-cli --version "^2"`).

```powershell
git clone https://github.com/Greninja110/razer-deathadder-essential-mouse-RaDeM-.git
cd razer-deathadder-essential-mouse-RaDeM-
cargo test --workspace                     # all tests run against a simulated mouse

cd apps\radem-studio
npm install
cargo tauri build                          # → target\release\bundle\nsis\RaDeM_*_x64-setup.exe
```

### Developing
Studio in dev mode (live reload) needs a dev engine that allows the dev window's origin:
```powershell
# terminal 1 (stop an installed engine first: & "C:\Program Files\RaDeM\radem.exe" shutdown)
$env:RADEM_DEV_ORIGIN = "http://localhost:1420"
cargo run -p radem-engine-app

# terminal 2
cd apps\radem-studio
cargo tauri dev
```
To work on the UI without a mouse, run `cargo run -p radem-api --example mock_engine` (a simulated DeathAdder with sample
data on port 29822). Then run `npm run dev` and open
`http://localhost:1420/?base=http://127.0.0.1:29822&token=mock-token-0123456789abcdef`.

### Project layout
| Path | What |
|---|---|
| `crates/radem-proto` | The Razer USB protocol: 90-byte reports, typed commands, device definitions |
| `crates/radem-core` | Data model: profiles, actions, macros, settings, themes, validation, JSON Schemas |
| `crates/radem-engine` | The engine: device actor, hot-plug, remapping, macros, anti-cheat guard, Windows hooks |
| `crates/radem-api` | Local HTTP + WebSocket API, OpenAPI spec |
| `crates/radem-stats` | Usage statistics (SQLite) |
| `crates/radem-client` | Rust client for the API |
| `apps/radem-engine` | The background engine executable |
| `apps/radem-studio` | The settings app (Tauri 2 + Svelte 5) |
| `apps/radem-cli` | The `radem` command-line tool |
| `apps/radem-probe` | Hardware probe: reads (and optionally resets) what a mouse supports and stores |
| `devices/`, `themes/`, `anticheat/`, `schemas/` | Device definitions, built-in themes, the anti-cheat game list, JSON Schemas |

**Renaming the app:** every user-visible name comes from `brand.toml`. Edit it, then run `cargo xtask rebrand`.

## Credits
The USB protocol facts come from the [OpenRazer](https://openrazer.github.io/) project's documentation. The onboard
button-assignment commands come from public notes by [razerctl](https://github.com/Dromares/razerctl) and
[MacRazer](https://github.com/SorcRR/MacRazer/issues/149). RaDeM is an independent implementation and is
**not affiliated with or endorsed by Razer Inc.** "Razer", "DeathAdder" and "Synapse" are trademarks of Razer Inc.,
used here only to say which hardware this works with.

## License
[MIT](LICENSE)
