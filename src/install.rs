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

/// Refuses recorded paths that are not below the folders saved with the installed suite.
fn validate_recorded_paths(paths: &[PathBuf], dirs: &InstallDirs) -> Result<()> {
    for path in paths {
        let mut base = None;
        for candidate in [&dirs.vst3, &dirs.clap, &dirs.guides] {
            if path.starts_with(candidate) && path != candidate.as_path() {
                base = Some(candidate);
                break;
            }
        }
        let Some(base) = base else {
            bail!(
                "Refusing to remove {}: it is outside the install folders recorded for this suite",
                path.display()
            );
        };
        // A recorded path can be missing (deleted by hand). When it exists, also make sure
        // none of its parent folders is a symlink that leads outside the recorded root.
        if std::fs::symlink_metadata(path).is_ok() {
            let parent = path
                .parent()
                .context("Recorded install path has no parent")?;
            let resolved_base = std::fs::canonicalize(base)
                .with_context(|| format!("Could not resolve {}", base.display()))?;
            let resolved_parent = std::fs::canonicalize(parent)
                .with_context(|| format!("Could not resolve {}", parent.display()))?;
            if !resolved_parent.starts_with(&resolved_base) {
                bail!(
                    "Refusing to remove {}: its parent resolves outside {}",
                    path.display(),
                    base.display()
                );
            }
        }
    }
    Ok(())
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
    if let Some(previous) = previous {
        validate_recorded_paths(&previous.paths, previous.dirs_or(dirs))?;
    }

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

    // 2. Swap staged items into place, keeping every replaced copy until all moves succeed.
    swap_new_roots(staging, &roots, dirs, progress, &mut |from, to| {
        move_path(from, to)
    })?;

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

/// An existing install item moved aside before its replacement is put in place.
struct Backup {
    /// Temporary folder beside the install item. Its destructor removes the backup.
    dir: tempfile::TempDir,
    path: PathBuf,
}

struct SwappedRoot {
    root: PathBuf,
    backup: Option<Backup>,
}

/// Moves every staged item into place, backing up existing items first. If any move fails,
/// every root already swapped (including the failed one) is restored before returning the error.
fn swap_new_roots(
    staging: &Path,
    roots: &[PathBuf],
    dirs: &InstallDirs,
    progress: &mut dyn FnMut(&str),
    move_in: &mut dyn FnMut(&Path, &Path) -> Result<()>,
) -> Result<()> {
    let mut swapped = Vec::new();
    for (idx, root) in roots.iter().enumerate() {
        progress(&format!("Installing {}", file_name(root)));
        let staged = staging.join(idx.to_string()).join(file_name(root));
        if let Some(parent) = root.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
                .with_context(|| format!("Could not create {}", parent.display()))
        {
            let problems = rollback_swaps(&mut swapped, dirs);
            return Err(with_rollback(error, problems));
        }
        let backup = match backup_existing(root) {
            Ok(backup) => backup,
            Err(error) => {
                let problems = rollback_swaps(&mut swapped, dirs);
                return Err(with_rollback(error, problems));
            }
        };
        swapped.push(SwappedRoot {
            root: root.clone(),
            backup,
        });
        if let Err(error) = move_in(&staged, root) {
            let problems = rollback_swaps(&mut swapped, dirs);
            return Err(with_rollback(error, problems));
        }
        #[cfg(target_os = "macos")]
        clear_quarantine(root);
    }
    // The old copies stay intact until every new root is in place. Dropping the temp
    // folders now removes the backups.
    drop(swapped);
    Ok(())
}

fn backup_existing(root: &Path) -> Result<Option<Backup>> {
    match std::fs::symlink_metadata(root) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("Could not inspect {}", root.display()));
        }
    }
    let parent = root
        .parent()
        .with_context(|| format!("{} has no parent folder", root.display()))?;
    let name = root
        .file_name()
        .with_context(|| format!("{} has no file name", root.display()))?;
    let dir = tempfile::Builder::new()
        .prefix(".vstcraft-backup-")
        .tempdir_in(parent)
        .with_context(|| format!("Could not create a backup folder in {}", parent.display()))?;
    let path = dir.path().join(name);
    std::fs::rename(root, &path)
        .with_context(|| format!("Could not back up {}", root.display()))?;
    Ok(Some(Backup { dir, path }))
}

