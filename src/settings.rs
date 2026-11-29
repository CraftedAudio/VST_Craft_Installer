//! The user's choices, kept in `settings.json` in [`crate::paths::state_dir`].

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths::InstallDirs;

const FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// Folders for new installs, when the user picked their own. `None` uses the standard
    /// folders. Suites already installed keep updating in the folders they were installed to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folders: Option<InstallDirs>,
}

impl Settings {
    /// The folders new installs go to.
    pub fn install_dirs(&self, standard: &InstallDirs) -> InstallDirs {
        self.folders.clone().unwrap_or_else(|| standard.clone())
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_standard_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let standard = InstallDirs {
            vst3: "/std/VST3".into(),
            clap: "/std/CLAP".into(),
            guides: "/std/Guides".into(),
        };
        let settings = Settings::load_from(dir.path()).unwrap();
        assert_eq!(settings.install_dirs(&standard), standard);

        let custom = InstallDirs {
            vst3: "/mine/VST3".into(),
            ..standard.clone()
        };
        Settings {
            folders: Some(custom.clone()),
        }
        .save_to(dir.path())
        .unwrap();
        let loaded = Settings::load_from(dir.path()).unwrap();
        assert_eq!(loaded.install_dirs(&standard), custom);
    }
}
