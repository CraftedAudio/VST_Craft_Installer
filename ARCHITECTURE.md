# Architecture

This is the developer guide for **VST_Craft Installer**: how the app is put together, how to build
and test it, and how releases are produced. The user-facing guide is [README](README.md), and
released changes are listed in [CHANGELOG](CHANGELOG.md).

## At a glance

- Rust 1.99.1 (pinned in [rust-toolchain.toml](rust-toolchain.toml)), edition 2024, one desktop
  binary built on [eframe](https://github.com/emilk/eframe) / [egui](https://github.com/emilk/egui)
  0.37.
- Windows, macOS and Linux share the same code; platform-specific behaviour is behind `cfg`.
- Release metadata comes from the latest `CraftedAudio/VST_Craft` release: its schema-1
  `manifest.json` lists suites, plugins, guides and downloadable archives.
- Installer self-updates come from the latest `CraftedAudio/VST_Craft_Installer` release.
- The UI and file writes never wait on the network: downloads, checks, scans and updates run on
  worker threads.
- The visual interface is the product crate `vn-installer-ui`, vendored in this repository at
  [`crates/vn-installer-ui`](crates/vn-installer-ui) from `vecnode/vn-core` tag `v0.8.0`.
  The installer depends on it by path, not on vn-core: the rack layout and theme source sit
  beside the domain, policy, workers and the view/intent adapter, all in this repository.

## Runtime and data flow

`src/main.rs` handles `--version`, `--list` and (on Windows) `--uninstall`, then opens the single
eframe window. `InstallerApp` in `src/app.rs` owns the state. `src/app/view.rs` resolves that
state into `InstallerView`; `vn-installer-ui` draws it and returns `Intent` values, which
`src/app/intents.rs` applies after drawing.

1. **Load.** `InstallerApp::refresh` spawns two workers: `Catalog::load` fetches the latest
   VST_Craft manifest, and `selfupdate::check` asks GitHub for a newer installer. Results arrive
   over an `mpsc` channel as `Msg` values, so the UI thread only consumes ready state.
2. **Inspect.** `src/scan.rs` crawls the configured, standard, known system-wide and remembered
   plug-in folders (plus `VST3_PATH` / `CLAP_PATH`), with a depth limit and no symlink following.
   `src/catalog.rs` combines the manifest, `installed.json` and scan results into one
   `SuiteStatus` per suite: new, found on disk, up to date, update available, files missing, or
   unavailable for this platform.
3. **Resolve and draw.** `src/app/view.rs` turns catalogue, installed-state, job and folder
   facts into display values, textures and overlays. `vn-installer-ui` owns the rack-faceplate
   layout, product theme, controls, prompts and transient selection/search state. The side bar
   lists suites, the centre is a searchable per-suite plug-in browser, and the right is the
   selected plug-in's preview and detail. `src/preview.rs` still decodes WebP previews on
   workers into a bounded texture cache (six live textures, two decodes in flight); the UI
   asks for a preview through an intent and receives loaded textures in the next view.
4. **Act.** The interface returns `Intent` requests, and `src/app/intents.rs` translates them
   into the installer's own `Action` or direct state change. Install, update and reinstall
   requests first open the confirmation modal. If a DAW is running, a second confirmation
   follows. Requests are revalidated by the host; the UI never performs work. Nothing is
   downloaded before confirmation.
5. **Install.** `src/github.rs` streams an archive and checks its size and SHA-256 against the
   manifest. `src/install.rs` maps the zip's VST3, CLAP and guide entries into the target folders,
   validates the remembered paths, swaps in the new roots through same-folder backups (restoring
   them if a move fails), removes stale files, then `src/state.rs` records the suite version,
   paths and folders in `installed.json`. Uninstall validates that record before removing
   anything and also uses scanner matches.
6. **Maintain.** `src/setup.rs` installs the installer itself and its shortcuts;
   `src/selfupdate.rs` replaces an installed copy after verifying the new binary. The periodic
   `daw.rs` poll and the window-focus refresh keep running-DAW and installed-copy status current.

The machine-wide install record, `installed.json`, lives under `state_dir()` in `src/paths.rs`:

- **Windows:** `%ProgramData%\Crafted Audio\VST_Craft Installer`
- **macOS:** `~/Library/Application Support/Crafted Audio/VST_Craft Installer`
- **Linux:** `$XDG_DATA_HOME/Crafted Audio/VST_Craft Installer`
  (`~/.local/share/...` by default)

`installed.json` stores each suite's installed version, file paths and remembered folders.

Per-user preferences live separately under `preferences_dir()`:

- **Windows:** `%APPDATA%\Crafted Audio\VST_Craft Installer`
- **macOS:** `~/Library/Application Support/Crafted Audio/VST_Craft Installer`
- **Linux:** `$XDG_CONFIG_HOME/Crafted Audio/VST_Craft Installer`
  (`~/.config/...` by default)

`settings.json` there stores the optional theme and custom folders for new installs. On first
launch, `Settings::load_for_user` imports an existing pre-split `settings.json` from the
machine-wide state folder, so existing choices carry over without requiring elevation to change
the theme.
The standard plug-in and guide folders are documented in the [README](README.md#what-it-does);
`src/paths.rs` is the code's source of truth.

## Source layout

```text
src/
  main.rs           entry point (window, --list, --version, Windows --uninstall)
  app.rs            window state, background messages and eframe startup
  app/view.rs       installer state -> upstream InstallerView display data
  app/intents.rs    upstream Intent -> validated installer operations
  app/ui_tests.rs   headless integration tests of the full view/intent path
  plugin_info.rs    bundled plug-in roles/descriptions and suite defaults
  plugin_previews.rs generated lookup of embedded WebP previews
  preview.rs        worker-thread WebP decoding and bounded texture cache
  catalog.rs        latest release + installed state -> statuses and operations
  manifest.rs       manifest.json types (schema 1)
  github.rs         GitHub API, streaming downloads and checksum verification
  install.rs        zip layout -> install paths, staging and swapping files into place
  paths.rs          standard plug-in, guide and state folders per platform
  scan.rs           bounded VST3 / CLAP folder crawler and search-root assembly
  state.rs          installed.json: installed suites, their files and folders
  settings.rs       per-user settings.json: custom install folders and theme (+ legacy import)
  setup.rs          installing the installer itself (Program Files/shortcuts or Applications)
  daw.rs            running-DAW detection
  selfupdate.rs     installer self-update
  logos.rs          embedded VST_Craft, Crafted Audio and suite emblems
  config.rs         repositories, optional token and environment overrides
crates/
  vn-installer-ui/  in-repo interface crate: rack layout, palette, controls, view and intent types
assets/
  emblems/          square suite emblems (dark and light) for the library and headers
  previews/         58 real plug-in interface captures as WebP (1.7 MB)
  logos/            <suite id>-dark.png / -light.png, from VST_Craft's Manuals/Images
  brand/            VST_Craft and Crafted Audio logos, app icon and social preview
  plugins.json      bundled plug-in copy and preview lookup
assets/screenshots/ README captures and the expanded Install folders drawer
examples/           make_brand_images.rs: regenerates the app icon and README banner
build.rs            Windows manifest (admin rights for release builds), icon and version info
packaging/macos/    Info.plist for the .app bundle
tests/              integration tests; fixtures/manifest.json is the real v0.3.0 manifest
mockups/            rack-faceplate HTML/JS design reference (not shipped in the app)
```

The rack layout, product palette and Schibsted Grotesk font live in the in-repo
[`crates/vn-installer-ui`](crates/vn-installer-ui/README.md) crate, copied from
[`vn-core/crates/vn-installer-ui`](https://github.com/vecnode/vn-core/tree/v0.8.0/crates/vn-installer-ui)
at tag `v0.8.0` (commit `f93d0e9`). Its provenance, attribution and update procedure are in the
crate README; the original boundary and cutover record are in upstream
[`vn-core/docs/INSTALLER-UI.md`](https://github.com/vecnode/vn-core/blob/v0.8.0/docs/INSTALLER-UI.md).
The upstream copy is unchanged and the installer no longer depends on it. As a workspace member
the crate is formatted, linted and tested with the installer. This repository's `assets/`
directory still carries all product content and artwork: plug-in copy, previews, emblems and
logos.

## Manifest and plug-in catalogue

The release manifest is schema 1 and contains the version, tag, commit, build date, repository,
six suites, their plugins (name, optional series, formats and platforms), guides and per-platform
download metadata (asset name, size, SHA-256 and URL). `tests/manifest.rs` checks a real copy from
the **v0.3.0** VST_Craft release: six suites, 58 plugins and builds for Windows, macOS and Linux.
`src/manifest.rs` is the authoritative shape.

[assets/plugins.json](assets/plugins.json) maps a suite id and plug-in name to its role,
description and preview filename in [assets/previews](assets/previews). It is installer-owned
copy: the release manifest does not carry it. Catalogue tests fail if a fixture plug-in has no
detail or preview. When VST_Craft adds a plug-in, add its entry and WebP capture here and register
the file in [src/plugin_previews.rs](src/plugin_previews.rs); until then the browser still lists it
from the manifest with a placeholder preview and no description. The v0.3.0 refresh added
**S-Effects**, taking the bundled catalogue to 58 plugins and 58 previews.

## Branding and assets

The app is **VST_Craft Installer**, a Crafted Audio product: the side bar opens with the VST_Craft
icon and "Installer" wordmark and closes with the Crafted Audio mark. The icon is the waveform
mark both brands share. Files in [assets/brand](assets/brand):

| File | Used for |
|---|---|
| `vst-craft-header.png` | VST_Craft's README header (from VST_Craft's `Manuals/Images/VST_Craft`): source of the README banner |
| `vst-craft-banner.png` | The same with transparent corners (generated): the top of the README |
| `crafted-audio-dark.png` / `-light.png` | Crafted Audio primary logo (2x): README and artwork |
| `crafted-audio-light-alpha.png` | The light-theme mark with its white background removed, used over the side bar's linen surface |
| `crafted-audio-mark.png` | The shared mark (Crafted Audio GitHub org avatar, 1000 px): source of the app icon |
| `app-icon.png` / `app-icon.ico` | Generated app icon: window, Windows `.exe` and macOS `.app` |
| `social-preview.png` | Repository social preview (1280×640) |

Wide logos in [assets/logos](assets/logos) and square emblems in
[assets/emblems](assets/emblems) come from VST_Craft's suite artwork, renamed to the suite id from
the manifest. The library and suite header use the emblems; a missing emblem falls back to the
suite's initial.

`cargo run --example make_brand_images` regenerates the app icon and README banner. It rounds the
mark's corners into `app-icon.png` (the source of the macOS `.icns` the release workflow makes),
writes `app-icon.ico` (embedded by [build.rs](build.rs), which needs the Windows SDK's `rc.exe`
from Visual Studio's C++ tools or GitHub's Windows runners), and writes `vst-craft-banner.png`.
Run it again when a source image changes.

## GitHub access

The default repositories are public, so the installer uses the GitHub REST API without signing in.
Anonymous API use is limited to 60 requests an hour per IP address; one check makes about three
requests. For private forks or a higher limit, set a fine-grained token with **Contents:
read-only** in `VST_CRAFT_TOKEN` (or `GITHUB_TOKEN`). It is read only from the environment and
never stored.

```powershell
# Windows (PowerShell)
$env:VST_CRAFT_TOKEN = "github_pat_..."
cargo run
```

```sh
# macOS / Linux
VST_CRAFT_TOKEN=github_pat_... cargo run
```

`VST_CRAFT_REPO` and `VST_CRAFT_INSTALLER_REPO` (`owner/name`) point the installer at other
repositories, for example a fork with test releases.

`VST_CRAFT_MANIFEST` reads a local `manifest.json` instead of the release's, to work on the window
offline:

```sh
VST_CRAFT_MANIFEST=tests/fixtures/manifest.json cargo run
```

Installs from that list download from the manifest's URLs, which is also useful against a fork's
test release.

## Building

Needs Rust; the version is pinned in [rust-toolchain.toml](rust-toolchain.toml) and rustup installs
it on the first build.

```sh
cargo run                           # debug build, opens the window
cargo run -- --list                 # print every suite's status without a window
cargo test --workspace              # installer and vn-installer-ui unit, UI and manifest tests
cargo fmt --check                   # checks formatting across the workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The installer has no vn-core dependency: the interface is the path dependency
`crates/vn-installer-ui`, a workspace member, and no tag, checkout or network access to
`vecnode/vn-core` is needed to build it. A plain `cargo test` or `cargo clippy` without
`--workspace` covers only the installer package, so CI passes `--workspace`.

On Windows, debug builds run as the current user so `cargo run` works from a normal terminal.
Installing still needs admin, so start the terminal as administrator to test installs. Release
builds ask for admin themselves. The shortcut-registry test writes a temporary HKCU key; a
non-elevated or policy-restricted session may report `Access is denied` for that single test.

On Linux, building needs a C toolchain; the window loads X11/Wayland, OpenGL and xkbcommon at run
time (`libxkbcommon-dev libgl1-mesa-dev libx11-dev libwayland-dev` on Debian/Ubuntu).

Debug builds don't offer to install themselves (Windows) or move to Applications (macOS); set
`VST_CRAFT_OFFER_SETUP=1` to test that offer.

For design review, optional switches pin a state without touching the saved settings:
`VST_CRAFT_UI_SIZE=1120x760`, `VST_CRAFT_UI_THEME=light|dark`,
`VST_CRAFT_UI_SUITE=<id>`, `VST_CRAFT_UI_PLUGIN=<name>` and `VST_CRAFT_UI_FOLDERS=1`.
With a local manifest (`VST_CRAFT_MANIFEST=tests/fixtures/manifest.json`), this writes the
application's client area as a PNG and exits:

```powershell
$env:VST_CRAFT_MANIFEST='tests/fixtures/manifest.json'
$env:VST_CRAFT_UI_CAPTURE='review.png'
cargo run
```

The size override is clamped to at least 1040×680, the minimum supported layout. Add
`VST_CRAFT_UI_DIALOG=install-all` or `install-suite` to that review run to show the install
confirmation without starting a download. Set `VST_CRAFT_UI_DEBUG_ZOOM=1` to print each
window-fit transition to stderr. The `VST_CRAFT_UI_FOLDERS=1` capture in
[assets/screenshots/install-folders-expanded-dark.png](assets/screenshots/install-folders-expanded-dark.png)
is the 1400×860 expanded drawer.

A universal macOS build (on a Mac):

```sh
rustup target add x86_64-apple-darwin aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
```

The release workflow shows how to combine them with `lipo` and wrap them in the `.app` bundle.

## CI and releasing

1. Set the new `version` in [Cargo.toml](Cargo.toml), update [CHANGELOG.md](CHANGELOG.md), run
   `cargo build` (updates `Cargo.lock`), commit and push.
2. Actions tab, **Release**, *Run workflow*, with the same version (for example `v0.2.0`). The
   run stops at once if the two do not match.
3. It builds Windows, macOS (universal, ad-hoc signed) and Linux (x86_64), then attaches
   `VST_Craft-Installer-Windows-x64.zip`, `VST_Craft-Installer-macOS.zip`,
   `VST_Craft-Installer-Linux-x64.zip` and `SHA256SUMS.txt` to a draft release. Check the draft
   on the Releases page, then publish it.

Installed copies find the update once the release is published (drafts and pre-releases are
ignored). Self-update checks the download against the GitHub asset digest, or `SHA256SUMS.txt`,
and refuses to update without one. Keep the asset names in step with `asset_name()` in
[src/selfupdate.rs](src/selfupdate.rs).

[CI](.github/workflows/ci.yml) runs `cargo fmt --check`, clippy and the tests on Windows, macOS
and Linux. Like Release, it is started by hand (Actions tab, **CI**, *Run workflow*), never on a
push or pull request.

**Linux:** the installer is a single binary (no setup step: run it from wherever it was
unzipped; self-update replaces it in place). The v0.3.0 manifest ships Linux downloads for all
six suites; older releases without a `linux` entry show as "Not available for Linux".

## Credits and licence

VST_Craft and the VST_Craft Installer are made by Crafted Audio, the home of FantasticPlugins,
Breakers Audio, Nucleon Audio, Aldebaran Audio, Folkvang Audio and Audio Crew.

The installer is available under MIT or Apache-2.0, at your option. See
[LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE). VST_Craft plug-ins and artwork
belong to their respective authors; see the [VST_Craft repository](https://github.com/CraftedAudio/VST_Craft).
