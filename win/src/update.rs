//! Self-update from GitHub Releases: check, download, verify SHA-256, swap the exe files.
//!
//! Uses Windows' own curl.exe and tar.exe (Windows 10 1803+) instead of an HTTPS crate,
//! so the build needs no C toolchain. Everything here blocks: call it off the hook thread.

use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

pub const REPO: &str = "namcao502/vnkey";
/// Release asset with the exe files; built and named by .github/workflows/release.yml.
pub const ZIP_ASSET: &str = "VnKey-windows-x64.zip";
pub const SUMS_ASSET: &str = "SHA256SUMS.txt";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Keeps curl/tar from flashing a console window from the tray app.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const USER_AGENT: &str = "VnKey-Updater";
const STAGING_DIR: &str = ".update-staging";
const OLD_SUFFIX: &str = ".old";
/// Files earlier versions installed that are no longer shipped (0.1.0 had a settings window).
const OBSOLETE_FILES: [&str; 1] = ["vnkey-settings.exe"];

pub type Version = (u32, u32, u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    pub zip_url: String,
    pub sums_url: String,
}

/// "v1.2.3" or "1.2.3" -> (1, 2, 3).
pub fn parse_version(tag: &str) -> Option<Version> {
    let mut parts = tag.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// Builds the release from where github.com/<repo>/releases/latest redirects to
/// (".../releases/tag/v1.2.3"); the assets sit at fixed download URLs under that tag.
pub fn release_from_redirect(location: &str) -> Result<Release, String> {
    let tag = location
        .trim()
        .rsplit_once("/releases/tag/")
        .map(|(_, tag)| tag.trim_end_matches('/'))
        .ok_or_else(|| format!("GitHub did not point to a release (got '{}')", location.trim()))?;
    let version = parse_version(tag).ok_or_else(|| format!("unexpected tag {tag}"))?;
    let url_of = |name: &str| format!("https://github.com/{REPO}/releases/download/{tag}/{name}");
    Ok(Release { version, tag: tag.to_string(), zip_url: url_of(ZIP_ASSET), sums_url: url_of(SUMS_ASSET) })
}

/// Finds the hash for `file_name` in "<sha256>  <name>" lines (sha256sum format).
pub fn expected_sha256(sums: &str, file_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == file_name).then(|| hash.to_ascii_lowercase())
    })
}

pub fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Result of a completed update run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    /// The new files are in place; the caller should restart the tray app.
    Installed(String),
}

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\VnKey";

/// A tool from System32 by full path, so a same-named file elsewhere on PATH is never run.
fn system_tool(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("System32").join(name)
}

fn run<I, A>(tool: &str, args: I) -> io::Result<Vec<u8>>
where
    I: IntoIterator<Item = A>,
    A: AsRef<std::ffi::OsStr>,
{
    let output = Command::new(system_tool(tool)).args(args).creation_flags(CREATE_NO_WINDOW).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(format!("{tool} failed ({}): {}", output.status, stderr.trim())))
    }
}

/// Makes Explorer and the Start menu drop cached icons, so a shortcut made before the exe had an
/// icon (0.1.0, 0.1.1) shows the new one. Runs in the background; a failure only leaves the old icon.
pub fn refresh_shell_icons() {
    let started = Command::new(system_tool("ie4uinit.exe")).arg("-show").creation_flags(CREATE_NO_WINDOW).spawn();
    if let Err(error) = started {
        eprintln!("ie4uinit -show failed: {error}");
    }
}

fn download(url: &str) -> io::Result<Vec<u8>> {
    let args = ["-fsSL", "--retry", "2", "--max-time", "300", "-A", USER_AGENT, url];
    run("curl.exe", args)
}

/// Asks github.com, not api.github.com: the API allows only 60 anonymous calls an hour per IP,
/// which a shared office IP runs out of (HTTP 403). The redirect is read, not followed.
pub fn fetch_latest() -> Result<Release, String> {
    let url = format!("https://github.com/{REPO}/releases/latest");
    let args = ["-sS", "--max-time", "60", "-A", USER_AGENT, "-o", "NUL", "-w", "%{redirect_url}", &url];
    let location = run("curl.exe", args).map_err(|err| format!("cannot reach GitHub: {err}"))?;
    release_from_redirect(&String::from_utf8_lossy(&location))
}

