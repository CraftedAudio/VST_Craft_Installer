//! Finds installed VST_Craft plug-ins under the folders a host may scan.
//!
//! Suites installed by this installer are already recorded in `installed.json`, but users also
//! copy plug-ins by hand, keep older copies in custom folders, or install the same suite in more
//! than one place. The old lookup checked only `<VST3>/<Suite>/[<Series>/]<Plugin>` and
//! `<VST3>/<Plugin>`. This scanner walks the configured and standard plug-in roots instead, at a
//! bounded depth, without following symlinks. A plug-in bundle is a match in itself, so its
//! contents are never searched for more plug-ins.
//!
//! A name match alone doesn't prove a plug-in is ours: another vendor can ship a `Latch.vst3`
//! too. [`scan_ours`] and [`is_ours`] also check that the plug-in's binary contains the ID our
//! build compiles into it ([`crate::manifest::Plugin::plugin_id`]). Copies we recorded
//! installing are trusted without reading them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::manifest::{Platform, Suite};
use crate::paths::{Format, InstallDirs, platform_search_dirs};
use crate::state::InstalledState;

/// Deepest directory level searched below a VST3 or CLAP root. Deep enough for vendor/series
/// layouts, shallow enough that a mistaken root cannot turn into a full-disk crawl.
pub const MAX_SEARCH_DEPTH: usize = 8;

/// One plug-in bundle/file that matched a suite in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FoundPlugin {
    pub path: PathBuf,
    pub format: Format,
    /// The manifest name that matched, kept for tooltips and diagnostics.
    pub plugin: String,
    /// The ID our build of this plug-in contains; see [`is_ours`].
    pub id: String,
}

/// What one scan found, keyed by suite id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanResult {
    pub suites: BTreeMap<String, Vec<FoundPlugin>>,
}

impl ScanResult {
    pub fn for_suite(&self, id: &str) -> &[FoundPlugin] {
        self.suites.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn is_empty(&self) -> bool {
        self.suites.is_empty()
    }

    /// Keeps only the matches that are ours: paths in `trusted` (recorded installs) or
    /// plug-ins whose binary contains their ID. Another vendor's same-named plug-in is dropped.
    pub fn keep_ours(&mut self, trusted: &BTreeSet<PathBuf>) {
        for found in self.suites.values_mut() {
            found.retain(|f| trusted.contains(&f.path) || is_ours(&f.path, &f.id));
        }
        self.suites.retain(|_, found| !found.is_empty());
    }
}

/// [`scan`], keeping only plug-ins that are ours ([`ScanResult::keep_ours`]). Paths recorded in
/// `installed` are trusted, so only stray copies are read.
pub fn scan_ours(
    suites: &[Suite],
    platform: Platform,
    search: &[InstallDirs],
    installed: &InstalledState,
) -> ScanResult {
    let trusted: BTreeSet<PathBuf> = installed
        .suites
        .values()
        .flat_map(|suite| suite.paths.iter().cloned())
        .collect();
    let mut result = scan(suites, platform, search);
    result.keep_ours(&trusted);
    result
}

/// Largest file read when looking for an ID. Plug-in binaries are a few to tens of MB.
const MAX_ID_FILE_SIZE: u64 = 512 * 1024 * 1024;
/// How deep inside a bundle to look for its binary (`Contents/x86_64-win/X.vst3` is 2 deep).
const MAX_BUNDLE_DEPTH: usize = 4;

/// Whether the plug-in at `path` (a file, or a bundle folder) contains `id`, i.e. it is our
/// build and not another vendor's plug-in with the same name. Unreadable files count as not
/// ours, so they are never deleted on a guess.
pub fn is_ours(path: &Path, id: &str) -> bool {
    let id = id.as_bytes();
    // `metadata` follows a top-level symlink so a linked copy can be checked; links inside
    // a bundle are not followed.
    match fs::metadata(path) {
        Ok(meta) if meta.is_dir() => bundle_contains(path, id, 0),
        Ok(meta) if meta.is_file() => file_contains(path, meta.len(), id),
        _ => false,
    }
}

fn bundle_contains(dir: &Path, id: &[u8], depth: usize) -> bool {
    let Ok(read) = fs::read_dir(dir) else {
        return false;
    };
    for entry in read.flatten() {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let found = if meta.is_file() {
            file_contains(&entry.path(), meta.len(), id)
        } else if meta.is_dir() && depth < MAX_BUNDLE_DEPTH {
            bundle_contains(&entry.path(), id, depth + 1)
        } else {
            false
        };
        if found {
            return true;
        }
    }
    false
}

fn file_contains(path: &Path, len: u64, id: &[u8]) -> bool {
    if len > MAX_ID_FILE_SIZE {
        return false;
    }
    fs::read(path).is_ok_and(|bytes| contains_id(&bytes, id))
}

/// Finds `id` not followed by another ID character, so `com.x.b-pitch` doesn't match inside
/// `com.x.b-pitch-rt`. The byte before isn't checked: compilers pack strings with no
/// separator, and in our builds the ID is followed by nih-plug's "`CLAP_ID`" message.
fn contains_id(bytes: &[u8], id: &[u8]) -> bool {
    if id.is_empty() || bytes.len() < id.len() {
        return false;
    }
    let continues_id = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b);
    bytes.windows(id.len()).enumerate().any(|(at, window)| {
        window == id
            && bytes
                .get(at + id.len())
                .is_none_or(|&next| !continues_id(next))
    })
}

