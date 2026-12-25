//! The user's choices, kept in `settings.json` in [`crate::paths::preferences_dir`].

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths::InstallDirs;

const FILE_NAME: &str = "settings.json";

/// The theme the user last picked with the Light/Dark button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// Folders for new installs, when the user picked their own. `None` uses the standard
    /// folders. Suites already installed keep updating in the folders they were installed to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folders: Option<InstallDirs>,
    /// `None` follows the operating system; otherwise the user explicitly picked Light or Dark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeMode>,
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

    /// Loads the signed-in user's settings. On first launch after the settings move from the
    /// machine-wide state folder, import the legacy copy and save a per-user one.
    pub fn load_for_user(preferences_dir: &Path, legacy_dir: Option<&Path>) -> Result<Self> {
        let preferences_file = preferences_dir.join(FILE_NAME);
        if preferences_file.exists() {
            return Self::load_from(preferences_dir);
        }
        let Some(legacy_dir) = legacy_dir.filter(|dir| dir.join(FILE_NAME).exists()) else {
            return Ok(Self::default());
        };
        let settings = Self::load_from(legacy_dir)?;
        // The values remain usable even if writing the imported copy fails; saving again from
        // the UI will report the error.
        let _ = settings.save_to(preferences_dir);
        Ok(settings)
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
            theme: Some(ThemeMode::Dark),
        }
        .save_to(dir.path())
        .unwrap();
        let loaded = Settings::load_from(dir.path()).unwrap();
        assert_eq!(loaded.install_dirs(&standard), custom);
        assert_eq!(loaded.theme, Some(ThemeMode::Dark));

        // Saving twice replaces the existing settings file (and keeps the folder choice).
        let light = Settings {
            theme: Some(ThemeMode::Light),
            ..loaded
        };
        light.save_to(dir.path()).unwrap();
        let loaded = Settings::load_from(dir.path()).unwrap();
        assert_eq!(loaded, light);

        // Older files contain only `folders` and still load.
        let old = serde_json::json!({ "folders": custom });
        let loaded: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(loaded.theme, None);
    }

    #[test]
    fn legacy_machine_settings_are_imported_once_into_user_preferences() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("machine");
        let preferences = root.path().join("user");
        let original = Settings {
            folders: Some(InstallDirs {
                vst3: root.path().join("VST3"),
                clap: root.path().join("CLAP"),
                guides: root.path().join("Guides"),
            }),
            theme: Some(ThemeMode::Dark),
        };
        original.save_to(&legacy).unwrap();

        assert_eq!(
            Settings::load_for_user(&preferences, Some(&legacy)).unwrap(),
            original
        );
        assert!(preferences.join(FILE_NAME).is_file());

        // Once the user copy exists it wins over the untouched legacy file.
        let changed = Settings {
            theme: Some(ThemeMode::Light),
            ..original
        };
        changed.save_to(&preferences).unwrap();
        assert_eq!(
            Settings::load_for_user(&preferences, Some(&legacy)).unwrap(),
            changed
        );
    }
}
