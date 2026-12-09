# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/);
versions follow [SemVer](https://semver.org/).

## [Unreleased]

## [0.1.0]: first release
### Added
- Engine: device detection and hot-plug, profiles with DPI stages, polling rate and lighting, applied on boot, replug and wake.
- Lighting auto-off when the display sleeps or after idle time.
- Button remapping with a Hypershift layer: keys, mouse, sensitivity, profile, launch, media, Windows shortcuts, text, macros.
- Macros: recording, step editor, four playback modes; panic combo Ctrl+Alt+Pause.
- Per-app profiles, and an anti-cheat guard that pauses injected input in competitive games.
- Local usage statistics (SQLite), with export.
- Local HTTP + WebSocket API with token auth, optional LAN access, OpenAPI docs, JSON Schemas; `radem` CLI.
- Studio desktop app: seven tabs, themes with a colour editor, first-run welcome, update notice.
- NSIS installer: elevated sign-in task (one UAC prompt); the uninstaller keeps your data by default.
