//! Repos and the optional access token.
//!
//! The installer reads releases through the GitHub REST API without signing in. That only works
//! for public repos. While VST_Craft is still private, set `VST_CRAFT_TOKEN` (a fine-grained
//! token with read access to the repo's contents) before starting the installer. The token is
//! only read from the environment and never saved.

/// Repo whose releases hold the plugin suites and `manifest.json`.
pub const PLUGINS_REPO: &str = "CraftedAudio/VST_Craft";

/// Repo whose releases hold the installer itself (for self-update).
pub const INSTALLER_REPO: &str = "CraftedAudio/VST_Craft_Installer";

/// Name shown in the window title and used for folders.
pub const APP_NAME: &str = "Crafted Audio Installer";

/// Vendor folder name for guides and state.
pub const VENDOR: &str = "Crafted Audio";

/// Version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct Config {
    pub plugins_repo: String,
    pub installer_repo: String,
    pub token: Option<String>,
    /// For testing: read this local manifest instead of the latest release's.
    pub manifest_file: Option<std::path::PathBuf>,
}

impl Config {
    /// Defaults, overridable for testing with `VST_CRAFT_REPO`, `VST_CRAFT_INSTALLER_REPO` and
    /// `VST_CRAFT_TOKEN` (or `GITHUB_TOKEN`), and `VST_CRAFT_MANIFEST` (a local manifest.json to
    /// use instead of the release's: the list and statuses work offline, installs download from
    /// the manifest's public URLs).
    pub fn from_env() -> Self {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        Config {
            plugins_repo: var("VST_CRAFT_REPO").unwrap_or_else(|| PLUGINS_REPO.to_owned()),
            installer_repo: var("VST_CRAFT_INSTALLER_REPO")
                .unwrap_or_else(|| INSTALLER_REPO.to_owned()),
            token: var("VST_CRAFT_TOKEN").or_else(|| var("GITHUB_TOKEN")),
            manifest_file: var("VST_CRAFT_MANIFEST").map(Into::into),
        }
    }
}
