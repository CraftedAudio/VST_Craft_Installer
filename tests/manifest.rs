//! Checks against the real `manifest.json` from the VST_Craft v0.3.0 release.

use vst_craft_installer::catalog::{SuiteStatus, suite_status, suite_status_with_found};
use vst_craft_installer::manifest::{Manifest, Platform};
use vst_craft_installer::paths::InstallDirs;
use vst_craft_installer::scan;
use vst_craft_installer::state::{InstalledState, InstalledSuite};

fn fixture() -> Manifest {
    Manifest::parse(include_str!("fixtures/manifest.json")).expect("fixture parses")
}

#[test]
fn parses_v0_3_0() {
    let m = fixture();
    assert_eq!(m.schema, 1);
    assert_eq!(m.version, "0.3.0");
    assert_eq!(m.tag, "v0.3.0");
    assert_eq!(m.repository, "CraftedAudio/VST_Craft");
    let ids: Vec<_> = m.suites.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "aldebaran",
            "audiocrew",
            "breakers",
            "fantastic",
            "folkvang",
            "nucleon"
        ]
    );

    let breakers = m.suites.iter().find(|s| s.id == "breakers").unwrap();
    assert_eq!(breakers.name, "Breakers Audio");
    assert!(breakers.plugins.iter().all(|p| p.series.is_some()));
    let win = breakers.download_for(Platform::Windows).unwrap();
    assert_eq!(win.asset, "Breakers-Audio-Windows-v0.3.0.zip");
    assert_eq!(win.sha256.len(), 64);
    assert_eq!(breakers.plugins.len(), 38);
    assert!(breakers.plugins.iter().any(|p| p.name == "S-Effects"));

    // Asset names don't always follow "<Name>-Audio": use them as given.
    let fantastic = m.suites.iter().find(|s| s.id == "fantastic").unwrap();
    assert_eq!(
        fantastic.download_for(Platform::MacOs).unwrap().asset,
        "FantasticPlugins-macOS-v0.3.0.zip"
    );
    assert!(fantastic.download_for(Platform::Linux).is_some());
}

#[test]
fn every_suite_ships_for_all_supported_platforms() {
    let m = fixture();
    for suite in &m.suites {
        for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
            let download = suite
                .download_for(platform)
                .unwrap_or_else(|| panic!("{} has no {} download", suite.id, platform.key()));
            assert!(download.size > 0, "{}/{}", suite.id, platform.key());
            assert_eq!(download.sha256.len(), 64, "{}/{}", suite.id, platform.key());
            assert!(download.url.starts_with("https://"));
        }
    }
}

#[test]
fn rejects_other_schemas() {
    let text = include_str!("fixtures/manifest.json").replacen("\"schema\": 1", "\"schema\": 2", 1);
    let err = Manifest::parse(&text).unwrap_err().to_string();
    assert!(err.contains("schema 2"), "{err}");
}

