//! Updating the installer itself from the latest release of [`crate::config::INSTALLER_REPO`].
//!
//! Release assets (made by `.github/workflows/release.yml`):
//!
//! - `Crafted-Audio-Installer-Windows-x64.zip`: `Crafted Audio Installer.exe`
//! - `Crafted-Audio-Installer-macOS.zip`: `Crafted Audio Installer.app` (universal, ad-hoc signed)
//! - `SHA256SUMS.txt`: `<sha256>  <asset name>` lines
//!
//! The SHA-256 comes from GitHub's asset `digest` when present, otherwise from `SHA256SUMS.txt`.
//! Without either, the update is refused.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result, bail};

use crate::config::VERSION;
use crate::github::{Asset, Client, Release};
use crate::manifest::parse_version;

pub const SUMS_ASSET: &str = "SHA256SUMS.txt";

/// The asset name for this platform, or `None` where no build is published yet.
pub fn asset_name() -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        Some("Crafted-Audio-Installer-Windows-x64.zip")
    } else if cfg!(target_os = "macos") {
        Some("Crafted-Audio-Installer-macOS.zip")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("Crafted-Audio-Installer-Linux-x64.zip")
    } else {
        None
    }
}

#[derive(Debug, Clone)]
pub struct Update {
    pub version: semver::Version,
    pub release_url: String,
    pub asset: Asset,
    pub sha256: String,
}

/// Looks for a newer installer. `Ok(None)` means up to date (or no build for this platform).
pub fn check(client: &Client, repo: &str) -> Result<Option<Update>> {
    let release = client.latest_release(repo)?;
    let Some(latest) = parse_version(&release.tag_name) else {
        bail!(
            "Installer release tag {} is not a version",
            release.tag_name
        );
    };
    let current = parse_version(VERSION).expect("crate version is semver");
    if latest <= current {
        return Ok(None);
    }
    let Some(name) = asset_name() else {
        return Ok(None);
    };
    let Some(asset) = release.asset(name).cloned() else {
        return Ok(None); // not built for this platform yet
    };
    let sha256 = match asset.sha256() {
        Some(s) => s.to_owned(),
        None => sha_from_sums(client, &release, name)?,
    };
    Ok(Some(Update {
        version: latest,
        release_url: release.html_url.clone(),
        asset,
        sha256,
    }))
}

fn sha_from_sums(client: &Client, release: &Release, name: &str) -> Result<String> {
    let sums = release
        .asset(SUMS_ASSET)
        .context("The installer release has no checksum, so the update was skipped")?;
    let text = client.asset_text(sums)?;
    parse_sums(&text, name).with_context(|| format!("{SUMS_ASSET} has no entry for {name}"))
}

/// Finds `name` in `sha256sum`-style output.
pub fn parse_sums(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && hash.len() == 64).then(|| hash.to_ascii_lowercase())
    })
}

/// Downloads, verifies and swaps in the new version. Returns what to launch afterwards; the
/// caller should start it and exit.
pub fn apply(
    client: &Client,
    update: &Update,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Relaunch> {
    let work = tempfile::tempdir().context("Could not create a temporary folder")?;
    let zip_path = work.path().join(&update.asset.name);
    client.download(
        &update.asset,
        &zip_path,
        &update.sha256,
        Some(update.asset.size),
        cancel,
        progress,
    )?;
    let unpacked = work.path().join("new");
    unpack(&zip_path, &unpacked)?;
    replace_current(&unpacked)
}

/// How to start the new version.
#[derive(Debug)]
pub enum Relaunch {
    Exe(PathBuf),
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    AppBundle(PathBuf),
}

impl Relaunch {
    pub fn spawn(&self) -> Result<()> {
        match self {
            Relaunch::Exe(path) => {
                std::process::Command::new(path).spawn()?;
            }
            Relaunch::AppBundle(path) => {
                std::process::Command::new("/usr/bin/open")
                    .arg("-n")
                    .arg(path)
                    .spawn()?;
            }
        }
        Ok(())
    }
}

fn unpack(zip_path: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file).context("The update is not a valid zip")?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        if name.components().any(|c| c.as_os_str() == "__MACOSX") {
            continue;
        }
        let out = dest.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        #[cfg(unix)]
        if entry.is_symlink() {
            let mut target = String::new();
            std::io::Read::read_to_string(&mut entry, &mut target)?;
            std::os::unix::fs::symlink(target, &out)?;
            continue;
        }
        let mut f = std::fs::File::create(&out)?;
        std::io::copy(&mut entry, &mut f)?;
        drop(f);
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o7777))?;
        }
    }
    Ok(())
}

fn find_child(dir: &Path, pred: impl Fn(&Path) -> bool) -> Result<PathBuf> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if pred(&path) {
            return Ok(path);
        }
    }
    bail!("The update zip doesn't contain the expected program")
}

/// The `.app` bundle the running binary lives in, if any.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn current_app_bundle(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

fn replace_current(unpacked: &Path) -> Result<Relaunch> {
    let exe = std::env::current_exe().context("Could not find the running program")?;

    #[cfg(target_os = "macos")]
    if let Some(bundle) = current_app_bundle(&exe) {
        if bundle.to_string_lossy().contains("/AppTranslocation/") {
            bail!(
                "macOS is running the installer from a temporary read-only copy. Move \
                 \"Crafted Audio Installer\" to Applications, run \
                 `xattr -dr com.apple.quarantine \"/Applications/Crafted Audio Installer.app\"` \
                 in Terminal, open it again and retry the update."
            );
        }
        let new_bundle = find_child(unpacked, |p| p.extension().is_some_and(|e| e == "app"))?;
        let old = bundle.with_extension(format!("app.old-{}", std::process::id()));
        std::fs::rename(&bundle, &old)
            .with_context(|| format!("Could not replace {}", bundle.display()))?;
        if let Err(e) = crate::install::move_path(&new_bundle, &bundle) {
            let _ = std::fs::rename(&old, &bundle); // put the old version back
            return Err(e);
        }
        let _ = crate::install::remove_path(&old);
        return Ok(Relaunch::AppBundle(bundle));
    }

    // Windows, Linux, or a bare macOS binary: swap the executable file.
    let new_exe = if cfg!(windows) {
        find_child(unpacked, |p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        })?
    } else {
        find_child(unpacked, |p| p.is_file())?
    };
    self_replace::self_replace(&new_exe).context("Could not replace the running program")?;
    Ok(Relaunch::Exe(exe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sha256sums() {
        let h = "a".repeat(64);
        let text = format!(
            "{h}  Crafted-Audio-Installer-macOS.zip\n{}  *Other.zip\n",
            "b".repeat(64)
        );
        assert_eq!(
            parse_sums(&text, "Crafted-Audio-Installer-macOS.zip"),
            Some(h)
        );
        assert_eq!(parse_sums(&text, "Other.zip"), Some("b".repeat(64)));
        assert_eq!(parse_sums(&text, "Missing.zip"), None);
    }

    #[test]
    fn finds_app_bundle() {
        let exe = Path::new(
            "/Applications/Crafted Audio Installer.app/Contents/MacOS/crafted-audio-installer",
        );
        assert_eq!(
            current_app_bundle(exe),
            Some(PathBuf::from("/Applications/Crafted Audio Installer.app"))
        );
        assert_eq!(current_app_bundle(Path::new("/usr/local/bin/x")), None);
    }
}