fn rollback_swaps(swapped: &mut Vec<SwappedRoot>, dirs: &InstallDirs) -> Vec<String> {
    let mut problems = Vec::new();
    for item in swapped.drain(..).rev() {
        if let Err(error) = remove_path(&item.root) {
            problems.push(format!("{error:#}"));
            if let Some(backup) = item.backup {
                let kept = keep_backup(backup);
                problems.push(format!("the previous copy was kept at {}", kept.display()));
            }
            continue;
        }
        if let Some(backup) = item.backup {
            if let Err(error) = restore_backup(&item.root, backup) {
                problems.push(format!("{error:#}"));
            }
        } else {
            prune_empty_parents(&item.root, dirs);
        }
    }
    problems
}

fn restore_backup(root: &Path, backup: Backup) -> Result<()> {
    let Backup { dir, path } = backup;
    match std::fs::rename(&path, root) {
        Ok(()) => Ok(()),
        Err(error) => {
            // Never let the temp-folder destructor discard the only remaining old copy.
            let _ = dir.keep();
            Err(error).with_context(|| {
                format!(
                    "Could not restore {}. The previous copy is kept at {}",
                    root.display(),
                    path.display()
                )
            })
        }
    }
}

fn keep_backup(backup: Backup) -> PathBuf {
    let Backup { dir, path } = backup;
    let _ = dir.keep();
    path
}

fn with_rollback(error: anyhow::Error, problems: Vec<String>) -> anyhow::Error {
    if problems.is_empty() {
        error.context(
            "The install was stopped and the install folders were restored to their previous state",
        )
    } else {
        error.context(format!(
            "The install was stopped, but the rollback needs attention: {}",
            problems.join("; ")
        ))
    }
}

