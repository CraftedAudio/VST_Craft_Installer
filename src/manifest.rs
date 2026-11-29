//! The `manifest.json` attached to every VST_Craft release (schema 1).
//!
//! Written by `tools/release/manifest.py` in the VST_Craft repo. A real copy from v0.1.0 lives in
//! `tests/fixtures/manifest.json`.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// The only manifest schema this installer understands.
pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub schema: u32,
    /// Version without the leading `v`, e.g. `0.1.0`.
    pub version: String,
    /// Release tag, e.g. `v0.1.0`.
    pub tag: String,
    pub commit: String,
    /// Build time in UTC (RFC 3339).
    pub date: String,
    /// `owner/name` of the repo the release belongs to.
    pub repository: String,
    pub suites: Vec<Suite>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Suite {
    /// Stable id, e.g. `breakers`. Used as the key for installed state.
    pub id: String,
    /// Display name, e.g. `Breakers Audio`. Also the top folder inside the suite zip.
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub plugins: Vec<Plugin>,
    /// PDF file names inside the zip's `User Guides` folder.
    #[serde(default)]
    pub guides: Vec<String>,
    /// Keyed by platform: `windows`, `macos` (and later `linux`).
    #[serde(default)]
    pub downloads: BTreeMap<String, Download>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Plugin {
    pub name: String,
    /// `None` for suites without series folders.
    pub series: Option<String>,
    /// `vst3`, `clap`
    #[serde(default)]
    pub formats: Vec<String>,
    /// `windows`, `macos`
    #[serde(default)]
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Download {
    /// Release asset name, e.g. `Breakers-Audio-Windows-v0.1.0.zip`.
    pub asset: String,
    pub size: u64,
    /// Lowercase hex SHA-256 of the zip.
    pub sha256: String,
    /// Public download URL (only works once the repo is public).
    pub url: String,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self> {
        let manifest: Manifest =
            serde_json::from_str(json).context("manifest.json is not valid JSON for schema 1")?;
        if manifest.schema != SCHEMA {
            bail!(
                "manifest.json uses schema {}, this installer understands schema {SCHEMA}. \
                 Update the installer.",
                manifest.schema
            );
        }
        Ok(manifest)
    }

    pub fn semver(&self) -> Option<semver::Version> {
        parse_version(&self.version)
    }
}

impl Suite {
    pub fn download_for(&self, platform: Platform) -> Option<&Download> {
        self.downloads.get(platform.key())
    }

    /// Plugins built for the given platform.
    pub fn plugins_for(&self, platform: Platform) -> impl Iterator<Item = &Plugin> {
        self.plugins
            .iter()
            .filter(move |p| p.platforms.iter().any(|x| x == platform.key()))
    }
}

/// Parses `1.2.3` or `v1.2.3`.
pub fn parse_version(s: &str) -> Option<semver::Version> {
    semver::Version::parse(s.trim().trim_start_matches('v')).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }

    /// The key used in `downloads` and `platforms`.
    pub const fn key(self) -> &'static str {
        match self {
            Platform::Windows => "windows",
            Platform::MacOs => "macos",
            Platform::Linux => "linux",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Platform::Windows => "Windows",
            Platform::MacOs => "macOS",
            Platform::Linux => "Linux",
        }
    }
}
