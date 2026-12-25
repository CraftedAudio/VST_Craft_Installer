<p align="center">
  <img alt="VST_Craft" src="assets/brand/vst-craft-banner.png" width="640">
</p>

# VST_Craft Installer

The desktop installer and updater for **VST_Craft**, the plug-in suites from
[Crafted Audio](https://github.com/CraftedAudio): FantasticPlugins, Breakers Audio, Nucleon Audio,
Aldebaran Audio, Folkvang Audio and Audio Crew, built in
[CraftedAudio/VST_Craft](https://github.com/CraftedAudio/VST_Craft). Written in Rust with
[egui](https://github.com/emilk/egui); runs on Windows, macOS and Linux.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/windows.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/windows-light.png">
    <img alt="VST_Craft Installer: suite library, searchable plug-in browser and a live preview of the selected plug-in"
         src="assets/screenshots/windows.png" width="900">
  </picture>
</p>

<p align="center">
  <a href="assets/screenshots/install-prompt-dark.png">
    <img alt="Install confirmation: the installer lists the six suites, plug-in and guide counts, formats, download size and destination folders before starting"
         src="assets/screenshots/install-prompt-dark.png" width="900">
  </a>
  <br>
  <sub>The install confirmation for <b>Install all new</b> — <a href="assets/screenshots/install-prompt-light.png">the light single-suite prompt</a> is the same dialog.</sub>
</p>

<p align="center">
  <a href="assets/screenshots/install-folders-expanded-dark.png">The expanded <b>Install folders</b> drawer — all paths and actions visible</a>
</p>

## Getting started

This is the recommended way to install the VST_Craft plugins: it installs any or all of the
suites, keeps them up to date, and offers new suites and plugins as they are released.

1. Download the installer for your system from the
   [latest release](https://github.com/CraftedAudio/VST_Craft_Installer/releases/latest):
   `VST_Craft-Installer-Windows-x64.zip`, `VST_Craft-Installer-macOS.zip` or
   `VST_Craft-Installer-Linux-x64.zip`.
2. **Windows:** unzip it and run `VST_Craft Installer.exe`, then approve the administrator
   prompt. The first time, Windows may show **"Windows protected your PC"**: click **More info**,
   then **Run anyway**. **macOS:** unzip it and open `VST_Craft Installer.app`; the first time,
   approve it under **System Settings > Privacy & Security > Open Anyway**. **Linux:** unzip it
   and run `vst-craft-installer`.
3. Let it install itself when it offers (Windows: Program Files with a Start menu shortcut;
   macOS: Applications). That keeps it updating itself in place, and you can delete the download.
4. Close your DAWs, then click **Install** on the suites you want, or **Install all new**.
5. Later, open the installer from the Start menu or Applications: it shows **Update all** when
   new versions are out and lists new suites ready to install. Rescan plugins in your DAW
   afterwards.

More detail is under [Using it](#using-it). The plugins themselves, their screenshots and user
guides are in [CraftedAudio/VST_Craft](https://github.com/CraftedAudio/VST_Craft).
Developer setup, architecture and release notes are in [ARCHITECTURE.md](ARCHITECTURE.md) and
[CHANGELOG.md](CHANGELOG.md).

### Pro Tools

Pro Tools loads only AAX plugins, and the VST_Craft plugins come as VST3 and CLAP only. To use
them in Pro Tools, load the VST3 versions inside a host plugin.
[Plugin Buddy](https://www.modalics.com/products/plugin-buddy-free) from Modalics is free (a
free account is needed to download it), runs as an AAX plugin on Windows and macOS, and hosts
chains of VST3 effects and instruments:

1. Install the suites with this installer, then install Plugin Buddy.
2. In Pro Tools, insert **Plugin Buddy** on a track.
3. In Plugin Buddy, scan for plugins and load the one you want.

This route isn't tested by us. Report problems in
[VST_Craft Issues](https://github.com/CraftedAudio/VST_Craft/issues).

## What it does

- Reads `manifest.json` from the latest VST_Craft release (schema 1, see
  [tests/fixtures/manifest.json](tests/fixtures/manifest.json)).
- Lists every suite in the side bar with its emblem and status: up to date, update available, new,
  installed outside the installer, or files missing. **Update all** and **Install all new** handle
  several at once.
- Opens a searchable **plug-in browser** for the selected suite. The list is grouped by series and
  each plug-in has its real interface preview, role, description, position in the suite, formats,
  platforms and user-guide availability. Search covers names, roles, descriptions and series;
  Up/Down/Home/End move through the list and Escape clears the search. A plug-in from a newer
  release that is not in the bundled catalogue still lists normally and shows a placeholder.
- The 58 previews are embedded WebP images (1.7 MB on disk). They are decoded on worker threads and
  kept in a bounded texture cache, so selecting a plug-in does not block the UI or load every image
  into memory.
- Every Install, Update or Reinstall action — all suites or one suite — first opens a confirmation
  modal. It names what will change, the target version and platform, plug-in/guide counts, formats,
  download size and whether standard or custom folders are used. Nothing downloads until the
  primary button is chosen; Cancel, Escape or clicking outside leaves everything untouched.
- Opens maximized and fits the interface scale to the real window size (0.78× to 2.0×) so it fills
  a large display and stays usable on a small one. Restoring the window returns to 100%.
  `VST_CRAFT_UI_SIZE` pins both size and scale for exact-layout design reviews.
- The top bar shows today's local date next to the latest release tag; hover the tag to see the
  release date. **Install folders** opens a drawer sized to a quarter of the window so all three
  folder rows, their full paths and actions stay readable.
- Uses the bundled **Schibsted Grotesk** variable typeface (SIL OFL 1.1), measured type weights and
  drawn line icons. A compact theme switch beside **Check for updates** shows a sun in dark mode and
  a moon in light mode. It switches the whole window and remembers the choice in `settings.json`;
  with no saved choice it follows the operating system. Both themes share one token table. If
  saving the theme or folders fails, the error banner has a close button on its right.
- Downloads the suite zip for this platform and checks its size and SHA-256 against the manifest
  before anything is installed.
- Installs VST3 and CLAP plugins to the standard folders (or folders the user picks, see below)
  and the PDF user guides next to them:

  | | VST3 | CLAP | User guides |
  |---|---|---|---|
  | Windows | `C:\Program Files\Common Files\VST3` | `C:\Program Files\Common Files\CLAP` | `C:\Users\Public\Documents\Crafted Audio\<Suite>` |
  | macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` | `~/Documents/Crafted Audio/<Suite>` |
  | Linux | `~/.vst3` | `~/.clap` | `~/Documents/Crafted Audio/<Suite>` |

  Plugins keep the suite and series folders from the zip inside each format folder, e.g.
  `VST3/Breakers Audio/Vintage Series/V-Tape 37.vst3` or `CLAP/Folkvang Audio/EraVerb.clap`.
  Copies of the same plugins sitting directly in the VST3 / CLAP folder (where the VST_Craft
  README said to copy them by hand) are removed when a suite is installed, so hosts don't list
  them twice. Suite and series folders left empty by an update or **Uninstall** are deleted.
- Finds installed copies for status and uninstalling with a bounded, case-insensitive scan of the
  chosen, standard, system-wide, remembered and `VST3_PATH` / `CLAP_PATH` folders. It searches
  nested vendor and series folders, treats a `.vst3` bundle as a single match (without searching
  inside it), and doesn't follow symlinks. Results are cached and refreshed when the catalog
  loads, folders change, an operation finishes, or the window regains focus. This is not a
  whole-disk search.
- Lets the user pick other folders (or make new ones) under **Install folders** at the bottom
  of the window; **Use default** goes back to the standard folder. **Copy path** copies a
  folder's path for pasting into a DAW's plug-in folder settings (needed for custom folders,
  since most DAWs only scan the standard ones on their own). The choice is saved in
  `settings.json` and used for new installs. Each installed suite remembers the folders it went
  into, so updates, reinstalls, **Uninstall** and **User guides** use those folders without asking
  again, even if the folders for new installs change later. To move a suite, remove it and
  install it again.
- Keeps track of what it installed, and where, in `installed.json` (Windows:
  `C:\ProgramData\Crafted Audio\VST_Craft Installer`; macOS: `~/Library/Application
  Support/Crafted Audio/VST_Craft Installer`; Linux:
  `~/.local/share/Crafted Audio/VST_Craft Installer`). Updates remove plugins that were dropped
  from a suite.
- **Uninstall** is shown in every suite header but is disabled when that suite isn't installed
  (nothing recorded and nothing found on disk). It removes the plugins and user guides the
  installer placed, plus matching copies found by the scanner, including ones copied by hand.
  A checkbox also deletes the user's own files the suite's plugins
  saved (presets, settings, drum kits, grooves, recorded audio), in `Documents/<Suite>` and
  `<temp>/<Suite>`; it's off by default, so removing to move to another folder keeps them. When
  only those files are left, a separate **Saved files…** action offers to delete them. The files
  belong to the signed-in user; on Windows the installer finds them as long as that user approves
  the admin prompt (a different admin account would have its own Documents folder).
- Warns when a DAW is running and asks before installing or removing.
- Installs itself (Windows: Program Files, Start menu and desktop shortcuts, Settings > Apps;
  macOS: moves itself to Applications), see [Using it](#using-it).
- Updates itself from the latest release of this repo.

## Using it

**Windows:** unzip `VST_Craft-Installer-Windows-x64.zip` and run `VST_Craft Installer.exe`.
It asks for administrator rights because the plugin folders are under `Program Files`.

The installer isn't code-signed (it's a free, open-source project), so the first time Windows
may show **"Windows protected your PC"** with only a **Don't run** button. Click **More info**,
check that the app is `VST_Craft Installer.exe`, then click **Run anyway**. This only happens
for the downloaded copy; once it's installed, it starts and updates itself without the warning.

The first time, it offers to install itself in `C:\Program Files\Crafted Audio\VST_Craft
Installer` with a Start menu shortcut and, if wanted, a desktop shortcut (both for all users),
then restarts from there; the downloaded copy can be deleted afterwards. **Not now** keeps
running the downloaded copy, with a reminder at the top of the window. The installed copy
updates itself in place. To uninstall it, use **Settings > Apps** (it removes the program, its
  shortcuts and its entry there; plug-ins stay installed, so use **Uninstall** first to remove
those too). Running a downloaded copy when one is already installed offers to open the installed
one, or to replace it if the download is newer.

**macOS:** unzip `VST_Craft-Installer-macOS.zip` and open `VST_Craft Installer.app` (it's
ad-hoc signed, not notarized, so the first time macOS asks for approval under **System Settings >
Privacy & Security > Open Anyway**). Started from anywhere but Applications, it offers to move
itself there: it copies the app to `/Applications` (or `~/Applications` when that isn't
writable), clears the download quarantine and restarts from there. That matters for updates:
macOS runs an app opened straight from a download from a temporary read-only copy, which
self-update can't replace.

Alternatively, move it to Applications by hand and clear the quarantine once, before opening it:

```sh
xattr -dr com.apple.quarantine "/Applications/VST_Craft Installer.app"
```

## More documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — source layout, runtime design, GitHub access, building,
  testing, CI and releasing.
- [CHANGELOG.md](CHANGELOG.md) — release history and the current unreleased changes.

## License

MIT or Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE).
