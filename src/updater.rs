//! Background GitHub Releases version checking and Windows binary self-replacement.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

use anyhow::{Context, Result, anyhow, bail};
use semver::Version;
use serde::Deserialize;

/// Current application version from `Cargo.toml`.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/pntech-dev/Plinth/releases/latest";
const RELEASE_ASSET_NAME: &str = "plinth-windows-x64.zip";

/// Status of the background update check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        asset_url: Option<String>,
    },
    Failed(String),
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

/// Spawns a background thread to check GitHub Releases for a newer version.
#[must_use]
pub fn spawn_update_check(ctx: egui::Context) -> Receiver<UpdateStatus> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let status = match check_latest_release() {
            Ok(s) => s,
            Err(err) => UpdateStatus::Failed(err.to_string()),
        };
        let _ = tx.send(status);
        ctx.request_repaint();
    });
    rx
}

/// Spawns a background thread to download `plinth-windows-x64.zip`, replace `plinth.exe`, and restart.
#[must_use]
pub fn spawn_install_update(asset_url: String, ctx: egui::Context) -> Receiver<Result<()>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = download_and_replace_binary(&asset_url);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Compares a GitHub release tag (e.g. `"v0.2.0"`) against `current_version`.
pub fn is_newer_version(tag_name: &str, current_version: &str) -> Result<bool> {
    let remote = Version::parse(tag_name.trim_start_matches('v'))
        .with_context(|| format!("invalid remote SemVer tag '{tag_name}'"))?;
    let local = Version::parse(current_version.trim_start_matches('v'))
        .with_context(|| format!("invalid local SemVer '{current_version}'"))?;
    Ok(remote > local)
}

fn check_latest_release() -> Result<UpdateStatus> {
    let response = ureq::get(LATEST_RELEASE_API)
        .set("User-Agent", "plinth-updater")
        .set("Accept", "application/vnd.github+json")
        .call()
        .context("failed to query GitHub Releases API")?;

    let release: GitHubRelease = response
        .into_json()
        .context("failed to parse GitHub Releases JSON")?;

    if is_newer_version(&release.tag_name, CURRENT_VERSION)? {
        let asset_url = release
            .assets
            .into_iter()
            .find(|a| a.name == RELEASE_ASSET_NAME)
            .map(|a| a.browser_download_url);
        Ok(UpdateStatus::Available {
            version: release.tag_name,
            asset_url,
        })
    } else {
        Ok(UpdateStatus::UpToDate)
    }
}

fn download_and_replace_binary(asset_url: &str) -> Result<()> {
    let response = ureq::get(asset_url)
        .set("User-Agent", "plinth-updater")
        .call()
        .context("failed to download release archive")?;

    let mut zip_bytes = Vec::new();
    response
        .into_reader()
        .take(256 * 1024 * 1024)
        .read_to_end(&mut zip_bytes)
        .context("failed to read release archive bytes")?;

    let mut archive =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).context("failed to open release ZIP")?;

    let mut exe_bytes = Vec::new();
    let mut found = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("failed to read ZIP entry")?;
        if entry.name().ends_with("plinth.exe") {
            entry
                .read_to_end(&mut exe_bytes)
                .context("failed to extract plinth.exe from ZIP")?;
            found = true;
            break;
        }
    }
    if !found {
        bail!("plinth.exe not found inside {RELEASE_ASSET_NAME}");
    }

    let current_exe =
        std::env::current_exe().context("failed to locate running plinth.exe path")?;
    let old_exe = backup_exe_path(&current_exe);
    if old_exe.exists() {
        let _ = std::fs::remove_file(&old_exe);
    }

    std::fs::rename(&current_exe, &old_exe).with_context(|| {
        format!(
            "failed to rename {} to {}",
            current_exe.display(),
            old_exe.display()
        )
    })?;
    std::fs::write(&current_exe, exe_bytes)
        .with_context(|| format!("failed to write new {}", current_exe.display()))?;

    Command::new(&current_exe)
        .spawn()
        .map_err(|err| anyhow!("updated binary saved, but restart failed: {err}"))?;
    std::process::exit(0);
}

fn backup_exe_path(exe: &Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix() -> Result<()> {
        assert!(is_newer_version("v0.2.0", "0.1.0")?);
        assert!(!is_newer_version("v0.1.0", "0.1.0")?);
        assert!(!is_newer_version("v0.1.0-alpha.1", "0.1.0")?);
        Ok(())
    }
}