/// Downloads the release zip into `work_dir` and checks it against SHA256SUMS.txt.
pub fn download_verified(release: &Release, work_dir: &Path) -> Result<PathBuf, String> {
    let sums = download(&release.sums_url).map_err(|err| format!("cannot download {SUMS_ASSET}: {err}"))?;
    let expected = expected_sha256(&String::from_utf8_lossy(&sums), ZIP_ASSET)
        .ok_or_else(|| format!("{SUMS_ASSET} has no entry for {ZIP_ASSET}"))?;
    let zip = download(&release.zip_url).map_err(|err| format!("cannot download {ZIP_ASSET}: {err}"))?;
    let actual = sha256_hex(&zip);
    if actual != expected {
        return Err(format!("checksum mismatch for {ZIP_ASSET}: expected {expected}, got {actual}"));
    }
    std::fs::create_dir_all(work_dir).map_err(|err| err.to_string())?;
    let path = work_dir.join(ZIP_ASSET);
    std::fs::write(&path, zip).map_err(|err| err.to_string())?;
    Ok(path)
}

/// Where a replaced file goes: "x.exe.old", or a unique name if an older one is still locked.
fn backup_path(target: &Path) -> PathBuf {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let plain = target.with_file_name(format!("{name}{OLD_SUFFIX}"));
    if std::fs::remove_file(&plain).is_ok() || !plain.exists() {
        return plain;
    }
    target.with_file_name(format!("{name}.{}{OLD_SUFFIX}", unix_now()))
}

/// Moves every staged file into place, recording (target, backup) pairs for rollback.
fn swap_files(staging: &Path, install_dir: &Path, swapped: &mut Vec<(PathBuf, Option<PathBuf>)>) -> io::Result<()> {
    for entry in std::fs::read_dir(staging)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let target = install_dir.join(entry.file_name());
        let backup = if target.exists() {
            let backup = backup_path(&target);
            std::fs::rename(&target, &backup)?;
            Some(backup)
        } else {
            None
        };
        swapped.push((target.clone(), backup));
        std::fs::rename(entry.path(), &target)?;
    }
    Ok(())
}

fn rollback(swapped: &[(PathBuf, Option<PathBuf>)]) {
    for (target, backup) in swapped.iter().rev() {
        let _ = std::fs::remove_file(target);
        if let Some(backup) = backup {
            let _ = std::fs::rename(backup, target);
        }
    }
}

/// Extracts `zip` and swaps its files into `install_dir`. A running exe cannot be overwritten
/// but can be renamed, so each old file becomes *.old first; any failure restores them.
pub fn install(zip: &Path, install_dir: &Path) -> Result<(), String> {
    let staging = install_dir.join(STAGING_DIR);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|err| err.to_string())?;
    let extracted = run("tar.exe", [std::ffi::OsStr::new("-xf"), zip.as_os_str(), "-C".as_ref(), staging.as_os_str()]);
    let mut swapped = Vec::new();
    let result = extracted.and_then(|_| swap_files(&staging, install_dir, &mut swapped));
    let _ = std::fs::remove_dir_all(&staging);
    result.map_err(|err| {
        rollback(&swapped);
        format!("cannot install the update: {err}")
    })
}