struct Target {
    suite: String,
    plugin: String,
    id: String,
    format: Format,
}

/// Every folder set worth considering for detection and removal: the user's choices for new
/// installs, the platform's standard and other well-known roots, and the folders remembered by
/// each installed suite. The order is deterministic and duplicates are removed.
pub fn search_dirs(
    standard: &InstallDirs,
    configured: &InstallDirs,
    installed: &InstalledState,
) -> Vec<InstallDirs> {
    let mut sets = Vec::new();
    let mut add = |dirs: InstallDirs| {
        if !sets.contains(&dirs) {
            sets.push(dirs);
        }
    };
    add(configured.clone());
    for dirs in platform_search_dirs(standard) {
        add(dirs);
    }
    for suite in installed.suites.values() {
        if let Some(dirs) = &suite.dirs {
            add(dirs.clone());
        }
    }
    sets
}

/// Scans every distinct VST3 and CLAP folder in `search` for the suites' plug-ins.
///
/// Matching is case-insensitive and by file/bundle name (`<Plugin>.vst3` / `<Plugin>.clap`).
/// Missing and unreadable folders are ignored: an external drive that is not attached must not
/// stop the installer from showing what is available elsewhere.
pub fn scan(suites: &[Suite], platform: Platform, search: &[InstallDirs]) -> ScanResult {
    let mut targets: BTreeMap<String, Vec<Target>> = BTreeMap::new();
    for suite in suites {
        for plugin in suite.plugins_for(platform) {
            for format in Format::ALL {
                let offered = plugin.formats.is_empty()
                    || plugin
                        .formats
                        .iter()
                        .any(|f| f.eq_ignore_ascii_case(format.extension()));
                if !offered {
                    continue;
                }
                let file_name = format!("{}.{}", plugin.name, format.extension()).to_lowercase();
                targets.entry(file_name).or_default().push(Target {
                    suite: suite.id.clone(),
                    plugin: plugin.name.clone(),
                    id: plugin.plugin_id(&suite.name),
                    format,
                });
            }
        }
    }

    let mut result = ScanResult::default();
    if targets.is_empty() {
        return result;
    }

    let mut roots: Vec<&Path> = Vec::new();
    for dirs in search {
        for root in [&dirs.vst3, &dirs.clap] {
            if !roots.contains(&root.as_path()) {
                roots.push(root);
            }
        }
    }
    for root in roots {
        if root.is_dir() {
            visit(root, 0, &targets, &mut result);
        }
    }

    for found in result.suites.values_mut() {
        found.sort();
        found.dedup();
    }
    result.suites.retain(|_, found| !found.is_empty());
    result
}

