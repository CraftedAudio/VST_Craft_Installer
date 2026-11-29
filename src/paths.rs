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

/// Where plugins and guides go.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Folder for the installer's own state (`installed.json`).
///
/// On Windows this is machine-wide (`C:\ProgramData\Crafted Audio\Installer`) because the plugins
/// are installed machine-wide; elsewhere it is per user.
pub fn state_dir() -> Result<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Ok(base.join(VENDOR).join("Installer"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(dirs::data_dir()
            .context("No application data folder")?
            .join(crate::config::APP_NAME))
    }
}
