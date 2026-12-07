//! Persisted settings (config.json) and the "start with Windows" entry.
//! Shared by the tray app and the settings window, which run as separate processes.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::reg;

const APP_DIR: &str = "VnKey";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "VnKey";
/// File name of the tray app; the settings window registers this one for autostart.
pub const MAIN_EXE: &str = "vnkey-win.exe";
pub const SETTINGS_EXE: &str = "vnkey-settings.exe";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hotkey {
    #[default]
    CtrlShift,
    AltZ,
}

impl Hotkey {
    pub fn label(self) -> &'static str {
        match self {
            Hotkey::CtrlShift => "Ctrl+Shift",
            Hotkey::AltZ => "Alt+Z",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Vietnamese on at start; the last state is kept, like UniKey.
    pub vietnamese: bool,
    /// Tone on the second vowel of "oa", "oe", "uy" (hoà, thuỷ).
    pub new_tone_style: bool,
    pub toggle_hotkey: Hotkey,
    /// Lowercase exe names (e.g. "game.exe") where Vietnamese input is always off.
    pub excluded_apps: Vec<String>,
    /// Check GitHub for a new release every 7 days and install it silently.
    pub auto_update: bool,
    /// Unix seconds of the last completed update check; 0 = never.
    pub last_update_check: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            vietnamese: true,
            new_tone_style: false,
            toggle_hotkey: Hotkey::default(),
            excluded_apps: Vec::new(),
            auto_update: true,
            last_update_check: 0,
        }
    }
}

/// True when `exe_name` is in the excluded list; case-insensitive, as Windows file names are.
pub fn is_excluded(excluded_apps: &[String], exe_name: &str) -> bool {
    excluded_apps.iter().any(|app| app.eq_ignore_ascii_case(exe_name))
}

/// Turns user input into a stored exe name: "  Game.EXE " -> "game.exe".
pub fn normalize_app_name(input: &str) -> Result<String, &'static str> {
    let name = input.trim().to_lowercase();
    if name.is_empty() {
        return Err("Nhập tên file chạy của ứng dụng, ví dụ: game.exe");
    }
    if name.contains(['\\', '/', ':']) {
        return Err("Chỉ nhập tên file (game.exe), không nhập đường dẫn.");
    }
    if !name.ends_with(".exe") || name.len() <= ".exe".len() {
        return Err("Tên ứng dụng phải kết thúc bằng .exe");
    }
    Ok(name)
}

fn config_path() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(app_data).join(APP_DIR).join("config.json"))
}

/// Old Notepad saves UTF-8 with a BOM, which serde_json rejects.
fn parse(text: &str) -> serde_json::Result<Config> {
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
}

/// Reads config.json; a missing or broken file falls back to the defaults.
pub fn load() -> Config {
    let Some(path) = config_path() else {
        return Config::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text).unwrap_or_else(|err| {
            eprintln!("Ignoring invalid {}: {err}", path.display());
            Config::default()
        }),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Config::default(),
        Err(err) => {
            eprintln!("Cannot read {}: {err}", path.display());
            Config::default()
        }
    }
}

fn save(config: &Config) -> io::Result<()> {
    let path = config_path().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is not set"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(config).map_err(io::Error::other)?;
    std::fs::write(path, text)
}

/// Read-modify-write, so the tray app and the settings window never undo each other's changes.
pub fn update(change: impl FnOnce(&mut Config)) -> io::Result<Config> {
    let mut config = load();
    change(&mut config);
    save(&config)?;
    Ok(config)
}

/// The tray app's exe: the running exe itself, or its sibling when called from the settings window.
pub fn main_exe_path() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(MAIN_EXE))
}

/// The registry Run entry is the source of truth, so a user removing it elsewhere is respected.
pub fn starts_with_windows() -> bool {
    reg::read_string(RUN_KEY, RUN_VALUE).is_some()
}

pub fn set_starts_with_windows(enabled: bool, exe: &Path) -> io::Result<()> {
    if enabled {
        reg::write_string(RUN_KEY, RUN_VALUE, &format!("\"{}\"", exe.display()))
    } else {
        reg::delete_value(RUN_KEY, RUN_VALUE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let config = parse(r#"{ "new_tone_style": true }"#).unwrap();
        assert_eq!(config, Config { new_tone_style: true, ..Config::default() });
        assert_eq!(config.toggle_hotkey, Hotkey::CtrlShift);
        assert!(config.excluded_apps.is_empty());
        assert!(config.auto_update);
        assert_eq!(config.last_update_check, 0);
    }

    #[test]
    fn parses_a_file_saved_with_a_bom() {
        let config = parse("\u{feff}{ \"vietnamese\": false }").unwrap();
        assert!(!config.vietnamese);
    }

    #[test]
    fn round_trips_through_json() {
        let config = Config {
            vietnamese: false,
            new_tone_style: true,
            toggle_hotkey: Hotkey::AltZ,
            excluded_apps: vec!["game.exe".to_string()],
            auto_update: false,
            last_update_check: 1_700_000_000,
        };
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"alt_z\""));
        assert_eq!(parse(&text).unwrap(), config);
    }

    #[test]
    fn app_names_are_normalized_and_validated() {
        assert_eq!(normalize_app_name("  Game.EXE "), Ok("game.exe".to_string()));
        assert!(normalize_app_name("").is_err());
        assert!(normalize_app_name(".exe").is_err());
        assert!(normalize_app_name("game").is_err());
        assert!(normalize_app_name(r"C:\Games\game.exe").is_err());
    }

    #[test]
    fn exclusion_ignores_case() {
        let apps = vec!["game.exe".to_string()];
        assert!(is_excluded(&apps, "Game.exe"));
        assert!(!is_excluded(&apps, "notepad.exe"));
    }
}
