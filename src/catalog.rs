//! The latest release, what's installed, and the install/update/remove operations that tie them
//! together. No UI here, so it can be tested and reused.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result, bail};

use crate::config::Config;
use crate::github::{Asset, Client, Release};
use crate::install;
use crate::manifest::{Manifest, Platform, Suite, parse_version};
use crate::paths::{Format, InstallDirs};
use crate::state::{InstalledState, InstalledSuite};

pub const MANIFEST_ASSET: &str = "manifest.json";

/// The latest plugin release with its manifest.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub manifest: Manifest,
    pub release: Release,
}

impl Catalog {
    /// The latest release's catalog, or the local manifest set in `VST_CRAFT_MANIFEST`.
    pub fn load(client: &Client, config: &Config) -> Result<Self> {
        let Some(path) = &config.manifest_file else {
            return Self::fetch(client, &config.plugins_repo);
        };
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("Could not read {}", path.display()))?;
        let manifest = Manifest::parse(&text)?;
        let release = Release {
            tag_name: manifest.tag.clone(),
            name: None,
            html_url: String::new(),
            assets: Vec::new(),
        };
        Ok(Catalog { manifest, release })
    }

    pub fn fetch(client: &Client, repo: &str) -> Result<Self> {
        let release = client.latest_release(repo)?;
        let asset = release.asset(MANIFEST_ASSET).with_context(|| {
            format!(
                "Release {} of {repo} has no {MANIFEST_ASSET}",
                release.tag_name
            )
        })?;
        let manifest = Manifest::parse(&client.asset_text(asset)?)?;
        Ok(Catalog { manifest, release })
    }

    pub fn suite(&self, id: &str) -> Option<&Suite> {
        self.manifest.suites.iter().find(|s| s.id == id)
    }

    /// The release asset for a suite's download on this platform.
    pub fn asset_for(&self, suite: &Suite, platform: Platform) -> Option<Asset> {
        let download = suite.download_for(platform)?;
        Some(
            self.release
                .asset(&download.asset)
                .cloned()
                .unwrap_or_else(|| Asset {
                    // Not in the asset list (shouldn't happen); the public URL still works once public.
                    name: download.asset.clone(),
                    url: download.url.clone(),
                    browser_download_url: download.url.clone(),
                    size: download.size,
                    digest: None,
                }),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuiteStatus {
    /// No build for this platform in the release.
    Unavailable,
    /// Not installed: a new suite for this user.
    NotInstalled,
    /// Plugins with these names exist, but this installer didn't put them there.
    FoundOnDisk,
    UpToDate {
        installed: String,
    },
    UpdateAvailable {
        installed: String,
    },
    /// Recorded as installed but the plugins have been deleted.
    Missing {
        installed: String,
    },
}

impl SuiteStatus {
    pub fn label(&self) -> String {
        match self {
            SuiteStatus::Unavailable => {
                format!("Not available for {}", Platform::current().label())
            }
            SuiteStatus::NotInstalled => "New".to_owned(),
            SuiteStatus::FoundOnDisk => "Installed (version unknown)".to_owned(),
            SuiteStatus::UpToDate { installed } => format!("Up to date (v{installed})"),
            SuiteStatus::UpdateAvailable { installed } => {
                format!("Update available (v{installed} installed)")
            }
            SuiteStatus::Missing { installed } => format!("v{installed} recorded, files missing"),
        }
    }

    /// Whether an Install/Update/Reinstall action makes sense.
    pub fn can_install(&self) -> bool {
        !matches!(self, SuiteStatus::Unavailable)
    }

    pub fn wants_install(&self) -> bool {
        matches!(
            self,
            SuiteStatus::UpdateAvailable { .. }
                | SuiteStatus::FoundOnDisk
                | SuiteStatus::Missing { .. }
        )
    }
}

pub fn suite_status(
    suite: &Suite,
    latest_version: &str,
    installed: Option<&InstalledSuite>,
    platform: Platform,
    dirs: &InstallDirs,
) -> SuiteStatus {
    if suite.download_for(platform).is_none() {
        return SuiteStatus::Unavailable;
    }
    match installed {
        Some(inst) if !inst.any_present() => SuiteStatus::Missing {
            installed: inst.version.clone(),
        },
        Some(inst) => {
            let newer = match (parse_version(latest_version), parse_version(&inst.version)) {
                (Some(latest), Some(have)) => latest > have,
                _ => latest_version.trim_start_matches('v') != inst.version,
            };
            if newer {
                SuiteStatus::UpdateAvailable {
                    installed: inst.version.clone(),
                }
            } else {
                SuiteStatus::UpToDate {
                    installed: inst.version.clone(),
                }
            }
        }
        None if found_on_disk(suite, platform, dirs) => SuiteStatus::FoundOnDisk,
        None => SuiteStatus::NotInstalled,
    }
}

/// Plugins of this suite already in the format folders, either in `<Suite>/<Series>/` (where this
/// installer puts them) or directly in the folder (copied there by hand).
fn found_on_disk(suite: &Suite, platform: Platform, dirs: &InstallDirs) -> bool {
    suite.plugins_for(platform).any(|plugin| {
        Format::ALL.iter().any(|&f| {
            let base = dirs.plugin_dir(f);
            let file = format!("{}.{}", plugin.name, f.extension());
            let mut nested = base.join(&suite.name);
            if let Some(series) = &plugin.series {
                nested.push(series);
            }
            nested.join(&file).exists() || base.join(&file).exists()
        })
    })
}

#[derive(Debug, Clone)]
pub enum Progress {
    Downloading { done: u64, total: u64 },
    Step(String),
}

/// The folders a suite installs or updates into: where it already is, or `new_dirs` (the
/// folders for new installs) when it isn't installed or its record predates remembered folders.
pub fn target_dirs(installed: Option<&InstalledSuite>, new_dirs: &InstallDirs) -> InstallDirs {
    installed
        .and_then(|i| i.dirs.clone())
        .unwrap_or_else(|| new_dirs.clone())
}

/// Downloads, verifies (size + SHA-256 from the manifest), installs and records one suite.
/// An installed suite is updated in the folders it is in; otherwise it goes to `new_dirs`.
pub fn install_suite(
    client: &Client,
    catalog: &Catalog,
    suite_id: &str,
    new_dirs: &InstallDirs,
    state_dir: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(Progress),
) -> Result<InstalledSuite> {
    let platform = Platform::current();
    let suite = catalog
        .suite(suite_id)
        .with_context(|| format!("Unknown suite {suite_id}"))?;
    let Some(download) = suite.download_for(platform) else {
        bail!("{} has no {} download", suite.name, platform.label());
    };
    let asset = catalog.asset_for(suite, platform).expect("download exists");
    let previous = InstalledState::load_from(state_dir)?
        .suites
        .get(suite_id)
        .cloned();
    let dirs = target_dirs(previous.as_ref(), new_dirs);

    let work = tempfile::tempdir().context("Could not create a temporary folder")?;
    let zip_path = work.path().join(&download.asset);
    progress(Progress::Step(format!("Downloading {}", download.asset)));
    client.download(
        &asset,
        &zip_path,
        &download.sha256,
        Some(download.size),
        cancel,
        &mut |done, total| progress(Progress::Downloading { done, total }),
    )?;
    progress(Progress::Step("SHA-256 verified".to_owned()));

    let staging = work.path().join("staging");
    std::fs::create_dir_all(&staging)?;
    let installed = install::install_zip(
        &zip_path,
        &suite.name,
        &catalog.manifest.version,
        &dirs,
        previous.as_ref(),
        &staging,
        &mut |s| progress(Progress::Step(s.to_owned())),
    )?;

    // Reload in case something else changed meanwhile, then record.
    let mut state = InstalledState::load_from(state_dir)?;
    state.suites.insert(suite_id.to_owned(), installed.clone());
    state.save_to(state_dir)?;
    progress(Progress::Step(format!(
        "{} v{} installed",
        suite.name, installed.version
    )));
    Ok(installed)
}

/// Removes a suite this installer installed, from the folders it was installed to (`dirs` only
/// matters for records that predate remembered folders).
pub fn uninstall_suite(suite_id: &str, dirs: &InstallDirs, state_dir: &Path) -> Result<()> {
    let mut state = InstalledState::load_from(state_dir)?;
    let Some(installed) = state.suites.get(suite_id).cloned() else {
        bail!("{suite_id} was not installed by this installer");
    };
    install::uninstall(&installed, dirs)?;
    state.suites.remove(suite_id);
    state.save_to(state_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(base: &str) -> InstallDirs {
        InstallDirs {
            vst3: format!("{base}/VST3").into(),
            clap: format!("{base}/CLAP").into(),
            guides: format!("{base}/Guides").into(),
        }
    }

    #[test]
    fn updates_stay_where_the_suite_is() {
        let new = dirs("/new");
        let mut inst = InstalledSuite {
            version: "0.1.0".into(),
            installed_at: 0,
            paths: Vec::new(),
            dirs: Some(dirs("/custom")),
        };
        assert_eq!(
            target_dirs(None, &new),
            new,
            "new installs use the chosen folders"
        );
        assert_eq!(target_dirs(Some(&inst), &new), dirs("/custom"));
        inst.dirs = None; // a record from before folders were remembered
        assert_eq!(target_dirs(Some(&inst), &new), new);
    }
}
