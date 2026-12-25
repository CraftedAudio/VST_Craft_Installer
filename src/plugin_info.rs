//! Installer-owned, per-plugin copy and preview references.
//!
//! VST_Craft's release manifest describes which plug-ins exist, but not their role, blurb or
//! interface screenshot. This small bundled catalogue fills that gap for the plug-in browser.
//! Unknown plug-ins are still shown from the release manifest and simply have no extra detail,
//! so a newer release does not break the installer.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::plugin_previews;

#[derive(Debug, Deserialize)]
struct Metadata {
    defaults: HashMap<String, String>,
    plugins: Vec<PluginInfo>,
}

/// One plug-in's optional editorial information.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct PluginInfo {
    pub suite: String,
    pub name: String,
    pub role: String,
    pub description: String,
    /// File name in `assets/previews/`.
    pub preview: String,
}

static METADATA: OnceLock<Option<Metadata>> = OnceLock::new();

fn metadata() -> Option<&'static Metadata> {
    METADATA
        .get_or_init(|| serde_json::from_str(include_str!("../assets/plugins.json")).ok())
        .as_ref()
}

/// Extra information for a plug-in, if the bundled catalogue knows it.
pub fn lookup(suite: &str, name: &str) -> Option<&'static PluginInfo> {
    metadata()?
        .plugins
        .iter()
        .find(|plugin| plugin.suite == suite && plugin.name == name)
}

/// The plug-in the browser should select first for a suite.
///
/// A suite the catalogue has never seen has no preference and falls back to its first plug-in.
pub fn default_plugin(suite: &str) -> Option<&'static str> {
    metadata()?.defaults.get(suite).map(String::as_str)
}

/// The WebP bytes for a preview referenced by [`PluginInfo::preview`].
pub fn preview_bytes(plugin: &PluginInfo) -> Option<&'static [u8]> {
    plugin_previews::bytes(&plugin.preview)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;

    #[test]
    fn fixture_plugins_all_have_detail_and_a_preview() {
        let manifest = Manifest::parse(include_str!("../tests/fixtures/manifest.json")).unwrap();
        for suite in &manifest.suites {
            for plugin in &suite.plugins {
                let info = lookup(&suite.id, &plugin.name).unwrap_or_else(|| {
                    panic!("missing plugin info for {} / {}", suite.id, plugin.name)
                });
                assert!(!info.role.trim().is_empty());
                assert!(!info.description.trim().is_empty());
                let bytes = preview_bytes(info).expect("preview bytes");
                assert!(bytes.starts_with(b"RIFF"));
                assert_eq!(&bytes[8..12], b"WEBP");
            }
        }
    }

    #[test]
    fn every_bundled_plugin_belongs_to_the_fixture() {
        let manifest = Manifest::parse(include_str!("../tests/fixtures/manifest.json")).unwrap();
        let metadata = metadata().expect("embedded plugin metadata parses");
        assert_eq!(metadata.plugins.len(), 57);
        for info in &metadata.plugins {
            let suite = manifest
                .suites
                .iter()
                .find(|suite| suite.id == info.suite)
                .unwrap_or_else(|| panic!("unknown suite {}", info.suite));
            assert!(
                suite.plugins.iter().any(|plugin| plugin.name == info.name),
                "{} / {} is not in the fixture manifest",
                info.suite,
                info.name
            );
        }
    }

    #[test]
    fn every_suite_default_exists() {
        let metadata = metadata().expect("embedded plugin metadata parses");
        for (suite, default) in &metadata.defaults {
            let info = lookup(suite, default)
                .unwrap_or_else(|| panic!("default for {suite} is missing: {default}"));
            assert_eq!(&info.name, default);
        }
    }
}
