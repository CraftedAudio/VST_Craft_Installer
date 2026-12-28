//! The latest release, what's installed, and the install/update/remove operations that tie them
//! together. No UI here, so it can be tested and reused.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result, bail};

use crate::config::Config;
use crate::github::{Asset, Client, Release};
use crate::install;
use crate::manifest::{Manifest, Platform, Suite, parse_version};
use crate::paths::{InstallDirs, suite_data_dirs};
use crate::scan::{self, FoundPlugin};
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

    /// Whether removing the suite's plug-ins makes sense. A stale record whose files are gone,
    /// or a suite that was never installed, is not uninstallable. Saved user files are handled
    /// separately (the "Saved files…" action when no plug-ins are installed).
    pub fn can_uninstall(&self) -> bool {
        matches!(
            self,
            SuiteStatus::UpToDate { .. }
                | SuiteStatus::UpdateAvailable { .. }
                | SuiteStatus::FoundOnDisk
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
    let mut scan = scan::scan(
        std::slice::from_ref(suite),
        platform,
        std::slice::from_ref(dirs),
    );
    let trusted = installed
        .map(|suite| suite.paths.iter().cloned().collect())
        .unwrap_or_default();
    scan.keep_ours(&trusted);
    suite_status_with_found(
        suite,
        latest_version,
        installed,
        platform,
        scan.for_suite(&suite.id),
    )
}

/// Like [`suite_status`], but using a scan result computed earlier (instead of walking the disk;
/// pass one from [`scan::scan_ours`] so another vendor's same-named plug-in doesn't count)
/// for every status check).
pub fn suite_status_with_found(
    suite: &Suite,
    latest_version: &str,
    installed: Option<&InstalledSuite>,
    platform: Platform,
    found: &[FoundPlugin],
) -> SuiteStatus {
    if suite.download_for(platform).is_none() {
        return SuiteStatus::Unavailable;
    }
    match installed {
        Some(inst) if inst.any_present() => {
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
        _ if !found.is_empty() => SuiteStatus::FoundOnDisk,
        Some(inst) => SuiteStatus::Missing {
            installed: inst.version.clone(),
        },
        None => SuiteStatus::NotInstalled,
    }
}

/// This suite's plugins found by name in the format folders under `dirs`, without checking
/// their IDs ([`scan::is_ours`]).
pub fn found_paths(suite: &Suite, platform: Platform, dirs: &InstallDirs) -> Vec<PathBuf> {
    scan::scan(
        std::slice::from_ref(suite),
        platform,
        std::slice::from_ref(dirs),
    )
    .for_suite(&suite.id)
    .iter()
    .map(|found| found.path.clone())
    .collect()
}

/// Removes a suite: what this installer recorded for it, and copies of its plugins found in
/// `search` folders (copied by hand or moved) whose binaries contain our ID. A same-named plugin
/// without the ID is another vendor's and is kept. With `remove_data`, also deletes the user's
/// files the suite's plugins saved ([`suite_data_dirs`]). Returns a line per thing removed or
/// kept.
pub fn remove_suite(
    suite: &Suite,
    search: &[InstallDirs],
    state_dir: &Path,
    remove_data: bool,
) -> Result<Vec<String>> {
    let mut done = Vec::new();
    let mut state = InstalledState::load_from(state_dir)?;
    if let Some(installed) = state.suites.get(&suite.id).cloned() {
        let fallback = search.first().context("No install folders")?;
        install::uninstall(&installed, fallback)?;
        state.suites.remove(&suite.id);
        state.save_to(state_dir)?;
        done.push(format!("Removed the {} plugins", suite.name));
    }
    // Also anything still found (hand-copied copies, a moved copy, or a record that missed
    // something). The scanner covers all the folders supplied by the caller, at any supported
    // nesting depth, and matches by name, so each copy's ID is checked before it is deleted.
    let scan = scan::scan(std::slice::from_ref(suite), Platform::current(), search);
    for found in scan.for_suite(&suite.id) {
        let path = &found.path;
        if !scan::is_ours(path, &found.id) {
            done.push(format!(
                "Kept {}: it isn't a {} plug-in",
                path.display(),
                suite.name
            ));
            continue;
        }
        install::remove_path(path)?;
        if let Some(dirs) = search
            .iter()
            .find(|dirs| path.starts_with(&dirs.vst3) || path.starts_with(&dirs.clap))
        {
            install::prune_empty_parents(path, dirs);
        }
        done.push(format!("Removed {}", path.display()));
    }
    for dirs in search {
        let guides = dirs.guides.join(&suite.name);
        if guides.exists() {
            install::remove_path(&guides)?;
            install::prune_empty_parents(&guides, dirs);
            done.push(format!("Removed {}", guides.display()));
        }
    }
    if remove_data {
        for dir in suite_data_dirs(&suite.name) {
            if dir.exists() {
                install::remove_path(&dir)?;
                done.push(format!("Deleted saved files in {}", dir.display()));
            }
        }
    }
    Ok(done)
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

    /// Folkvang from the fixture manifest, with its plugins also listed for the platform running
    /// the tests (removal looks for this platform's plugins).
    fn folkvang() -> Suite {
        let m = Manifest::parse(include_str!("../tests/fixtures/manifest.json")).unwrap();
        let mut suite = m.suites.into_iter().find(|s| s.id == "folkvang").unwrap();
        let key = Platform::current().key().to_owned();
        for plugin in &mut suite.plugins {
            if !plugin.platforms.contains(&key) {
                plugin.platforms.push(key.clone());
            }
        }
        suite
    }

    // remove_data stays false here: it deletes from the real Documents folder.
    #[test]
    fn removes_hand_copied_and_recorded_plugins() {
        let tmp = tempfile::tempdir().unwrap();
        let state_dir = tmp.path().join("state");
        let suite = folkvang();
        let first = suite.plugins_for(Platform::current()).next().unwrap();
        let (plugin, id) = (&first.name, first.plugin_id(&suite.name));
        let ours = format!("\0{id}`CLAP_ID` contains");
        let d = InstallDirs {
            vst3: tmp.path().join("VST3"),
            clap: tmp.path().join("CLAP"),
            guides: tmp.path().join("Guides"),
        };

        // Copied by hand: loose in the VST3 folder and nested in the CLAP folder.
        let loose = d.vst3.join(format!("{plugin}.vst3"));
        let binary = loose
            .join("Contents/x86_64-win")
            .join(format!("{plugin}.vst3"));
        std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
        std::fs::write(&binary, &ours).unwrap();
        let nested = d.clap.join(&suite.name).join(format!("{plugin}.clap"));
        std::fs::create_dir_all(nested.parent().unwrap()).unwrap();
        std::fs::write(&nested, &ours).unwrap();
        let other = d.vst3.join("Someone Else.vst3");
        std::fs::create_dir_all(&other).unwrap();
        // Another vendor's plug-in with the same name, in its own folder: kept.
        let lookalike = d.clap.join("Other Vendor").join(format!("{plugin}.clap"));
        std::fs::create_dir_all(lookalike.parent().unwrap()).unwrap();
        std::fs::write(&lookalike, "\0com.othervendor.something`").unwrap();
        assert_eq!(found_paths(&suite, Platform::current(), &d).len(), 3);

        let lines = remove_suite(&suite, std::slice::from_ref(&d), &state_dir, false).unwrap();
        assert_eq!(lines.len(), 3, "{lines:#?}");
        assert!(!loose.exists() && !nested.exists());
        assert!(
            !d.clap.join(&suite.name).exists(),
            "emptied suite folder pruned"
        );
        assert!(other.exists(), "other plugins are kept");
        assert!(
            lookalike.exists(),
            "a same-named plugin without our ID is kept"
        );
        assert!(lines.iter().any(|l| l.starts_with("Kept ")), "{lines:#?}");

        // Recorded by this installer: removed and forgotten.
        let recorded = d.vst3.join(&suite.name).join(format!("{plugin}.vst3"));
        std::fs::create_dir_all(&recorded).unwrap();
        let mut state = InstalledState::default();
        state.suites.insert(
            suite.id.clone(),
            InstalledSuite {
                version: "0.1.0".into(),
                installed_at: 0,
                paths: vec![recorded.clone()],
                dirs: Some(d.clone()),
            },
        );
        state.save_to(&state_dir).unwrap();
        remove_suite(&suite, std::slice::from_ref(&d), &state_dir, false).unwrap();
        assert!(!recorded.exists());
        assert!(
            InstalledState::load_from(&state_dir)
                .unwrap()
                .suites
                .is_empty()
        );
    }
}