/// Removes everything a suite installed, and the suite/series folders that leaves empty.
/// `fallback` is used for pruning when the record has no folders (older records).
pub fn uninstall(suite: &InstalledSuite, fallback: &InstallDirs) -> Result<()> {
    let dirs = suite.dirs_or(fallback);
    validate_recorded_paths(&suite.paths, dirs)?;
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

    #[test]
    fn uninstall_validates_every_recorded_path_before_removing_anything() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(&tmp.path().join("dest"));
        let valid = d.vst3.join("Suite/A.vst3");
        std::fs::create_dir_all(&valid).unwrap();
        std::fs::write(valid.join("plugin"), "keep").unwrap();
        let outside = tmp.path().join("outside.txt");
        std::fs::write(&outside, "do not delete").unwrap();
        let suite = InstalledSuite {
            version: "1.0.0".into(),
            installed_at: 0,
            paths: vec![valid.clone(), outside.clone()],
            dirs: Some(d.clone()),
        };

        let error = uninstall(&suite, &d).unwrap_err();
        let message = format!("{error:#}");
        assert!(message.contains("outside the install folders"), "{message}");
        assert!(valid.exists(), "validation must finish before any removal");
        assert!(outside.exists(), "the outside file must be left alone");
    }

    #[test]
    fn uninstall_rejects_recorded_paths_through_symlinked_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(&tmp.path().join("dest"));
        let outside = tmp.path().join("outside");
        let outside_plugin = outside.join("A.vst3");
        std::fs::create_dir_all(&outside_plugin).unwrap();
        std::fs::write(outside_plugin.join("keep"), "keep").unwrap();
        std::fs::create_dir_all(&d.vst3).unwrap();
        let link = d.vst3.join("Suite");
        let linked = {
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&outside, &link).is_ok()
            }
            #[cfg(windows)]
            {
                std::os::windows::fs::symlink_dir(&outside, &link).is_ok()
            }
        };
        if !linked {
            // Windows without symlink privilege cannot exercise this case.
            return;
        }
        let recorded = link.join("A.vst3");
        let suite = InstalledSuite {
            version: "1.0.0".into(),
            installed_at: 0,
            paths: vec![recorded],
            dirs: Some(d.clone()),
        };

        let error = uninstall(&suite, &d).unwrap_err();
        let message = format!("{error:#}");
        assert!(message.contains("resolves outside"), "{message}");
        assert!(outside_plugin.join("keep").exists());
    }

    #[test]
    fn install_refuses_an_invalid_previous_record_before_swapping() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(&tmp.path().join("dest"));
        let old = d.vst3.join("Suite/Core Series/A.vst3");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("old.txt"), "old").unwrap();
        let outside = tmp.path().join("outside.txt");
        std::fs::write(&outside, "do not delete").unwrap();
        let previous = InstalledSuite {
            version: "1.0.0".into(),
            installed_at: 0,
            paths: vec![old.clone(), outside],
            dirs: Some(d.clone()),
        };
        let zip = tmp.path().join("new.zip");
        make_zip(&zip, &[("Suite/Core Series/A.vst3/new.txt", "new")]);
        let staging = tmp.path().join("staging");
        std::fs::create_dir_all(&staging).unwrap();

        let error = install_zip(
            &zip,
            "Suite",
            "2.0.0",
            &d,
            Some(&previous),
            &staging,
            &mut |_| {},
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("outside the install folders"),
            "{error:#}"
        );
        assert_eq!(read(old.join("old.txt")), "old");
        assert!(!old.join("new.txt").exists());
    }

    #[test]
    fn failed_swaps_restore_every_previous_root() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(&tmp.path().join("dest"));
        let first = d.vst3.join("Suite/Core Series/A.vst3");
        let second = d.clap.join("Suite/Core Series/B.clap");
        for (root, old) in [(&first, "old first"), (&second, "old second")] {
            std::fs::create_dir_all(root).unwrap();
            std::fs::write(root.join("old.txt"), old).unwrap();
        }

        let staging = tmp.path().join("staging");
        let staged = [
            staging.join("0").join(first.file_name().unwrap()),
            staging.join("1").join(second.file_name().unwrap()),
        ];
        for root in &staged {
            std::fs::create_dir_all(root).unwrap();
            std::fs::write(root.join("new.txt"), "new").unwrap();
        }
        let roots = vec![first.clone(), second.clone()];
        let mut calls = 0;
        let result = swap_new_roots(&staging, &roots, &d, &mut |_| {}, &mut |from, to| {
            calls += 1;
            if calls == 2 {
                std::fs::write(to, "partial new file")?;
                anyhow::bail!("injected move failure");
            }
            move_path(from, to)
        });

        let error = result.expect_err("the second move must fail");
        let message = format!("{error:#}");
        assert!(message.contains("injected move failure"), "{message}");
        assert!(
            message.contains("restored to their previous state"),
            "{message}"
        );
        assert_eq!(read(first.join("old.txt")), "old first");
        assert_eq!(read(second.join("old.txt")), "old second");
        assert!(!first.join("new.txt").exists());
        assert!(!second.join("new.txt").exists());
        for parent in [first.parent().unwrap(), second.parent().unwrap()] {
            let leftovers: Vec<_> = std::fs::read_dir(parent)
                .unwrap()
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(".vstcraft-backup-"))
                .collect();
            assert!(leftovers.is_empty(), "{leftovers:?}");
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
        for parent in [&d.vst3, &d.clap] {
            let backup_dirs: Vec<_> = std::fs::read_dir(parent.join("Suite/Core Series"))
                .unwrap()
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(".vstcraft-backup-"))
                .collect();
            assert!(
                backup_dirs.is_empty(),
                "backups must be removed: {backup_dirs:?}"
            );
        }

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
