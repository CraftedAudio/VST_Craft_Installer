//! Installing the installer itself, so it's easy to find again to check for updates.
//!
//! - Windows: a downloaded `VST_Craft Installer.exe` offers to install itself in
//!   `C:\Program Files\Crafted Audio\VST_Craft Installer`, with a Start menu shortcut, an
//!   optional desktop shortcut (both for all users) and an entry in Settings > Apps that runs
//!   `--uninstall`. Self-update then replaces that copy in place.
//! - macOS: an app started outside Applications offers to move itself there (and clears the
//!   download quarantine, so macOS stops running it from a read-only copy and self-update works).
//!
//! Debug builds don't offer either (`cargo run` would ask every time) unless
//! `VST_CRAFT_OFFER_SETUP` is set.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::config::{APP_NAME, VENDOR, VERSION};
use crate::selfupdate::Relaunch;

/// What the window offers when it starts.
#[derive(Debug, Clone, PartialEq)]
pub enum Offer {
    /// Windows: this isn't the installed copy. `from` is the folder it runs from.
    Install {
        from: PathBuf,
        installed: Option<InstalledCopy>,
    },
    /// macOS: the app runs from outside Applications. `translocated`: macOS runs it from a
    /// temporary read-only copy (an app opened straight from a download), so the original can't
    /// be moved, only copied.
    MoveToApplications { from: PathBuf, translocated: bool },
}

/// A copy already installed in Program Files.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledCopy {
    pub exe: PathBuf,
    /// From its Settings > Apps entry; `None` if that's missing or unreadable.
    pub version: Option<semver::Version>,
}

impl InstalledCopy {
    /// The installed copy is this version or newer, so installing this one gains nothing.
    pub fn is_current(&self) -> bool {
        let this = crate::manifest::parse_version(VERSION).expect("crate version is semver");
        self.version.as_ref().is_some_and(|v| *v >= this)
    }
}

/// What to offer, if anything.
pub fn offer() -> Option<Offer> {
    if cfg!(debug_assertions) && std::env::var_os("VST_CRAFT_OFFER_SETUP").is_none() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    #[cfg(windows)]
    return win::offer(&exe);
    #[cfg(target_os = "macos")]
    return mac::offer(&exe);
    #[allow(unreachable_code)]
    {
        let _ = exe;
        None
    }
}

/// Carries out an offer: installs this copy (adding a desktop shortcut if `desktop`), or moves
/// the app to Applications. Returns the copy to start; the caller starts it and exits.
pub fn accept(offer: &Offer, desktop: bool) -> Result<Relaunch> {
    let _ = desktop;
    match offer {
        #[cfg(windows)]
        Offer::Install { .. } => win::install(desktop),
        #[cfg(target_os = "macos")]
        Offer::MoveToApplications { from, translocated } => {
            mac::move_to_applications(from, *translocated)
        }
        #[allow(unreachable_patterns)]
        _ => anyhow::bail!("Not available on this system"),
    }
}

/// Housekeeping when the installed copy starts: refreshes the version in Settings > Apps (after
/// a self-update) and deletes the old program file an update or reinstall left behind.
pub fn on_start() {
    #[cfg(windows)]
    win::on_start();
}

/// Uninstalls the installer itself (Windows, from Settings > Apps): removes its shortcuts, its
/// Apps entry and everything in its folder except the running program, which
/// [`delete_program_after_exit`] takes care of. Plug-ins it installed stay, and so do its records
/// of them, so a reinstalled installer still knows about them.
#[cfg(windows)]
pub fn uninstall() -> Result<()> {
    win::uninstall()
}

/// After [`uninstall`]: starts a hidden `cmd` that waits a few seconds, then deletes the running
/// program and its (then empty) folders. Call it right before exiting.
#[cfg(windows)]
pub fn delete_program_after_exit() {
    win::delete_program_after_exit();
}

/// Whether a `.app` bundle is in `/Applications` or `~/Applications` (or a folder in either).
pub fn in_applications(bundle: &Path, home: Option<&Path>) -> bool {
    bundle.starts_with("/Applications")
        || home.is_some_and(|h| bundle.starts_with(h.join("Applications")))
}

/// Whether macOS runs the app from a temporary read-only copy ("App Translocation").
pub fn is_translocated(bundle: &Path) -> bool {
    bundle.to_string_lossy().contains("/AppTranslocation/")
}

