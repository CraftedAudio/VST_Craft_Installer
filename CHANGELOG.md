# Changelog

Notable changes to **VST_Craft Installer**. Dates are release dates; entries under **Unreleased**
are on the review branch and have not yet been published as an installer release.

## [0.3.0] - 2026-12-27

### Added

- **Rack-faceplate interface** in egui with one shared light/dark token table, Schibsted Grotesk
  typography and drawn line icons.
- Searchable **plug-in browser** for the selected suite, with series grouping, real interface
  previews (58 bundled WebP captures), role/description/platform detail, keyboard navigation and
  placeholder states for plug-ins newer than the bundled catalogue.
- **Install confirmation** modal for every Install, Update and Reinstall action, including suite,
  plug-in and guide counts, formats, download size, target version and destination folders.
- Always-visible **Uninstall** per suite, with an opt-in saved-files removal and a separate
  **Saved files…** action when plugins are already gone.
- Bounded VST3/CLAP folder scan for installed-copy detection, including nested vendor/series
  folders, standard system locations, remembered folders and `VST3_PATH` / `CLAP_PATH`.
- **Install folders** drawer sized to a quarter of the window, with full paths and actions in
  readable rows at the minimum supported size.
- Close button on the settings-save error banner (for example, when `settings.json.tmp` cannot be
  written).
- Developer documentation in [ARCHITECTURE.md](ARCHITECTURE.md) and this changelog.

### Changed

- The installer's interface is the product crate `vn-installer-ui`, vendored in this repository
  at [`crates/vn-installer-ui`](crates/vn-installer-ui/README.md) from
  [`vecnode/vn-core`](https://github.com/vecnode/vn-core) tag `v0.8.0`. The rack layout,
  palette, controls, banners and dialogs are in-repo code again; building the installer needs
  no vn-core checkout, tag or network access to that repository. The repository also keeps the
  catalogue, files, downloads, worker threads, policy and a small adapter from installer state
  to `InstallerView` and from returned `Intent` values to validated operations. Selection,
  search and open-drawer state live in the crate, while preview decoding and all product
  content stay in `src/` and `assets/`. The dark, light, install-all and expanded-folder
  reference captures remain byte-for-byte identical.
- The top bar shows **today's local date**, refreshed while the app stays open; the release date
  moved to the release tag's tooltip.
- Normal launches open maximized and fit the interface scale to the real window size; restored
  windows return to 100%.
- README slimmed to the user guide; build, release, branding and catalogue notes moved to
  [ARCHITECTURE.md](ARCHITECTURE.md), and the README screenshots refreshed from the current app.
- Test manifest fixture refreshed to VST_Craft **v0.3.0** (6 suites, 58 plugins). Added the
  **S-Effects** catalogue entry and preview, and Linux download coverage for every suite.
- Windows, macOS and Linux builds all ship from the single Rust codebase; formatting, clippy and
  tests run in CI.

### Fixed

- Install-folder paths no longer wrap into a narrow column when the drawer opens.
- Window-fit zoom no longer oscillates after maximize/restore frames.
- Search-field text is vertically centred and the installer checks all known plug-in roots
  without descending into bundles or following symlinks.
- Installed-path records are validated against their remembered VST3/CLAP/guide roots, including
  symlinked parents, before any removal or update.
- Updates now move existing plug-ins to same-folder backups and restore every swapped root if a
  move fails; backups are removed only after all replacements are in place.
- Per-user settings (theme and new-install folders) moved from the machine-wide state folder to
  the user's config folder. Existing machine-wide settings are imported on first launch, so
  changing the theme no longer requires administrator access.
- Uninstall and installed-copy detection only count plug-ins whose binary contains our plug-in
  ID (for example `com.breakersaudio.c-fet-76`), so another vendor's plug-in with the same name
  is never removed and no longer makes a suite show as installed.

## [0.2.0] - 2026-12-18

### Added

- Linux support: Linux DAW detection and install paths, Linux CI and a
  `VST_Craft-Installer-Linux-x64.zip` release asset.
- In-app Pro Tools guidance recommending a VST3 host for AAX-only Pro Tools.

### Changed

- Expanded Getting started guidance, including Windows SmartScreen and installation steps.
- Added an app screenshot to the README and updated GitHub Actions to their Node 24 versions.

## [0.1.0] - 2026-11-30

### Added

- Initial Windows and macOS installer and updater for the six VST_Craft suites.
- Manifest-driven suite status, SHA-256-checked downloads, install confirmation, updates and
  uninstall.
- Custom install folders, DAW detection, self-install and installer self-update.