#[test]
fn statuses() {
    let m = fixture();
    let tmp = tempfile::tempdir().unwrap();
    let dirs = InstallDirs {
        vst3: tmp.path().join("VST3"),
        clap: tmp.path().join("CLAP"),
        guides: tmp.path().join("Guides"),
    };
    let folkvang = m.suites.iter().find(|s| s.id == "folkvang").unwrap();
    let platform = Platform::Windows;

    assert_eq!(
        suite_status(folkvang, &m.version, None, platform, &dirs),
        SuiteStatus::NotInstalled
    );
    let mut no_linux = folkvang.clone();
    no_linux.downloads.remove("linux");
    assert_eq!(
        suite_status(&no_linux, &m.version, None, Platform::Linux, &dirs),
        SuiteStatus::Unavailable
    );

    // Another vendor's EraVerb.vst3 (no Folkvang ID inside) doesn't make the suite installed.
    write_bundle(
        &dirs.vst3.join("EraVerb.vst3"),
        "\0com.othervendor.eraverb`",
    );
    assert_eq!(
        suite_status(folkvang, &m.version, None, platform, &dirs),
        SuiteStatus::NotInstalled
    );
    // Our build does.
    write_bundle(&dirs.vst3.join("EraVerb.vst3"), ERAVERB);
    assert_eq!(
        suite_status(folkvang, &m.version, None, platform, &dirs),
        SuiteStatus::FoundOnDisk
    );

    let mut inst = InstalledSuite {
        version: "0.0.9".into(),
        installed_at: 0,
        paths: vec![dirs.vst3.join("EraVerb.vst3")],
        dirs: Some(dirs.clone()),
    };
    assert_eq!(
        suite_status(folkvang, &m.version, Some(&inst), platform, &dirs),
        SuiteStatus::UpdateAvailable {
            installed: "0.0.9".into()
        }
    );
    inst.version = "0.3.0".into();
    assert_eq!(
        suite_status(folkvang, &m.version, Some(&inst), platform, &dirs),
        SuiteStatus::UpToDate {
            installed: "0.3.0".into()
        }
    );
    std::fs::remove_dir_all(dirs.vst3.join("EraVerb.vst3")).unwrap();
    assert_eq!(
        suite_status(folkvang, &m.version, Some(&inst), platform, &dirs),
        SuiteStatus::Missing {
            installed: "0.3.0".into()
        }
    );

    // A stale record plus a copy found by the scanner is treated as installed (version unknown),
    // so it can be uninstalled instead of being left as an unusable "files missing" entry.
    write_bundle(&dirs.vst3.join("Elsewhere").join("EraVerb.vst3"), ERAVERB);
    let state = InstalledState::default();
    let found = scan::scan_ours(
        std::slice::from_ref(folkvang),
        platform,
        std::slice::from_ref(&dirs),
        &state,
    );
    let found = found.for_suite(&folkvang.id);
    let status = suite_status_with_found(folkvang, &m.version, Some(&inst), platform, found);
    assert_eq!(status, SuiteStatus::FoundOnDisk);
    assert!(status.can_uninstall());
    assert!(!SuiteStatus::NotInstalled.can_uninstall());
    assert!(
        !SuiteStatus::Missing {
            installed: "0.3.0".into()
        }
        .can_uninstall()
    );
}

/// The bytes around EraVerb's ID in the real v0.3.0 Windows build.
const ERAVERB: &str = "\0com.folkvangaudio.eraverb`CLAP_ID` contains";

/// A VST3-style bundle whose binary holds `contents`.
fn write_bundle(bundle: &std::path::Path, contents: &str) {
    let binary = bundle.join("Contents/x86_64-win/plugin.vst3");
    std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
    std::fs::write(binary, contents).unwrap();
}

/// IDs read from the real v0.3.0 Windows binaries, one per naming pattern.
#[test]
fn plugin_ids_match_the_released_binaries() {
    let m = fixture();
    let id = |suite_id: &str, plugin: &str| {
        let suite = m.suites.iter().find(|s| s.id == suite_id).unwrap();
        let p = suite.plugins.iter().find(|p| p.name == plugin).unwrap();
        p.plugin_id(&suite.name)
    };
    assert_eq!(id("folkvang", "EraVerb"), "com.folkvangaudio.eraverb");
    assert_eq!(id("audiocrew", "DragTime"), "com.audiocrew.dragtime");
    assert_eq!(id("breakers", "C-FET 76"), "com.breakersaudio.c-fet-76");
    assert_eq!(id("breakers", "V-PEQ 1A"), "com.breakersaudio.v-peq-1a");
    assert_eq!(id("breakers", "B-Pitch RT"), "com.breakersaudio.b-pitch-rt");
    assert_eq!(
        id("fantastic", "Contour EQ"),
        "com.fantasticplugins.contour-eq"
    );
    assert_eq!(
        id("aldebaran", "VocalPitch Pro"),
        "com.aldebaranaudio.vocalpitch-pro"
    );

    // An `id` in the manifest wins over the naming rule.
    let mut plugin = m.suites[0].plugins[0].clone();
    plugin.id = Some("com.example.custom".into());
    assert_eq!(plugin.plugin_id("Anything"), "com.example.custom");
}