fn visit(
    dir: &Path,
    depth: usize,
    targets: &BTreeMap<String, Vec<Target>>,
    result: &mut ScanResult,
) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if let Some(matches) = targets.get(&name) {
            for target in matches {
                result
                    .suites
                    .entry(target.suite.clone())
                    .or_default()
                    .push(FoundPlugin {
                        path: entry.path(),
                        format: target.format,
                        plugin: target.plugin.clone(),
                        id: target.id.clone(),
                    });
            }
            continue;
        }

        if depth >= MAX_SEARCH_DEPTH {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() || !file_type.is_dir() {
            continue;
        }
        // Plug-in bundles are directories on Windows and macOS. Never search inside one.
        if name.ends_with(".vst3") || name.ends_with(".clap") {
            continue;
        }
        visit(&entry.path(), depth + 1, targets, result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;

    fn suite() -> Suite {
        let manifest = Manifest::parse(include_str!("../tests/fixtures/manifest.json")).unwrap();
        let mut suite = manifest
            .suites
            .into_iter()
            .find(|suite| suite.id == "folkvang")
            .unwrap();
        // Make sure the fixture's plug-ins are visible on the test host.
        let key = Platform::current().key().to_owned();
        for plugin in &mut suite.plugins {
            if !plugin.platforms.contains(&key) {
                plugin.platforms.push(key.clone());
            }
        }
        suite
    }

    fn dirs(base: &Path) -> InstallDirs {
        InstallDirs {
            vst3: base.join("VST3"),
            clap: base.join("CLAP"),
            guides: base.join("Guides"),
        }
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"plugin").unwrap();
    }

    #[test]
    fn finds_nested_loose_and_mixed_case_copies() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        let suite = suite();
        let plugin = suite.plugins[0].name.clone();

        // The installer's layout, a custom vendor/series layout, and a loose copy.
        touch(&dirs.vst3.join(&suite.name).join(format!("{plugin}.vst3")));
        touch(
            &dirs
                .vst3
                .join("Other Vendor")
                .join("Older")
                .join(format!("{}.VST3", plugin.to_uppercase())),
        );
        touch(&dirs.clap.join("Loose").join(format!("{plugin}.clap")));
        touch(
            &dirs
                .vst3
                .join("Someone Else.vst3")
                .join("Contents")
                .join("unrelated"),
        );

        let result = scan(
            std::slice::from_ref(&suite),
            Platform::current(),
            std::slice::from_ref(&dirs),
        );
        let found = result.for_suite(&suite.id);
        assert_eq!(found.len(), 3, "{found:#?}");
        assert!(found.iter().any(|f| f.format == Format::Vst3));
        assert!(found.iter().any(|f| f.format == Format::Clap));
        assert!(found.iter().all(|f| {
            f.path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .eq_ignore_ascii_case(&plugin)
        }));
    }

    #[test]
    fn does_not_descend_into_bundles_or_follow_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        let suite = suite();
        let plugin = &suite.plugins[0].name;

        let unrelated_bundle = dirs.vst3.join("Other.vst3");
        touch(
            &unrelated_bundle
                .join("Contents")
                .join(format!("{plugin}.vst3")),
        );

        #[cfg(unix)]
        {
            let real = tmp.path().join("real");
            fs::create_dir_all(&real).unwrap();
            touch(&real.join(format!("{plugin}.vst3")));
            let link = dirs.vst3.join("Linked");
            if std::os::unix::fs::symlink(&real, &link).is_ok() {
                // A directory symlink must not be followed.
                let found = scan(
                    std::slice::from_ref(&suite),
                    Platform::current(),
                    std::slice::from_ref(&dirs),
                );
                assert!(found.for_suite(&suite.id).is_empty());
                // A top-level plugin symlink is itself a found plugin file/bundle.
                let plugin_link = dirs.vst3.join(format!("{plugin}.vst3"));
                if std::os::unix::fs::symlink(real.join(format!("{plugin}.vst3")), &plugin_link)
                    .is_ok()
                {
                    let found = scan(
                        std::slice::from_ref(&suite),
                        Platform::current(),
                        std::slice::from_ref(&dirs),
                    );
                    assert_eq!(found.for_suite(&suite.id).len(), 1);
                    fs::remove_file(&plugin_link).unwrap();
                }
            }
        }

        let found = scan(
            std::slice::from_ref(&suite),
            Platform::current(),
            std::slice::from_ref(&dirs),
        );
        assert!(found.for_suite(&suite.id).is_empty());
    }

    #[test]
    fn deduplicates_roots_and_results() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        let suite = suite();
        let plugin = &suite.plugins[0].name;
        let path = dirs.vst3.join(format!("{plugin}.vst3"));
        touch(&path);

        let roots = vec![dirs.clone(), dirs.clone()];
        let result = scan(std::slice::from_ref(&suite), Platform::current(), &roots);
        assert_eq!(result.for_suite(&suite.id).len(), 1);
        assert_eq!(result.for_suite(&suite.id)[0].path, path);
    }

    #[test]
    fn stops_at_the_search_depth_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        let suite = suite();
        let plugin = &suite.plugins[0].name;
        let mut deepest = dirs.vst3.clone();
        for level in 0..MAX_SEARCH_DEPTH {
            deepest.push(format!("level-{level}"));
        }
        let deepest_plugin = deepest.join(format!("{plugin}.vst3"));
        touch(&deepest_plugin);

        let found = scan(
            std::slice::from_ref(&suite),
            Platform::current(),
            std::slice::from_ref(&dirs),
        );
        assert_eq!(found.for_suite(&suite.id).len(), 1);
        assert_eq!(found.for_suite(&suite.id)[0].path, deepest_plugin);

        // At the limit the directory itself is inspected, but its child directories are not.
        touch(&deepest.join("too-deep").join(format!("{plugin}.vst3")));
        let found = scan(
            std::slice::from_ref(&suite),
            Platform::current(),
            std::slice::from_ref(&dirs),
        );
        assert_eq!(found.for_suite(&suite.id).len(), 1);
    }

    #[test]
    fn ids_match_whole_and_not_as_a_prefix_of_a_longer_id() {
        let id = b"com.breakersaudio.b-pitch";
        // As in our builds: NUL before, nih-plug's message right after.
        assert!(contains_id(b"\0com.breakersaudio.b-pitch`CLAP_ID`", id));
        assert!(
            contains_id(b"xx com.breakersaudio.b-pitch", id),
            "at the end"
        );
        assert!(
            contains_id(b"Audiocom.breakersaudio.b-pitch\0", id),
            "packed before"
        );
        assert!(!contains_id(b"\0com.breakersaudio.b-pitch-rt\0", id));
        assert!(!contains_id(b"\0com.breakersaudio.b-pitch2\0", id));
        assert!(!contains_id(b"\0com.breakersaudio.b-pitc\0", id));
        assert!(!contains_id(b"", id));
        assert!(!contains_id(b"anything", b""));
    }

    #[test]
    fn only_bundles_and_files_with_our_id_are_ours() {
        let tmp = tempfile::tempdir().unwrap();
        let id = "com.folkvangaudio.eraverb";

        // A bundle with the binary two folders down (Contents/x86_64-win/EraVerb.vst3).
        let bundle = tmp.path().join("EraVerb.vst3");
        let binary = bundle
            .join("Contents")
            .join("x86_64-win")
            .join("EraVerb.vst3");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::write(&binary, b"\0com.folkvangaudio.eraverb`CLAP_ID`").unwrap();
        assert!(is_ours(&bundle, id));

        // The same name from another vendor, as a bundle and as a single file.
        let other = tmp.path().join("other").join("EraVerb.vst3");
        let other_binary = other
            .join("Contents")
            .join("x86_64-win")
            .join("EraVerb.vst3");
        fs::create_dir_all(other_binary.parent().unwrap()).unwrap();
        fs::write(&other_binary, b"\0com.someoneelse.eraverb\0Some Vendor").unwrap();
        assert!(!is_ours(&other, id));
        let clap = tmp.path().join("EraVerb.clap");
        fs::write(&clap, b"\0com.folkvangaudio.eraverb-lite\0").unwrap();
        assert!(!is_ours(&clap, id), "a longer ID is someone else's plug-in");
        fs::write(&clap, b"\0com.folkvangaudio.eraverb\0").unwrap();
        assert!(is_ours(&clap, id));

        // Empty and missing bundles are not ours.
        let empty = tmp.path().join("Empty.vst3");
        fs::create_dir_all(&empty).unwrap();
        assert!(!is_ours(&empty, id));
        assert!(!is_ours(&tmp.path().join("missing.vst3"), id));
    }

    #[test]
    fn keep_ours_drops_lookalikes_but_trusts_recorded_installs() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        let suite = suite();
        let plugin = &suite.plugins[0];
        let id = plugin.plugin_id(&suite.name);
        let ours = dirs
            .vst3
            .join("Moved")
            .join(format!("{}.clap", plugin.name));
        let lookalike = dirs
            .clap
            .join("Other Vendor")
            .join(format!("{}.clap", plugin.name));
        let recorded = dirs
            .clap
            .join(&suite.name)
            .join(format!("{}.clap", plugin.name));
        for path in [&ours, &lookalike, &recorded] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        fs::write(&ours, format!("\0{id}`")).unwrap();
        fs::write(&lookalike, b"\0com.othervendor.lookalike\0").unwrap();
        fs::write(&recorded, b"not read: recorded installs are trusted").unwrap();

        let mut state = InstalledState::default();
        state.suites.insert(
            suite.id.clone(),
            crate::state::InstalledSuite {
                version: "0.3.0".into(),
                installed_at: 0,
                paths: vec![recorded.clone()],
                dirs: Some(dirs.clone()),
            },
        );
        let found = scan_ours(
            std::slice::from_ref(&suite),
            Platform::current(),
            std::slice::from_ref(&dirs),
            &state,
        );
        let paths: Vec<_> = found.for_suite(&suite.id).iter().map(|f| &f.path).collect();
        assert_eq!(paths.len(), 2, "{paths:#?}");
        assert!(paths.contains(&&ours) && paths.contains(&&recorded));

        // With nothing ours left, the suite drops out of the result entirely.
        fs::remove_file(&ours).unwrap();
        fs::remove_file(&recorded).unwrap();
        let found = scan_ours(
            std::slice::from_ref(&suite),
            Platform::current(),
            std::slice::from_ref(&dirs),
            &InstalledState::default(),
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn search_root_sets_include_configured_standard_and_remembered_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let standard = dirs(&tmp.path().join("standard"));
        let configured = dirs(&tmp.path().join("configured"));
        let remembered = dirs(&tmp.path().join("remembered"));
        let mut state = InstalledState::default();
        state.suites.insert(
            "folkvang".into(),
            crate::state::InstalledSuite {
                version: "0.1.0".into(),
                installed_at: 0,
                paths: Vec::new(),
                dirs: Some(remembered.clone()),
            },
        );

        let sets = search_dirs(&standard, &configured, &state);
        assert_eq!(sets[0], configured);
        assert!(sets.contains(&standard));
        assert!(sets.contains(&remembered));
        assert_eq!(
            sets.iter()
                .filter(|set| set.vst3 == configured.vst3 && set.clap == configured.clap)
                .count(),
            1
        );
    }
}
