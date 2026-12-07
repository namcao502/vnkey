//! Persisted settings (config.json) and the "start with Windows" entry.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::reg;

const APP_DIR: &str = "VnKey";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "VnKey";
/// File name of the tray app, used for autostart and the restart after an update.
pub const MAIN_EXE: &str = "vnkey-win.exe";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Vietnamese on at start; the last state is kept, like UniKey.
    pub vietnamese: bool,
    /// Tone on the second vowel of "oa", "oe", "uy" (hoà, thuỷ).
    pub new_tone_style: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { vietnamese: true, new_tone_style: false }
    }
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

/// Read-modify-write, so a hand edit of config.json is not overwritten by stale values.
pub fn update(change: impl FnOnce(&mut Config)) -> io::Result<Config> {
    let mut config = load();
    change(&mut config);
    save(&config)?;
    Ok(config)
}

/// The tray app's exe. Rebuilt from the folder: after a self-update current_exe() may name the *.old file.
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
        assert_eq!(config, Config { vietnamese: true, new_tone_style: true });
    }

    /// A 0.1.0 config.json still loads: fields that were dropped are ignored.
    #[test]
    fn fields_from_older_versions_are_ignored() {
        let text = r#"{ "vietnamese": false, "toggle_hotkey": "alt_z", "excluded_apps": ["game.exe"],
            "auto_update": true, "last_update_check": 0 }"#;
        assert_eq!(parse(text).unwrap(), Config { vietnamese: false, new_tone_style: false });
    }

    #[test]
    fn parses_a_file_saved_with_a_bom() {
        let config = parse("\u{feff}{ \"vietnamese\": false }").unwrap();
        assert!(!config.vietnamese);
    }

    #[test]
    fn round_trips_through_json() {
        let config = Config { vietnamese: false, new_tone_style: true };
        let text = serde_json::to_string(&config).unwrap();
        assert_eq!(parse(&text).unwrap(), config);
    }
}
