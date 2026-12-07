# VnKey

A lightweight Vietnamese input method for Windows, written in Rust. It runs in the
system tray, like UniKey.

## Install

Open PowerShell (no admin needed) and run:

```powershell
irm https://github.com/namcao502/vnkey/releases/latest/download/install.ps1 | iex
```

This installs VnKey for the current user into `%LOCALAPPDATA%\Programs\VnKey`, adds a
Start menu shortcut, starts it with Windows and launches it. Quit UniKey (or any other
Vietnamese input method) first: two of them would both rewrite every key.

Requires Windows 10 version 1803 or later (for the built-in `curl.exe` and `tar.exe`).

## Use

- **Ctrl+Shift** (or **Alt+Z**, configurable) or a left click on the tray icon toggles
  Vietnamese (`V`) and English (`E`).
- Right-click the tray icon for the menu; **Cài đặt...** opens the settings window.

Typing rules ("VnKey Telex", based on Simple Telex): `s f r x j` add tones, `z` removes the
tone, `aa ee oo` give `â ê ô`, `dd` gives `đ`, and `w` gives `ă ơ ư` only after `a o u`.
`w`, `[` and `]` otherwise type themselves, which keeps English and code readable.

## Updates

VnKey checks GitHub Releases every 7 days and installs a new version by itself (turn it off
in the settings window). The download is verified against `SHA256SUMS.txt` before anything
is replaced. **Kiểm tra cập nhật** in the tray menu checks right away.

## Uninstall

Settings > Apps > VnKey > Uninstall. Your settings in `%APPDATA%\VnKey` are kept.

## Build from source

```powershell
cargo test --workspace
cargo build --release --workspace
```

The output is `target\release\vnkey-win.exe` (tray app) and `vnkey-settings.exe`.
Pushing a tag such as `v0.2.0` (matching `version` in `Cargo.toml`) builds and publishes a
release through `.github/workflows/release.yml`.

| Folder        | Contents |
|---------------|----------|
| `core`        | Typing engine, no Windows code; unit tested |
| `win`         | Tray app: keyboard hook, icon, menu, updater; shared settings code |
| `settings-ui` | Settings window (Slint), a separate process |
| `scripts`     | Installer, uninstaller and end-to-end test scripts |
