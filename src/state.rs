//! What this installer has installed, kept in `installed.json` in [`crate::paths::state_dir`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths::InstallDirs;

const FILE_NAME: &str = "installed.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct InstalledState {
    /// Keyed by suite id.
    #[serde(default)]
    pub suites: BTreeMap<String, InstalledSuite>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InstalledSuite {
    /// Version without `v`, e.g. `0.1.0`.
    pub version: String,
    /// Seconds since the Unix epoch.
    #[serde(default)]
    pub installed_at: u64,
    /// Top-level items this installer created: plugin bundles/files and the guide folder.
    /// Removing these uninstalls the suite.
    #[serde(default)]
    pub paths: Vec<PathBuf>,
    /// The folders the suite was installed into. Updates, reinstalls and removal use these, so
    /// a suite stays where the user put it even if the folders for new installs change.
    /// `None` in records from before folders could be chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dirs: Option<InstallDirs>,
}

impl InstalledSuite {
    /// True when at least one installed plugin is still on disk.
    pub fn any_present(&self) -> bool {
        self.paths.iter().any(|p| p.exists())
    }

    /// The folders this suite is in: the recorded ones, or `fallback` for older records.
    pub fn dirs_or<'a>(&'a self, fallback: &'a InstallDirs) -> &'a InstallDirs {
        self.dirs.as_ref().unwrap_or(fallback)
    }

    /// Installed paths that have gone missing (e.g. deleted by hand).
    pub fn missing(&self) -> Vec<&Path> {
        self.paths
            .iter()
            .filter(|p| !p.exists())
            .map(|p| p.as_path())
            .collect()
    }
}

impl InstalledState {
    pub fn load_from(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE_NAME);
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("{} is damaged", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("Could not read {}", path.display())),
        }
    }

    /// Writes atomically (temp file, then rename).
    pub fn save_to(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("Could not create {}", dir.display()))?;
        let path = dir.join(FILE_NAME);
        let tmp = dir.join(format!("{FILE_NAME}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("Could not write {}", tmp.display()))?;
        std::fs::rename(&tmp, &path)
            .with_context(|| format!("Could not write {}", path.display()))?;
        Ok(())
    }
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            InstalledState::load_from(dir.path()).unwrap(),
            InstalledState::default()
        );

        let mut state = InstalledState::default();
        state.suites.insert(
            "folkvang".into(),
            InstalledSuite {
                version: "0.1.0".into(),
                installed_at: 1,
                paths: vec![dir.path().join("EraVerb.vst3")],
                dirs: Some(InstallDirs {
                    vst3: dir.path().join("VST3"),
                    clap: dir.path().join("CLAP"),
                    guides: dir.path().join("Guides"),
                }),
            },
        );
        state.save_to(dir.path()).unwrap();
        let loaded = InstalledState::load_from(dir.path()).unwrap();
        assert_eq!(loaded, state);
        assert!(!loaded.suites["folkvang"].any_present());

        // A later save replaces the existing file without losing the record.
        state.suites.get_mut("folkvang").unwrap().version = "0.2.0".into();
        state.save_to(dir.path()).unwrap();
        let loaded = InstalledState::load_from(dir.path()).unwrap();
        assert_eq!(loaded, state);
    }
}
