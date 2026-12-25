//! Installing and removing a suite from its release zip.
//!
//! Zip layout (from VST_Craft's release workflow):
//!
//! ```text
//! Breakers Audio/Vintage Series/V-Tape 37.vst3/...   (a folder bundle)
//! Breakers Audio/Vintage Series/V-Tape 37.clap       (a file on Windows, a bundle on macOS)
//! Breakers Audio/User Guides/V-Tape 37 User Guide.pdf
//! Folkvang Audio/EraVerb.vst3/...                    (suites without series)
//! ```
//!
//! Every `.vst3` / `.clap` item keeps its suite and series folders inside the standard VST3 /
//! CLAP folder, e.g. `.../VST3/Breakers Audio/Vintage Series/V-Tape 37.vst3` and
//! `.../VST3/Folkvang Audio/EraVerb.vst3`. Guides go to `<guides>/<Suite name>/`.
//!
//! Older copies of the same plugins sitting directly in the VST3 / CLAP folder (the place the
//! VST_Craft README told people to copy them by hand) are removed, so hosts don't find each
//! plugin twice. Suite and series folders left empty by an update or uninstall are removed too.
//!
//! The zip is first extracted to a staging folder; only once that worked are old copies swapped
//! for new ones.

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::paths::{Format, InstallDirs};
use crate::state::{InstalledSuite, now_unix};

/// Where one zip entry goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    /// Final path of this entry.
    pub dest: PathBuf,
    /// The installed item it belongs to (a plugin bundle, or the suite's guide folder).
    pub root: PathBuf,
    /// For plugins, where a hand-copied older copy would sit: directly in the format folder.
    pub flat: Option<PathBuf>,
}

/// Maps a path inside the zip to its install location, or `None` to skip it.
pub fn map_entry(entry: &Path, suite_name: &str, dirs: &InstallDirs) -> Option<Mapped> {
    let parts: Vec<&str> = entry
        .components()
        .map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    // Skip macOS zip clutter.
    if parts.iter().any(|p| *p == "__MACOSX" || *p == ".DS_Store") {
        return None;
    }
    // parts[0] is the suite folder; a plugin can't be the suite folder itself. The suite and
    // series folders (parts[..i]) are kept under the format folder.
    for (i, part) in parts.iter().enumerate().skip(1) {
        if let Some(format) = Format::from_file_name(part) {
            let base = dirs.plugin_dir(format);
            let root = join_all(base, &parts[..=i]);
            let dest = join_all(&root, &parts[i + 1..]);
            return Some(Mapped {
                dest,
                root,
                flat: Some(base.join(part)),
            });
        }
    }
    if let Some(j) = parts.iter().position(|p| *p == "User Guides")
        && j + 1 < parts.len()
    {
        let root = dirs.guides.join(suite_name);
        let dest = join_all(&root, &parts[j + 1..]);
        return Some(Mapped {
            dest,
            root,
            flat: None,
        });
    }
    None
}

fn join_all(base: &Path, parts: &[&str]) -> PathBuf {
    parts.iter().fold(base.to_path_buf(), |p, s| p.join(s))
}

