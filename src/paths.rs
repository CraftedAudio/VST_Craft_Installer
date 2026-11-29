//! Standard install folders per platform.
//!
//! - Windows: `C:\Program Files\Common Files\VST3` and `...\CLAP` (needs admin; the exe asks for
//!   it through its embedded manifest). Guides go to `C:\Users\Public\Documents\Crafted Audio`.
//! - macOS: `~/Library/Audio/Plug-Ins/VST3` and `~/Library/Audio/Plug-Ins/CLAP` (per user, no
//!   admin needed). Guides go to `~/Documents/Crafted Audio`.
//! - Linux: `~/.vst3` and `~/.clap`.

use std::path::PathBuf;

#[allow(unused_imports)] // Context is only used off Windows
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::VENDOR;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Format {
    Vst3,
    Clap,
}

impl Format {
    pub const ALL: [Format; 2] = [Format::Vst3, Format::Clap];

    pub const fn extension(self) -> &'static str {
        match self {
            Format::Vst3 => "vst3",
            Format::Clap => "clap",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Format::Vst3 => "VST3",
            Format::Clap => "CLAP",
        }
    }

    /// Recognises a bundle or file name such as `B-Comp.vst3`.
    pub fn from_file_name(name: &str) -> Option<Format> {
        let lower = name.to_ascii_lowercase();
        Format::ALL
            .into_iter()
            .find(|f| lower.len() > 5 && lower.ends_with(&format!(".{}", f.extension())))
    }
}

/// Where plugins and guides go. The standard folders are the default; the user can pick others
/// (kept in [`crate::settings::Settings`]), and each installed suite remembers the folders it went
/// into (in [`crate::state::InstalledSuite::dirs`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallDirs {
    pub vst3: PathBuf,
    pub clap: PathBuf,
    /// Parent of the per-suite guide folders.
    pub guides: PathBuf,
}

impl InstallDirs {
    pub fn plugin_dir(&self, format: Format) -> &PathBuf {
        match format {
            Format::Vst3 => &self.vst3,
            Format::Clap => &self.clap,
        }
    }

    pub fn get(&self, kind: FolderKind) -> &PathBuf {
        match kind {
            FolderKind::Vst3 => &self.vst3,
            FolderKind::Clap => &self.clap,
            FolderKind::Guides => &self.guides,
        }
    }

    pub fn get_mut(&mut self, kind: FolderKind) -> &mut PathBuf {
        match kind {
            FolderKind::Vst3 => &mut self.vst3,
            FolderKind::Clap => &mut self.clap,
            FolderKind::Guides => &mut self.guides,
        }
    }

    /// The standard folders for this platform.
    pub fn standard() -> Result<Self> {
        #[cfg(target_os = "windows")]
        {
            let common = std::env::var_os("CommonProgramFiles")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Common Files"));
            let public = std::env::var_os("PUBLIC")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
            Ok(InstallDirs {
                vst3: common.join("VST3"),
                clap: common.join("CLAP"),
                guides: public.join("Documents").join(VENDOR),
            })
        }
        #[cfg(target_os = "macos")]
        {
            let home = dirs::home_dir().context("No home folder")?;
            let plugins = home.join("Library").join("Audio").join("Plug-Ins");
            Ok(InstallDirs {
                vst3: plugins.join("VST3"),
                clap: plugins.join("CLAP"),
                guides: dirs::document_dir()
                    .unwrap_or_else(|| home.join("Documents"))
                    .join(VENDOR),
            })
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let home = dirs::home_dir().context("No home folder")?;
            Ok(InstallDirs {
                vst3: home.join(".vst3"),
                clap: home.join(".clap"),
                guides: dirs::document_dir()
                    .unwrap_or_else(|| home.join("Documents"))
                    .join(VENDOR),
            })
        }
    }
}

/// Folders where a suite's plugins keep the user's own files, for the suite named `suite_name`.
///
/// VST_Craft's plugins store presets, settings, drum kits, grooves and recorded audio (e.g.
/// VocalPitch Pro's captures) in `Documents/<suite folder>/<plugin>`, and small files shared
/// between plugins in `<temp>/<suite folder>`. The suite folder is the suite's name (see
/// `Suite::folder` in each VST_Craft `*_kit` crate, which matches the manifest's suite names).
///
/// These belong to the user running the installer, so on Windows the installer must be
/// elevated as that same user (the normal case with UAC) to find them.
pub fn suite_data_dirs(suite_name: &str) -> Vec<PathBuf> {
    // The name becomes one folder under Documents and temp, and those folders get deleted:
    // refuse anything that isn't a plain, single folder name.
    let plain = !suite_name.trim().is_empty()
        && suite_name != "."
        && suite_name != ".."
        && !suite_name.contains(['/', '\\', ':']);
    if !plain {
        return Vec::new();
    }
    let documents = dirs::document_dir().or_else(|| dirs::home_dir().map(|h| h.join("Documents")));
    documents
        .into_iter()
        .chain(Some(std::env::temp_dir()))
        .map(|base| base.join(suite_name))
        .collect()
}

/// One of the three install folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderKind {
    Vst3,
    Clap,
    Guides,
}

impl FolderKind {
    pub const ALL: [FolderKind; 3] = [FolderKind::Vst3, FolderKind::Clap, FolderKind::Guides];

    pub const fn label(self) -> &'static str {
        match self {
            FolderKind::Vst3 => "VST3",
            FolderKind::Clap => "CLAP",
            FolderKind::Guides => "User guides",
        }
    }
}

/// Folder for the installer's own state (`installed.json`, `settings.json`).
///
/// `<vendor>/<app>`: on Windows machine-wide (`C:\ProgramData\Crafted Audio\VST_Craft Installer`)
/// because the plugins are installed machine-wide; elsewhere per user (macOS:
/// `~/Library/Application Support/Crafted Audio/VST_Craft Installer`).
pub fn state_dir() -> Result<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    #[cfg(not(target_os = "windows"))]
    let base = dirs::data_dir().context("No application data folder")?;
    Ok(base.join(VENDOR).join(crate::config::APP_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dirs_only_for_plain_names() {
        let dirs = suite_data_dirs("Folkvang Audio");
        assert!(!dirs.is_empty());
        assert!(dirs.iter().all(|d| d.ends_with("Folkvang Audio")));
        for bad in ["", "  ", ".", "..", "a/b", r"a\b", "C:"] {
            assert!(
                suite_data_dirs(bad).is_empty(),
                "{bad:?} must not give a folder"
            );
        }
    }
}