/// Where the Windows installer puts itself and its shortcuts.
#[derive(Debug, Clone)]
pub struct Layout {
    /// `C:\Program Files\Crafted Audio\VST_Craft Installer`
    pub dir: PathBuf,
    /// The Start menu shortcut (all users).
    pub start_menu: PathBuf,
    /// The desktop shortcut (all users' desktop, so it's there whichever admin account
    /// approved the install).
    pub desktop: PathBuf,
}

impl Layout {
    pub fn system() -> Layout {
        let env = |name: &str, default: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(default))
        };
        let link = format!("{APP_NAME}.lnk");
        Layout {
            dir: env("ProgramFiles", r"C:\Program Files")
                .join(VENDOR)
                .join(APP_NAME),
            start_menu: env("ProgramData", r"C:\ProgramData")
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join(&link),
            desktop: env("PUBLIC", r"C:\Users\Public")
                .join("Desktop")
                .join(&link),
        }
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join(format!("{APP_NAME}.exe"))
    }

    /// Whether `exe` is the installed copy.
    pub fn is_installed_copy(&self, exe: &Path) -> bool {
        let canon = |p: &Path| {
            std::fs::canonicalize(p)
                .ok()
                .map(|p| p.to_string_lossy().to_lowercase())
        };
        match (canon(exe), canon(&self.exe())) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    /// Copies `src` over the installed program. The old file is renamed out of the way first,
    /// which works even while that copy is running; it's deleted now if possible, otherwise by
    /// [`Layout::clean_up`] the next time the installed copy starts.
    pub fn copy_program(&self, src: &Path) -> Result<()> {
        std::fs::create_dir_all(&self.dir)
            .with_context(|| format!("Could not create {}", self.dir.display()))?;
        let exe = self.exe();
        let new = self.dir.join(format!("{APP_NAME}.exe.new"));
        std::fs::copy(src, &new).with_context(|| format!("Could not write {}", new.display()))?;
        if exe.exists() {
            let old = self
                .dir
                .join(format!("{APP_NAME}.exe.old-{}", std::process::id()));
            std::fs::rename(&exe, &old)
                .with_context(|| format!("Could not replace {}", exe.display()))?;
            if let Err(e) = std::fs::rename(&new, &exe) {
                let _ = std::fs::rename(&old, &exe); // put the old version back
                return Err(e).with_context(|| format!("Could not write {}", exe.display()));
            }
            let _ = std::fs::remove_file(&old);
        } else {
            std::fs::rename(&new, &exe)
                .with_context(|| format!("Could not write {}", exe.display()))?;
        }
        Ok(())
    }

    /// Deletes program files a reinstall or update left behind.
    pub fn clean_up(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let prefix = format!("{APP_NAME}.exe.");
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(rest) = name.strip_prefix(&prefix)
                && (rest == "new" || rest.starts_with("old-"))
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use anyhow::anyhow;
    use windows::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE};

    /// The Settings > Apps entry.
    pub(super) const UNINSTALL_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\CraftedAudio.VSTCraftInstaller";

    pub fn offer(exe: &Path) -> Option<Offer> {
        let layout = Layout::system();
        if layout.is_installed_copy(exe) {
            return None;
        }
        let installed = layout.exe().is_file().then(|| InstalledCopy {
            exe: layout.exe(),
            version: registry::get_string(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, "DisplayVersion")
                .and_then(|v| crate::manifest::parse_version(&v)),
        });
        Some(Offer::Install {
            from: exe.parent()?.to_path_buf(),
            installed,
        })
    }

    pub fn install(desktop: bool) -> Result<Relaunch> {
        let layout = Layout::system();
        let exe = std::env::current_exe().context("Could not find the running program")?;
        layout.copy_program(&exe)?;
        shortcut::create(&layout.start_menu, &layout.exe())?;
        if desktop {
            shortcut::create(&layout.desktop, &layout.exe())?;
        }
        register(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, &layout)?;
        Ok(Relaunch::Exe(layout.exe()))
    }

    pub fn on_start() {
        let layout = Layout::system();
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if layout.is_installed_copy(&exe) {
            layout.clean_up();
            let _ = register(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, &layout);
        }
    }

    pub fn uninstall() -> Result<()> {
        let layout = Layout::system();
        for link in [&layout.start_menu, &layout.desktop] {
            match std::fs::remove_file(link) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(e).with_context(|| format!("Could not delete {}", link.display()));
                }
                _ => {}
            }
        }
        registry::delete_tree(HKEY_LOCAL_MACHINE, UNINSTALL_KEY)?;

        // Everything but the running program (a Windows program can't delete itself).
        let running = std::env::current_exe().ok();
        let Ok(entries) = std::fs::read_dir(&layout.dir) else {
            return Ok(()); // already gone
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if running.as_deref().is_some_and(|r| same_file(r, &path)) {
                continue;
            }
            crate::install::remove_path(&path)
                .with_context(|| format!("Could not delete {}", path.display()))?;
        }
        let _ = std::fs::remove_dir(&layout.dir); // when not running from it
        if let Some(vendor) = layout.dir.parent() {
            let _ = std::fs::remove_dir(vendor); // only if empty
        }
        Ok(())
    }

    pub fn delete_program_after_exit() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let layout = Layout::system();
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if !exe.starts_with(&layout.dir) {
            return;
        }
        let vendor = layout.dir.parent().unwrap_or(&layout.dir);
        // `ping` is the usual way to wait in cmd without a console; `rmdir` without /s only
        // removes empty folders.
        let script = format!(
            "/d /s /c \"ping -n 4 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\" & rmdir \"{}\"\"",
            exe.display(),
            layout.dir.display(),
            vendor.display()
        );
        let _ = std::process::Command::new("cmd.exe")
            .raw_arg(script)
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    fn same_file(a: &Path, b: &Path) -> bool {
        match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }

    /// Writes the Settings > Apps entry under `root\key`.
    pub(super) fn register(root: HKEY, key: &str, layout: &Layout) -> Result<()> {
        let exe = layout.exe();
        let size_kb = std::fs::metadata(&exe).map(|m| m.len() / 1024).unwrap_or(0);
        let k = registry::Key::create(root, key)?;
        k.set_string("DisplayName", APP_NAME)?;
        k.set_string("DisplayVersion", VERSION)?;
        k.set_string("Publisher", VENDOR)?;
        k.set_string("DisplayIcon", &format!("{},0", exe.display()))?;
        k.set_string("InstallLocation", &layout.dir.display().to_string())?;
        k.set_string(
            "UninstallString",
            &format!("\"{}\" --uninstall", exe.display()),
        )?;
        let url = format!("https://github.com/{}", crate::config::INSTALLER_REPO);
        k.set_string("URLInfoAbout", &url)?;
        k.set_string("HelpLink", &url)?;
        k.set_dword("NoModify", 1)?;
        k.set_dword("NoRepair", 1)?;
        k.set_dword("EstimatedSize", u32::try_from(size_kb).unwrap_or(u32::MAX))?;
        Ok(())
    }

    pub(super) mod registry {
        use super::*;
        use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
        use windows::Win32::System::Registry::{
            KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
        };
        use windows::core::{HSTRING, PCWSTR};

        pub struct Key(HKEY);

        impl Drop for Key {
            fn drop(&mut self) {
                unsafe {
                    let _ = RegCloseKey(self.0);
                }
            }
        }

        impl Key {
            pub fn create(root: HKEY, path: &str) -> Result<Key> {
                let mut key = HKEY::default();
                unsafe {
                    RegCreateKeyExW(
                        root,
                        &HSTRING::from(path),
                        None,
                        PCWSTR::null(),
                        REG_OPTION_NON_VOLATILE,
                        KEY_WRITE,
                        None,
                        &mut key,
                        None,
                    )
                }
                .ok()
                .with_context(|| format!("Could not write the registry key {path}"))?;
                Ok(Key(key))
            }

            pub fn set_string(&self, name: &str, value: &str) -> Result<()> {
                let bytes: Vec<u8> = value
                    .encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect();
                unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, REG_SZ, Some(&bytes)) }
                    .ok()
                    .with_context(|| format!("Could not write the registry value {name}"))
            }

            pub fn set_dword(&self, name: &str, value: u32) -> Result<()> {
                let bytes = value.to_le_bytes();
                unsafe {
                    RegSetValueExW(self.0, &HSTRING::from(name), None, REG_DWORD, Some(&bytes))
                }
                .ok()
                .with_context(|| format!("Could not write the registry value {name}"))
            }
        }

        pub fn get_string(root: HKEY, path: &str, name: &str) -> Option<String> {
            let mut buf = [0u16; 256];
            let mut size = std::mem::size_of_val(&buf) as u32;
            unsafe {
                RegGetValueW(
                    root,
                    &HSTRING::from(path),
                    &HSTRING::from(name),
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut size),
                )
            }
            .ok()
            .ok()?;
            let len = (size as usize / 2).saturating_sub(1).min(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }

        /// Deletes a key and everything under it; a missing key is fine.
        pub fn delete_tree(root: HKEY, path: &str) -> Result<()> {
            let err = unsafe { RegDeleteTreeW(root, &HSTRING::from(path)) };
            if err == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            err.ok()
                .map_err(|e| anyhow!("Could not delete the registry key {path}: {e}"))
        }
    }

    pub(super) mod shortcut {
        use super::*;
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{HSTRING, Interface};

        /// Writes a `.lnk` shortcut to `target` (replacing one already there). Runs on its own
        /// thread so COM is set up the way the shell link needs, whatever the caller's thread
        /// already uses.
        pub fn create(link: &Path, target: &Path) -> Result<()> {
            if let Some(parent) = link.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("Could not create {}", parent.display()))?;
            }
            let (link, target) = (link.to_owned(), target.to_owned());
            std::thread::spawn(move || write(&link, &target))
                .join()
                .map_err(|_| anyhow!("Could not create the shortcut"))?
        }

        fn write(link: &Path, target: &Path) -> Result<()> {
            unsafe {
                let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let result = (|| -> windows::core::Result<()> {
                    let shell_link: IShellLinkW =
                        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    shell_link.SetPath(&HSTRING::from(target.as_os_str()))?;
                    if let Some(dir) = target.parent() {
                        shell_link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
                    }
                    shell_link.SetDescription(&HSTRING::from(
                        "Install and update the VST_Craft plug-in suites",
                    ))?;
                    shell_link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
                    shell_link
                        .cast::<IPersistFile>()?
                        .Save(&HSTRING::from(link.as_os_str()), true)
                })();
                if init.is_ok() {
                    CoUninitialize();
                }
                result.with_context(|| format!("Could not create {}", link.display()))
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::process::Command;

    pub fn offer(exe: &Path) -> Option<Offer> {
        let bundle = crate::selfupdate::current_app_bundle(exe)?;
        if in_applications(&bundle, dirs::home_dir().as_deref()) {
            return None;
        }
        Some(Offer::MoveToApplications {
            translocated: is_translocated(&bundle),
            from: bundle,
        })
    }

    /// Copies the bundle to `/Applications` (or `~/Applications` when that isn't writable),
    /// clears the quarantine on the copy, and deletes the original if it can.
    pub fn move_to_applications(bundle: &Path, translocated: bool) -> Result<Relaunch> {
        let name = bundle.file_name().context("The app has no name")?;
        let system = PathBuf::from("/Applications");
        let dir = if tempfile::tempfile_in(&system).is_ok() {
            system
        } else {
            let home = dirs::home_dir().context("No home folder")?;
            let dir = home.join("Applications");
            std::fs::create_dir_all(&dir)
                .with_context(|| format!("Could not create {}", dir.display()))?;
            dir
        };
        let dest = dir.join(name);
        let partial = dir.join(format!(
            ".{}.partial-{}",
            name.to_string_lossy(),
            std::process::id()
        ));

        let status = Command::new("/usr/bin/ditto")
            .arg(bundle)
            .arg(&partial)
            .status()
            .context("Could not run ditto")?;
        if !status.success() {
            let _ = crate::install::remove_path(&partial);
            anyhow::bail!(
                "Could not copy the app to {}. Drag it there in Finder instead.",
                dir.display()
            );
        }
        let _ = Command::new("/usr/bin/xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(&partial)
            .status();

        if dest.exists() {
            let old = dir.join(format!(
                ".{}.old-{}",
                name.to_string_lossy(),
                std::process::id()
            ));
            std::fs::rename(&dest, &old)
                .with_context(|| format!("Could not replace {}", dest.display()))?;
            if let Err(e) = std::fs::rename(&partial, &dest) {
                let _ = std::fs::rename(&old, &dest); // put the old version back
                let _ = crate::install::remove_path(&partial);
                return Err(e).with_context(|| format!("Could not write {}", dest.display()));
            }
            let _ = crate::install::remove_path(&old);
        } else {
            std::fs::rename(&partial, &dest)
                .with_context(|| format!("Could not write {}", dest.display()))?;
        }
        if !translocated {
            let _ = crate::install::remove_path(bundle);
        }
        Ok(Relaunch::AppBundle(dest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_applications_folders() {
        let home = Path::new("/Users/someone");
        for (path, inside) in [
            ("/Applications/VST_Craft Installer.app", true),
            ("/Applications/Audio/VST_Craft Installer.app", true),
            ("/Users/someone/Applications/VST_Craft Installer.app", true),
            ("/Users/someone/Downloads/VST_Craft Installer.app", false),
            ("/Applications2/VST_Craft Installer.app", false),
        ] {
            assert_eq!(
                in_applications(Path::new(path), Some(home)),
                inside,
                "{path}"
            );
        }
        let translocated =
            "/private/var/folders/x/T/AppTranslocation/ABC/d/VST_Craft Installer.app";
        assert!(is_translocated(Path::new(translocated)));
        assert!(!in_applications(Path::new(translocated), Some(home)));
    }

    fn test_layout(root: &Path) -> Layout {
        Layout {
            dir: root.join("Program Files").join(VENDOR).join(APP_NAME),
            start_menu: root.join("Start Menu").join(format!("{APP_NAME}.lnk")),
            desktop: root.join("Desktop").join(format!("{APP_NAME}.lnk")),
        }
    }

    #[test]
    fn copies_the_program_over_an_installed_one() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = test_layout(tmp.path());
        let v1 = tmp.path().join("v1.exe");
        let v2 = tmp.path().join("v2.exe");
        std::fs::write(&v1, "one").unwrap();
        std::fs::write(&v2, "two").unwrap();

        assert!(!layout.is_installed_copy(&v1));
        layout.copy_program(&v1).unwrap();
        assert_eq!(std::fs::read_to_string(layout.exe()).unwrap(), "one");
        assert!(layout.is_installed_copy(&layout.exe()));
        assert!(!layout.is_installed_copy(&v1));

        layout.copy_program(&v2).unwrap();
        assert_eq!(std::fs::read_to_string(layout.exe()).unwrap(), "two");
        // Only the program is left: the old one was deleted, nothing half-written remains.
        let names: Vec<_> = std::fs::read_dir(&layout.dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [std::ffi::OsString::from(format!("{APP_NAME}.exe"))]);
    }

    #[test]
    fn cleans_up_leftovers_only() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = test_layout(tmp.path());
        std::fs::create_dir_all(&layout.dir).unwrap();
        for name in [".exe", ".exe.new", ".exe.old-123", ".exe.bak"] {
            std::fs::write(layout.dir.join(format!("{APP_NAME}{name}")), "x").unwrap();
        }
        layout.clean_up();
        let mut names: Vec<_> = std::fs::read_dir(&layout.dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [format!("{APP_NAME}.exe"), format!("{APP_NAME}.exe.bak")]
        );
    }

    #[test]
    fn installed_copy_is_current_when_same_or_newer() {
        let at = |v: Option<&str>| InstalledCopy {
            exe: PathBuf::new(),
            version: v.and_then(crate::manifest::parse_version),
        };
        assert!(at(Some(VERSION)).is_current());
        assert!(at(Some("99.0.0")).is_current());
        assert!(!at(Some("0.0.1")).is_current());
        assert!(!at(None).is_current());
    }

    #[cfg(windows)]
    #[test]
    fn writes_shortcuts_and_the_apps_entry() {
        use windows::Win32::System::Registry::HKEY_CURRENT_USER;

        let tmp = tempfile::tempdir().unwrap();
        let layout = test_layout(tmp.path());
        let src = std::env::current_exe().unwrap();
        layout.copy_program(&src).unwrap();

        win::shortcut::create(&layout.start_menu, &layout.exe()).unwrap();
        let lnk = std::fs::read(&layout.start_menu).unwrap();
        assert_eq!(&lnk[..4], &[0x4c, 0, 0, 0], "a shell link file");
        win::shortcut::create(&layout.start_menu, &layout.exe()).unwrap(); // replaces it

        // A test key under HKCU, so no admin rights are needed.
        let key = format!(
            r"Software\CraftedAudioTest\VSTCraftInstaller-{}",
            std::process::id()
        );
        win::register(HKEY_CURRENT_USER, &key, &layout).unwrap();
        let get = |name| win::registry::get_string(HKEY_CURRENT_USER, &key, name);
        assert_eq!(get("DisplayName").as_deref(), Some(APP_NAME));
        assert_eq!(get("DisplayVersion").as_deref(), Some(VERSION));
        assert_eq!(get("Publisher").as_deref(), Some(VENDOR));
        assert_eq!(
            get("UninstallString"),
            Some(format!("\"{}\" --uninstall", layout.exe().display()))
        );
        win::registry::delete_tree(HKEY_CURRENT_USER, &key).unwrap();
        assert_eq!(get("DisplayName"), None);
        win::registry::delete_tree(HKEY_CURRENT_USER, &key).unwrap(); // already gone is fine
        let _ = win::registry::delete_tree(HKEY_CURRENT_USER, r"Software\CraftedAudioTest");
    }
}