/// Installs `zip_path` (already verified) for `suite_name`, replacing what `previous` installed.
/// `staging` must be an empty folder (it is left with leftovers for the caller to delete).
pub fn install_zip(
    zip_path: &Path,
    suite_name: &str,
    version: &str,
    dirs: &InstallDirs,
    previous: Option<&InstalledSuite>,
    staging: &Path,
    progress: &mut dyn FnMut(&str),
) -> Result<InstalledSuite> {
    let file =
        File::open(zip_path).with_context(|| format!("Could not open {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("The download is not a valid zip")?;

    // 1. Extract into staging, remembering final destinations.
    //    Staging mirrors the final paths: staging/<index of root>/<rel path>.
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut flats: BTreeSet<PathBuf> = BTreeSet::new();
    let root_index = |root: &PathBuf, roots: &mut Vec<PathBuf>| -> usize {
        roots.iter().position(|r| r == root).unwrap_or_else(|| {
            roots.push(root.clone());
            roots.len() - 1
        })
    };

    progress("Unpacking");
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(name) = entry.enclosed_name() else {
            continue; // unsafe path (absolute or with ..): ignore
        };
        let Some(mapped) = map_entry(&name, suite_name, dirs) else {
            continue;
        };
        let idx = root_index(&mapped.root, &mut roots);
        flats.extend(mapped.flat.clone());
        let rel = mapped
            .dest
            .strip_prefix(&mapped.root)
            .expect("dest is under root")
            .to_path_buf();
        let staged_root = staging.join(idx.to_string()).join(file_name(&mapped.root));
        let staged = if rel.as_os_str().is_empty() {
            staged_root
        } else {
            staged_root.join(rel)
        };

        if entry.is_dir() {
            std::fs::create_dir_all(&staged)?;
            continue;
        }
        if let Some(parent) = staged.parent() {
            std::fs::create_dir_all(parent)?;
        }
        #[cfg(unix)]
        if entry.is_symlink() {
            let mut target = String::new();
            std::io::Read::read_to_string(&mut entry, &mut target)?;
            std::os::unix::fs::symlink(target, &staged)?;
            continue;
        }
        let mut out = File::create(&staged)
            .with_context(|| format!("Could not unpack to {}", staged.display()))?;
        std::io::copy(&mut entry, &mut out)?;
        drop(out);
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(mode & 0o7777))?;
        }
    }

    if !roots
        .iter()
        .any(|r| r.starts_with(&dirs.vst3) || r.starts_with(&dirs.clap))
    {
        bail!("The download has no VST3 or CLAP plugins for {suite_name}. Nothing was installed.");
    }

    // 2. Swap staged items into place.
    for (idx, root) in roots.iter().enumerate() {
        progress(&format!("Installing {}", file_name(root)));
        let staged = staging.join(idx.to_string()).join(file_name(root));
        if let Some(parent) = root.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Could not create {}", parent.display()))?;
        }
        remove_path(root)?;
        move_path(&staged, root)?;
        #[cfg(target_os = "macos")]
        clear_quarantine(root);
    }

    let new: BTreeSet<&PathBuf> = roots.iter().collect();

    // 3. Remove hand-copied older copies sitting directly in the format folder.
    for flat in flats.iter().filter(|f| !new.contains(f)) {
        if std::fs::symlink_metadata(flat).is_ok() {
            progress(&format!("Removing older copy {}", flat.display()));
            remove_path(flat)?;
        }
    }

    // 4. Remove items the previous version installed that are gone from this one.
    if let Some(prev) = previous {
        for old in prev.paths.iter().filter(|p| !new.contains(p)) {
            progress(&format!("Removing {}", file_name(old)));
            remove_path(old)?;
            prune_empty_parents(old, prev.dirs_or(dirs));
        }
    }

    Ok(InstalledSuite {
        version: version.trim_start_matches('v').to_owned(),
        installed_at: now_unix(),
        paths: roots,
        dirs: Some(dirs.clone()),
    })
}

/// Removes everything a suite installed, and the suite/series folders that leaves empty.
/// `fallback` is used for pruning when the record has no folders (older records).
pub fn uninstall(suite: &InstalledSuite, fallback: &InstallDirs) -> Result<()> {
    let dirs = suite.dirs_or(fallback);
    for path in &suite.paths {
        remove_path(path)?;
        prune_empty_parents(path, dirs);
    }
    Ok(())
}

/// Removes now-empty folders above `path`, stopping at the VST3 / CLAP / guides folders.
pub fn prune_empty_parents(path: &Path, dirs: &InstallDirs) {
    let bases = [&dirs.vst3, &dirs.clap, &dirs.guides];
    let Some(base) = bases.iter().find(|b| path.starts_with(b)) else {
        return;
    };
    let mut dir = path.parent();
    while let Some(d) = dir {
        if d == base.as_path() || !d.starts_with(base) {
            break;
        }
        // remove_dir only succeeds on empty folders.
        if std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Deletes a file, symlink or folder; missing is fine.
pub fn remove_path(path: &Path) -> Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("Could not access {}", path.display())),
    };
    let result = if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    result.with_context(|| {
        format!(
            "Could not remove {}. If a DAW is open and has the plugin loaded, close it and try again.",
            path.display()
        )
    })
}

/// Rename, falling back to copy + delete when staging is on another drive.
pub fn move_path(from: &Path, to: &Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_recursive(from, to).with_context(|| format!("Could not install {}", to.display()))?;
    let _ = remove_path(from);
    Ok(())
}

fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    #[cfg(unix)]
    if meta.file_type().is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    if meta.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// Belt and braces: our own downloads aren't quarantined, but clear it in case.