/// Deletes *.old files left by a previous update and files no longer shipped;
/// ones still in use are retried at the next start.
pub fn cleanup_old_files(install_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(install_dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(OLD_SUFFIX) || OBSOLETE_FILES.contains(&name.as_str()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Checks GitHub and, when a newer release exists, installs it next to the running exe.
pub fn check_and_install() -> Result<Outcome, String> {
    let release = fetch_latest()?;
    let current = parse_version(CURRENT_VERSION).ok_or("invalid current version")?;
    if release.version <= current {
        return Ok(Outcome::UpToDate);
    }
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let install_dir = exe.parent().ok_or("exe has no folder")?;
    let work_dir = std::env::temp_dir().join("vnkey-update");
    let zip = download_verified(&release, &work_dir)?;
    install(&zip, install_dir)?;
    let _ = std::fs::remove_dir_all(&work_dir);
    // Keep "Apps & features" in step when VnKey was set up by install.ps1.
    if crate::reg::read_string(UNINSTALL_KEY, "DisplayName").is_some() {
        let version = release.tag.trim_start_matches('v');
        if let Err(err) = crate::reg::write_string(UNINSTALL_KEY, "DisplayVersion", version) {
            eprintln!("Cannot update DisplayVersion: {err}");
        }
    }
    Ok(Outcome::Installed(release.tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("0.10.0"), Some((0, 10, 0)));
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("v1.2.3.4"), None);
        assert_eq!(parse_version("v1.x.3"), None);
        assert!(parse_version("v0.10.0") > parse_version("v0.9.9"));
    }

    #[test]
    fn latest_redirect_gives_tag_and_asset_urls() {
        let release = release_from_redirect("https://github.com/namcao502/vnkey/releases/tag/v0.2.0
").unwrap();
        assert_eq!(release.version, (0, 2, 0));
        assert_eq!(release.tag, "v0.2.0");
        let base = "https://github.com/namcao502/vnkey/releases/download/v0.2.0";
        assert_eq!(release.zip_url, format!("{base}/VnKey-windows-x64.zip"));
        assert_eq!(release.sums_url, format!("{base}/SHA256SUMS.txt"));
    }

    /// Needs the network: cargo test -p vnkey-win --lib -- --ignored live_latest
    #[test]
    #[ignore]
    fn live_latest_release_resolves_and_downloads_sums() {
        let release = fetch_latest().unwrap();
        assert!(release.version >= (0, 1, 5), "{release:?}");
        let sums = download(&release.sums_url).unwrap();
        assert!(expected_sha256(&String::from_utf8_lossy(&sums), ZIP_ASSET).is_some());
    }

    #[test]
    fn missing_or_odd_redirect_is_rejected() {
        // No release yet: GitHub answers without a redirect.
        assert!(release_from_redirect("").is_err());
        assert!(release_from_redirect("https://github.com/namcao502/vnkey/releases").is_err());
        assert!(release_from_redirect("https://github.com/namcao502/vnkey/releases/tag/nightly").is_err());
    }

    #[test]
    fn sums_file_lookup() {
        let sums = "ABC123  VnKey-windows-x64.zip\r\ndef456 *install.ps1\n";
        assert_eq!(expected_sha256(sums, "VnKey-windows-x64.zip"), Some("abc123".to_string()));
        assert_eq!(expected_sha256(sums, "install.ps1"), Some("def456".to_string()));
        assert_eq!(expected_sha256(sums, "missing.zip"), None);
    }

    #[test]
    fn sha256_matches_known_value() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// Real tar.exe round trip: the old file becomes *.old, the new one takes its place.
    #[test]
    fn install_swaps_files_and_cleanup_removes_backups() {
        let root = std::env::temp_dir().join(format!("vnkey-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (source, install_dir) = (root.join("source"), root.join("install"));
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&install_dir).unwrap();
        std::fs::write(source.join("app.exe"), "new").unwrap();
        std::fs::write(source.join("readme.txt"), "added").unwrap();
        std::fs::write(install_dir.join("app.exe"), "old").unwrap();
        let zip = root.join("release.zip");
        run("tar.exe", [std::ffi::OsStr::new("-a"), "-cf".as_ref(), zip.as_os_str(), "-C".as_ref(),
            source.as_os_str(), "app.exe".as_ref(), "readme.txt".as_ref()]).unwrap();

        install(&zip, &install_dir).unwrap();
        assert_eq!(std::fs::read_to_string(install_dir.join("app.exe")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(install_dir.join("app.exe.old")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(install_dir.join("readme.txt")).unwrap(), "added");
        assert!(!install_dir.join(STAGING_DIR).exists());

        std::fs::write(install_dir.join("vnkey-settings.exe"), "obsolete").unwrap();
        cleanup_old_files(&install_dir);
        assert!(!install_dir.join("app.exe.old").exists());
        assert!(!install_dir.join("vnkey-settings.exe").exists());
        assert!(install_dir.join("app.exe").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
