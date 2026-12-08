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

- **Ctrl+Shift** or a left click on the tray icon toggles Vietnamese (`V`) and English (`E`).
- Right-click the tray icon for the menu: tone style (hòa / hoà), start with Windows,
  check for updates, exit. Settings are kept in `%APPDATA%\VnKey\config.json`.

Typing rules ("VnKey Telex", based on Simple Telex): `s f r x j` add tones, `z` removes the
tone, `aa ee oo` give `â ê ô`, `dd` gives `đ`, and `w` gives `ă ơ ư` only after `a o u`.
`w`, `[` and `]` otherwise type themselves, which keeps English and code readable.
Doubling a mark key types it as a letter (`mapss` = `maps`; type it three times for a double
letter: `cofffee` = `coffee`). A word that cannot be Vietnamese is put back as typed
(`analysis`, not `ânlysis`), and
Backspace over the space after a word lets you keep adding marks to it (`thí ` + Backspace + `f` = `thì`).
Press Esc right after a word to get back the keys you typed (`mĩ` + Esc = `mix`), for English
words that happen to be Vietnamese syllables. Spelling checks follow UniKey's.

## Updates

Choose **Kiểm tra cập nhật** in the tray menu. If GitHub has a newer release, VnKey
downloads it, verifies it against `SHA256SUMS.txt`, replaces its files and restarts. It never
checks on its own.

## Uninstall

Settings > Apps > VnKey > Uninstall. Your settings in `%APPDATA%\VnKey` are kept.

## Build from source

```powershell
cargo test --workspace
cargo build --release --workspace
```

The output is `target\release\vnkey-win.exe`.
Pushing a tag such as `v0.2.0` (matching `version` in `Cargo.toml`) builds and publishes a
release through `.github/workflows/release.yml`.

| Folder        | Contents |
|---------------|----------|
| `core`        | Typing engine, no Windows code; unit tested |
| `win`         | Tray app: keyboard hook, icon, menu, settings, updater |
| `scripts`     | Installer, uninstaller and end-to-end test scripts |