#[cfg(target_os = "macos")]
fn clear_quarantine(path: &Path) {
    let _ = std::process::Command::new("/usr/bin/xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(path)
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn dirs(base: &Path) -> InstallDirs {
        InstallDirs {
            vst3: base.join("VST3"),
            clap: base.join("CLAP"),
            guides: base.join("Guides"),
        }
    }

    #[test]
    fn maps_series_bundles_guides_and_skips_junk() {
        let d = dirs(Path::new("/x"));
        let m = map_entry(
            Path::new(
                "Breakers Audio/Vintage Series/V-Tape 37.vst3/Contents/x86_64-win/V-Tape 37.vst3",
            ),
            "Breakers Audio",
            &d,
        )
        .unwrap();
        assert_eq!(
            m.root,
            d.vst3.join("Breakers Audio/Vintage Series/V-Tape 37.vst3")
        );
        assert_eq!(
            m.dest,
            d.vst3.join(
                "Breakers Audio/Vintage Series/V-Tape 37.vst3/Contents/x86_64-win/V-Tape 37.vst3"
            )
        );
        assert_eq!(m.flat, Some(d.vst3.join("V-Tape 37.vst3")));

        // No series folder: the plugin sits in the suite folder.
        let m = map_entry(
            Path::new("Folkvang Audio/EraVerb.clap"),
            "Folkvang Audio",
            &d,
        )
        .unwrap();
        assert_eq!(m.root, d.clap.join("Folkvang Audio/EraVerb.clap"));
        assert_eq!(m.dest, m.root);

        let m = map_entry(
            Path::new("Folkvang Audio/User Guides/EraVerb User Guide.pdf"),
            "Folkvang Audio",
            &d,
        )
        .unwrap();
        assert_eq!(m.root, d.guides.join("Folkvang Audio"));
        assert_eq!(
            m.dest,
            d.guides.join("Folkvang Audio/EraVerb User Guide.pdf")
        );
        assert_eq!(m.flat, None);

        assert_eq!(
            map_entry(
                Path::new("__MACOSX/Folkvang Audio/._EraVerb.clap"),
                "Folkvang Audio",
                &d
            ),
            None
        );
        assert_eq!(
            map_entry(Path::new("Folkvang Audio/readme.txt"), "Folkvang Audio", &d),
            None
        );
        assert_eq!(
            map_entry(
                Path::new("Folkvang Audio/User Guides/"),
                "Folkvang Audio",
                &d
            ),
            None
        );
    }

    #[test]
    fn rejects_archive_paths_that_escape_the_install_roots() {
        let d = dirs(Path::new("/x"));
        for entry in [
            "../Escape.vst3",
            "Suite/../../Escape.vst3",
            "/absolute/Escape.vst3",
        ] {
            assert_eq!(
                map_entry(Path::new(entry), "Suite", &d),
                None,
                "{entry} must not map outside the install roots"
            );
        }
    }

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for (name, body) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    fn read(path: PathBuf) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn installs_updates_and_uninstalls() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(&tmp.path().join("dest"));

        // An older hand-copied plugin directly in the VST3 folder, and an unrelated one.
        std::fs::create_dir_all(d.vst3.join("A.vst3/Contents")).unwrap();
        std::fs::write(d.vst3.join("A.vst3/Contents/a.bin"), "manual").unwrap();
        std::fs::create_dir_all(d.vst3.join("Other.vst3")).unwrap();

        let v1 = tmp.path().join("v1.zip");
        make_zip(
            &v1,
            &[
                ("Suite/Core Series/A.vst3/Contents/a.bin", "a1"),
                ("Suite/Core Series/A.clap", "ca1"),
                ("Suite/Vintage Series/Old.vst3/Contents/o.bin", "o"),
                ("Suite/User Guides/A User Guide.pdf", "pdf"),
            ],
        );
        let staging = tempfile::tempdir().unwrap();
        let first = install_zip(
            &v1,
            "Suite",
            "v0.1.0",
            &d,
            None,
            staging.path(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(first.version, "0.1.0");
        assert_eq!(first.paths.len(), 4);
        assert_eq!(first.dirs.as_ref(), Some(&d), "the folders are remembered");
        assert_eq!(
            read(d.vst3.join("Suite/Core Series/A.vst3/Contents/a.bin")),
            "a1"
        );
        assert_eq!(read(d.clap.join("Suite/Core Series/A.clap")), "ca1");
        assert!(d.guides.join("Suite/A User Guide.pdf").is_file());
        assert!(
            !d.vst3.join("A.vst3").exists(),
            "the older flat copy is removed"
        );
        assert!(
            d.vst3.join("Other.vst3").exists(),
            "unrelated plugins are kept"
        );

        let v2 = tmp.path().join("v2.zip");
        make_zip(
            &v2,
            &[
                ("Suite/Core Series/A.vst3/Contents/a.bin", "a2"),
                ("Suite/Core Series/A.clap", "ca2"),
            ],
        );
        let staging = tempfile::tempdir().unwrap();
        let second = install_zip(
            &v2,
            "Suite",
            "0.2.0",
            &d,
            Some(&first),
            staging.path(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(
            read(d.vst3.join("Suite/Core Series/A.vst3/Contents/a.bin")),
            "a2"
        );
        assert!(
            !d.vst3.join("Suite/Vintage Series").exists(),
            "dropped plugins and their emptied series folder are removed"
        );
        assert!(!d.guides.join("Suite").exists());

        // The recorded folders are used, whatever the current folders are.
        uninstall(&second, &dirs(Path::new("/elsewhere"))).unwrap();
        assert!(!d.vst3.join("Suite").exists());
        assert!(!d.clap.join("Suite").exists());
        assert!(d.vst3.is_dir() && d.clap.is_dir(), "format folders stay");
        assert!(d.vst3.join("Other.vst3").exists());
    }

    #[test]
    fn refuses_zip_without_plugins() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("empty.zip");
        let mut w = zip::ZipWriter::new(File::create(&path).unwrap());
        w.start_file("Suite/notes.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        w.finish().unwrap();
        let staging = tempfile::tempdir().unwrap();
        let err = install_zip(
            &path,
            "Suite",
            "0.1.0",
            &dirs(tmp.path()),
            None,
            staging.path(),
            &mut |_| {},
        );
        assert!(err.is_err());
    }
}
