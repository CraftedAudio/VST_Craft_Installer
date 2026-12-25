<p align="center">
  <img alt="VST_Craft" src="assets/brand/vst-craft-banner.png" width="640">
</p>

# VST_Craft Installer

The desktop installer and updater for **VST_Craft**, the plug-in suites from
[Crafted Audio](#crafted-audio): FantasticPlugins, Breakers Audio, Nucleon Audio, Aldebaran
Audio, Folkvang Audio and Audio Crew, built in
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

## Getting started

This is the recommended way to install the VST_Craft plugins: it installs any or all of the
suites, keeps them up to date, and offers new suites and plugins as they are released.

1. Download the installer for your system from the
   [latest release](https://github.com/CraftedAudio/VST_Craft_Installer/releases/latest):
   `VST_Craft-Installer-Windows-x64.zip` or `VST_Craft-Installer-macOS.zip`.
2. **Windows:** unzip it and run `VST_Craft Installer.exe`, then approve the administrator
   prompt. The first time, Windows may show **"Windows protected your PC"**: click **More info**,
   then **Run anyway**. **macOS:** unzip it and open `VST_Craft Installer.app`; the first time,
   approve it under **System Settings > Privacy & Security > Open Anyway**.
3. Let it install itself when it offers (Windows: Program Files with a Start menu shortcut;
   macOS: Applications). That keeps it updating itself in place, and you can delete the download.
4. Close your DAWs, then click **Install** on the suites you want, or **Install all new**.
5. Later, open the installer from the Start menu or Applications: it shows **Update all** when
   new versions are out and lists new suites ready to install. Rescan plugins in your DAW
   afterwards.

More detail is under [Using it](#using-it). The plugins themselves, their screenshots and user
guides are in [CraftedAudio/VST_Craft](https://github.com/CraftedAudio/VST_Craft).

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
- The 57 previews are embedded WebP images (1.7 MB on disk). They are decoded on worker threads and
  kept in a bounded texture cache, so selecting a plug-in does not block the UI or load every image
  into memory.
- Every Install, Update or Reinstall action — all suites or one suite — first opens a confirmation
  modal. It names what will change, the target version and platform, plug-in/guide counts, formats,
  download size and whether standard or custom folders are used. Nothing downloads until the
  primary button is chosen; Cancel, Escape or clicking outside leaves everything untouched.
- Opens maximized and fits the interface scale to the real window size (0.78× to 2.0×) so it fills
  a large display and stays usable on a small one. Restoring the window returns to 100%.
  `VST_CRAFT_UI_SIZE` pins both size and scale for exact-layout design reviews.
- Uses the bundled **Schibsted Grotesk** variable typeface (SIL OFL 1.1), measured type weights and
  drawn line icons. A compact theme switch beside **Check for updates** shows a sun in dark mode and
  a moon in light mode. It switches the whole window and remembers the choice in `settings.json`;
  with no saved choice it follows the operating system. Both themes share one token table.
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
  Support/Crafted Audio/VST_Craft Installer`). Updates remove plugins that were dropped from a
  suite.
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

## GitHub access

The installer uses the GitHub REST API without signing in, which only works once VST_Craft (and
this repo, for self-update) are public. Anonymous API use is limited to 60 requests an hour per
IP address, which is plenty: one check makes about three requests.

While the repos are private, start the installer with a token in `VST_CRAFT_TOKEN` (or
`GITHUB_TOKEN`). Use a fine-grained token with **Contents: read-only** on the repos. The token is
only read from the environment, never stored.

```powershell
# Windows (PowerShell)
$env:VST_CRAFT_TOKEN = "github_pat_..."
cargo run
```

```sh
# macOS
VST_CRAFT_TOKEN=github_pat_... cargo run
```

`VST_CRAFT_REPO` and `VST_CRAFT_INSTALLER_REPO` (`owner/name`) point the installer at other repos,
for example a fork with test releases.

`VST_CRAFT_MANIFEST` reads a local `manifest.json` instead of the release's, to work on the
window offline:

```sh
VST_CRAFT_MANIFEST=tests/fixtures/manifest.json cargo run
```

Installs from that list download from the manifest's public URLs, so they only work once
VST_Craft is public.

## Building

Needs Rust; the version is pinned in [rust-toolchain.toml](rust-toolchain.toml) and rustup
installs it on the first build.

```sh
cargo run              # debug build, opens the window
cargo run -- --list    # print every suite's status without a window
cargo test
```

On Windows, debug builds run as the current user so `cargo run` works from a normal terminal.
Installing still needs admin, so start the terminal as administrator to test installs. Release
builds ask for admin themselves.

On Linux, building needs a C toolchain; the window loads X11/Wayland, OpenGL and xkbcommon at
run time (`libxkbcommon-dev libgl1-mesa-dev libx11-dev libwayland-dev` on Debian/Ubuntu).

Debug builds don't offer to install themselves (Windows) or move to Applications (macOS); set
`VST_CRAFT_OFFER_SETUP=1` to test that offer.

For design review, optional switches pin a state without touching the saved settings:
`VST_CRAFT_UI_SIZE=1120x760`, `VST_CRAFT_UI_THEME=light|dark`,
`VST_CRAFT_UI_SUITE=<id>` and `VST_CRAFT_UI_PLUGIN=<name>`. With a local manifest
(`VST_CRAFT_MANIFEST=tests/fixtures/manifest.json`), this writes the application's client area as
a PNG and exits:

```powershell
$env:VST_CRAFT_MANIFEST='tests/fixtures/manifest.json'
$env:VST_CRAFT_UI_CAPTURE='review.png'
cargo run
```

The size override is clamped to at least 1040×680, the minimum supported layout.
Add `VST_CRAFT_UI_DIALOG=install-all` or `install-suite` to that review run to show the install
confirmation without starting a download.
Set `VST_CRAFT_UI_DEBUG_ZOOM=1` to print each window-fit transition to stderr.

A universal macOS build (on a Mac):

```sh
rustup target add x86_64-apple-darwin aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
```

The release workflow shows how to combine them with `lipo` and wrap them in the `.app` bundle.

## Releasing

1. Set the new `version` in [Cargo.toml](Cargo.toml), run `cargo build` (updates `Cargo.lock`),
   commit and push.
2. Actions tab, **Release**, *Run workflow*, with the same version (e.g. `v0.2.0`). The run stops
   at once if the two don't match.
3. It builds Windows, macOS (universal, ad-hoc signed) and Linux (x86_64) and attaches
   `VST_Craft-Installer-Windows-x64.zip`, `VST_Craft-Installer-macOS.zip`,
   `VST_Craft-Installer-Linux-x64.zip` and `SHA256SUMS.txt` to a draft release. Check it on the Releases page, then publish it.

Installed copies find the update once the release is published (drafts and pre-releases are
ignored). Self-update checks the download against GitHub's asset digest, or `SHA256SUMS.txt`, and
refuses to update without one. Keep the asset names in step with `asset_name()` in
[src/selfupdate.rs](src/selfupdate.rs).

[CI](.github/workflows/ci.yml) runs `cargo fmt --check`, clippy and the tests on Windows, macOS and Linux.
Like Release, it only runs when started by hand (Actions tab, **CI**, *Run workflow*), never on a
push or pull request.

**Linux:** the installer is a single binary (no setup step: run it from wherever it was
unzipped; self-update replaces it in place). Suites install only where VST_Craft's
manifest has a `linux` download; until it publishes Linux builds they show as "Not available
for Linux".

## Layout

```text
src/
  main.rs        entry point (window, or --list / --version)
  app.rs         the egui window; work runs on background threads
  app/rack_ui.rs the rack-faceplate layout: suite sidebar, plug-in browser and preview stage
  ui.rs          light/dark tokens, Schibsted Grotesk weights, line icons and custom controls
  plugin_info.rs bundled plug-in roles/descriptions and the default plug-in for each suite
  plugin_previews.rs generated lookup of the embedded WebP previews
  preview.rs     background WebP decoding and the bounded preview texture cache
  catalog.rs     latest release + installed state -> statuses; install/uninstall operations
  manifest.rs    manifest.json types (schema 1)
  github.rs      GitHub API: latest release, streaming downloads with SHA-256 checks
  install.rs     zip layout -> install paths, staging and swapping files into place
  paths.rs       standard plugin, guide and state folders per platform
  scan.rs        bounded VST3 / CLAP folder crawler and search-root assembly
  state.rs       installed.json: installed suites, their files and folders
  settings.rs    settings.json: the folders picked for new installs and the theme
  setup.rs       installing the installer itself (Program Files and shortcuts / Applications)
  daw.rs         running-DAW detection
  selfupdate.rs  installer self-update
  logos.rs       embedded VST_Craft, Crafted Audio and suite emblems, cropped and scaled
  config.rs      repos, token, names
  assets/emblems/  square suite emblems (dark and light), shown in the library and headers
  assets/previews/ 57 real plug-in interface captures as WebP
  assets/logos/    <suite id>-dark.png / -light.png, from VST_Craft's Manuals/Images
  assets/brand/    VST_Craft and Crafted Audio logos, the app icon, the repo social preview
  assets/fonts/    Schibsted Grotesk variable UI font and its SIL OFL 1.1 license
assets/screenshots/ the README screenshot
examples/        make_brand_images.rs: regenerates the app icon and the README banner
build.rs         Windows manifest (admin rights for release builds), icon and version info
packaging/macos/ Info.plist for the .app bundle
tests/           integration tests; fixtures/manifest.json is the real v0.1.0 manifest
```

## Branding

The app is **VST_Craft Installer**, a Crafted Audio product: the side bar opens with the VST_Craft
icon and "Installer" wordmark and closes with the Crafted Audio mark. The icon is the waveform mark
both brands share. The files are in [assets/brand](assets/brand):

| File | Used for |
|---|---|
| `vst-craft-header.png` | VST_Craft's README header (from VST_Craft's `Manuals/Images/VST_Craft`): source of the README banner |
| `vst-craft-banner.png` | The same with transparent corners (generated): the top of this README |
| `crafted-audio-dark.png` / `-light.png` | Crafted Audio primary logo (2x): this README |
| `crafted-audio-light-alpha.png` | The light-theme mark with its white background removed, used in the side bar over the linen surface |
| `crafted-audio-mark.png` | The shared mark (the Crafted Audio GitHub org avatar, 1000 px): source of the app icon |
| `app-icon.png` / `app-icon.ico` | The app icon (generated): window, Windows `.exe` and macOS `.app` |
| `social-preview.png` | The repo's social preview (1280 x 640; VST_Craft's repo social preview, from the same folder as the header): upload it under the repo's **Settings > General > Social preview** |

`cargo run --example make_brand_images` makes the generated files: it rounds the mark's corners
into `app-icon.png` (also the source of the macOS `.icns` the release workflow makes) and
`app-icon.ico` (embedded in the Windows `.exe` by [build.rs](build.rs), which needs the Windows
SDK's `rc.exe`, installed with Visual Studio's C++ tools and on GitHub's Windows runners), and
writes `vst-craft-banner.png`. Run it again if a source image changes.

## Suite logos

The wide logos in [assets/logos](assets/logos) and the square emblems in
[assets/emblems](assets/emblems) come from VST_Craft's suite artwork, renamed to the suite id from
the manifest. The library and suite header use the emblems; a missing emblem falls back to the
suite's initial.

## Plug-in catalogue

[assets/plugins.json](assets/plugins.json) maps a suite id and plug-in name to its role, description
and preview filename in [assets/previews](assets/previews). It is installer-owned copy: the
release manifest does not carry it. The catalogue tests fail if a fixture plug-in has no preview.
When VST_Craft adds a plug-in, add its entry and WebP capture here; until then the browser shows it
from the manifest with a placeholder preview and no description, rather than breaking.

## Crafted Audio

<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/crafted-audio-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/crafted-audio-light.png">
    <img alt="Crafted Audio" src="assets/brand/crafted-audio-light.png" width="300">
  </picture>
</p>

VST_Craft and the VST_Craft Installer are made by Crafted Audio, the home of FantasticPlugins,
Breakers Audio, Nucleon Audio, Aldebaran Audio, Folkvang Audio and Audio Crew.

## License

MIT or Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE).
