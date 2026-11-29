<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/crafted-audio-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/crafted-audio-light.png">
    <img alt="Crafted Audio" src="assets/brand/crafted-audio-light.png" width="440">
  </picture>
</p>

# Crafted Audio Installer

A desktop installer and updater for the Crafted Audio plugin suites built in
[CraftedAudio/VST_Craft](https://github.com/CraftedAudio/VST_Craft). Written in Rust with
[egui](https://github.com/emilk/egui); runs on Windows and macOS, with Linux prepared.

## What it does

- Reads `manifest.json` from the latest VST_Craft release (schema 1, see
  [tests/fixtures/manifest.json](tests/fixtures/manifest.json)).
- Lists every suite with its brand logo (matching the light or dark theme) and its status: up to date, update available, new, installed outside the
  installer, or files missing. "Update all" and "Install all new" handle several at once.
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
  them twice. Suite and series folders left empty by an update or "Remove" are deleted.
- Lets the user pick other folders (or make new ones) under **Install folders** at the bottom
  of the window; **Use default** goes back to the standard folder. **Copy path** copies a
  folder's path for pasting into a DAW's plug-in folder settings (needed for custom folders,
  since most DAWs only scan the standard ones on their own). The choice is saved in
  `settings.json` and used for new installs. Each installed suite remembers the folders it went
  into, so updates, reinstalls, "Remove" and "User guides" use those folders without asking
  again, even if the folders for new installs change later. To move a suite, remove it and
  install it again.
- Keeps track of what it installed, and where, in `installed.json` (Windows:
  `C:\ProgramData\Crafted Audio\Installer`; macOS: `~/Library/Application Support/Crafted Audio
  Installer`). Updates remove plugins that were dropped from a suite.
- **Remove…** uninstalls a suite: the plugins and user guides it installed, or plugins of that
  suite copied in by hand. A checkbox also deletes the user's own files the suite's plugins
  saved (presets, settings, drum kits, grooves, recorded audio), in `Documents/<Suite>` and
  `<temp>/<Suite>`; it's off by default, so removing to move to another folder keeps them. When
  only those files are left, Remove offers to delete them. The files belong to the signed-in
  user; on Windows the installer finds them as long as that user approves the admin prompt
  (a different admin account would have its own Documents folder).
- Warns when a DAW is running and asks before installing or removing.
- Updates itself from the latest release of this repo.

## Using it

**Windows:** unzip `Crafted-Audio-Installer-Windows-x64.zip` and run `Crafted Audio Installer.exe`.
It asks for administrator rights because the plugin folders are under `Program Files`.

**macOS:** unzip `Crafted-Audio-Installer-macOS.zip`, move `Crafted Audio Installer.app` to
Applications, then clear the download quarantine once (the app is ad-hoc signed, not notarized):

```sh
xattr -dr com.apple.quarantine "/Applications/Crafted Audio Installer.app"
```

Running it straight from Downloads without that step makes macOS run a read-only copy, and
self-update can't replace it.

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
3. It builds Windows and macOS (universal, ad-hoc signed) and attaches
   `Crafted-Audio-Installer-Windows-x64.zip`, `Crafted-Audio-Installer-macOS.zip` and
   `SHA256SUMS.txt` to a draft release. Check it on the Releases page, then publish it.

Installed copies find the update once the release is published (drafts and pre-releases are
ignored). Self-update checks the download against GitHub's asset digest, or `SHA256SUMS.txt`, and
refuses to update without one. Keep the asset names in step with `asset_name()` in
[src/selfupdate.rs](src/selfupdate.rs).

[CI](.github/workflows/ci.yml) runs `cargo fmt --check`, clippy and the tests on Windows and macOS.
Like Release, it only runs when started by hand (Actions tab, **CI**, *Run workflow*), never on a
push or pull request.

**Linux:** a `linux` job is ready (commented out) in
[release.yml](.github/workflows/release.yml). Enable it once VST_Craft publishes Linux
downloads in its manifest.

## Layout

```text
src/
  main.rs        entry point (window, or --list / --version)
  app.rs         the egui window; work runs on background threads
  catalog.rs     latest release + installed state -> statuses; install/uninstall operations
  manifest.rs    manifest.json types (schema 1)
  github.rs      GitHub API: latest release, streaming downloads with SHA-256 checks
  install.rs     zip layout -> install paths, staging and swapping files into place
  paths.rs       standard plugin, guide and state folders per platform
  state.rs       installed.json: installed suites, their files and folders
  settings.rs    settings.json: the folders picked for new installs
  daw.rs         running-DAW detection
  selfupdate.rs  installer self-update
  logos.rs       embedded suite logos, cropped and scaled for the list
  config.rs      repos, token, names
assets/logos/    <suite id>-dark.png / -light.png, from VST_Craft's Manuals/Images
assets/brand/    Crafted Audio logos, the app icon made from the mark, the repo social preview
examples/        make_app_icon.rs: regenerates the app icon
build.rs         Windows manifest (admin rights for release builds), icon and version info
packaging/macos/ Info.plist for the .app bundle
tests/           integration tests; fixtures/manifest.json is the real v0.1.0 manifest
```

## Branding

The Crafted Audio logos in [assets/brand](assets/brand) (2x PNGs):

| File | Used for |
|---|---|
| `crafted-audio-dark.png` / `-light.png` | Primary logo: top of the window (matching the theme) and this README |
| `crafted-audio-mark.png` | The mark on its own (the GitHub org avatar); source of the app icon |
| `social-preview.png` | The repo's social preview (1280 x 640): upload it under the repo's **Settings > General > Social preview** |

`cargo run --example make_app_icon` rounds the mark's corners into `assets/brand/app-icon.png`
(window icon, and the macOS `.icns` the release workflow makes) and `app-icon.ico` (embedded in
the Windows `.exe` by [build.rs](build.rs), which needs the Windows SDK's `rc.exe`, installed
with Visual Studio's C++ tools and on GitHub's Windows runners). Run it again if the mark
changes.

## Suite logos

The logos in [assets/logos](assets/logos) are copies of the "Primary logo" / "Suite logo" PNGs in
VST_Craft's `Manuals/Images` (the same ones the user guides use), renamed to the suite id from
the manifest. For a new suite, add `<id>-dark.png` and `<id>-light.png` and the id to the list
in [src/logos.rs](src/logos.rs). Until then the suite's name is shown as text.

## License

MIT or Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE).
