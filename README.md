# xyz

A small, open-source replacement for Razer Synapse on Windows. It runs one background
engine (about 10 MB) with no account, no cloud and no telemetry, plus a settings window
you only open when you want to change something.

![Buttons tab](docs/screenshots/buttons.png)

## What it does
- **Profiles:** DPI stages (1–5, X/Y optional), polling rate, lighting and button actions per profile, with quick import and export.
- **Per-app profiles:** a profile switches in when its app is in front.
- **Buttons:**
  - remap any button except the Standard left click: keys and combos (tap or hold), mouse functions, DPI stage and sniper clutch, profile switching, launching programs, media keys, Windows shortcuts, typing text, and macros
  - **Hypershift:** a second layer while you hold a button
- **Macros:** record or build them step by step; play once, N times, while held, or toggled.
- **Lighting:** static, breathing or off with brightness, and automatic off when the display sleeps or the PC is idle.
- **Anti-cheat guard:** while a known competitive game is focused, remaps and macros pause, so no injected input ever reaches the game. DPI and lighting still work.
- **Usage statistics, kept on this PC only:** clicks, distance, active time, per button, app and profile.
- **Local API:**
  - HTTP and WebSocket, so other programs, scripts, Stream Deck and the like can control everything
  - [OpenAPI docs](docs/api.md) are served by the engine at `/docs`
  - token-protected; LAN access is opt-in
- **Themes:** 7 built-in, plus your own as JSON files with a colour editor.
- **Command line:** `xyz status`, `xyz dpi 1600`, `xyz profile use game`, `xyz events`, and more.

**Supported mice:** DeathAdder Essential (2021, PID 0x0098; tested). Other Razer mice use the same protocol and
need only a small JSON file: see [adding a device](docs/adding-a-device.md).

## Install
1. Download the installer from Releases and run it.
2. Choose **for anyone using this computer** (recommended, `C:\Program Files\xyz`) or **only for me** (`%LOCALAPPDATA%\xyz`). Windows asks once for admin rights either way: the installer registers a sign-in task that starts the engine with the rights it needs, so remaps also work in admin windows, without a UAC prompt at every boot. Studio itself always runs without admin rights.
3. Close Razer Synapse first, or uninstall it. Two programs talking to the mouse at once fight each other.

The installer is **not code-signed** yet, so Windows SmartScreen may say "Windows protected your PC".
Click *More info → Run anyway*. The source and build scripts are all here if you'd rather build it yourself.

**Uninstall:** use *Settings → Apps*. Your profiles are kept unless you tick "Delete the application data".

## Where things are
| What | Where |
|---|---|
| Settings, profiles, macros, themes, token | `%APPDATA%\xyz\` (plain JSON; edit while running, changes apply live) |
| Statistics | `%APPDATA%\xyz\stats.db` (SQLite) |
| Logs | `%LOCALAPPDATA%\xyz\logs\` |
| API | `http://127.0.0.1:29821`; the token is in `%APPDATA%\xyz\token` |

## Privacy
Nothing leaves your PC except:
- **the once-a-day update check**, which you can turn off: a single request to GitHub's releases API that only *shows* a notice and never downloads anything
- **API traffic**, if you turn LAN access on

## Build
You need Windows, Rust (stable), Node 20+ and `cargo install tauri-cli`.
```
cargo test --workspace                       # all tests (a simulated mouse; your real one is not touched)
cd apps\xyz-studio && npm install && cargo tauri build   # → target\release\bundle\nsis\*.exe
```
To work on the UI without a mouse, run `cargo run -p xyz-api --example mock_engine`, then `npm run dev`, and open
`http://localhost:1420/?base=http://127.0.0.1:29822&token=mock-token-0123456789abcdef`.

**Renaming the app:** edit `brand.toml`, then run `cargo xtask rebrand`. CI checks this with `cargo xtask rebrand --check`.

## Credits
The USB protocol facts come from the documentation and findings of the [OpenRazer](https://openrazer.github.io/) project.
This is an independent implementation, not affiliated with or endorsed by Razer Inc.
"Razer", "DeathAdder" and "Synapse" are trademarks of Razer Inc., used here only to say what hardware this works with.

## License
MIT. See [LICENSE](LICENSE).
