# vn-installer-ui

The VST_Craft Installer's product-specific egui interface: the rack-faceplate layout,
product palette, Schibsted Grotesk typography, controls, banners and dialogs. It draws a
borrowed `InstallerView` and returns owned `Intent` requests. It never reads the machine,
downloads a release or decides whether an installation is allowed; those stay in the
installer's `src/`.

This crate lives in this repository. The installer depends on it by path
(`vn-installer-ui = { path = "crates/vn-installer-ui" }`), so building the installer needs
no checkout, tag, download or network access to `vecnode/vn-core`.

## Provenance

Copied from `vecnode/vn-core`, tag `v0.8.0`
(commit `f93d0e967290b421fb001eb81d5ca7f8a20f0957`), directory `crates/vn-installer-ui`.
The Rust source, font and font licence are that tag's bytes. Only this package manifest
(standalone values and lint tables instead of workspace inheritance), the rustfmt settings,
this documentation and `NOTICE.md` were added; the upstream copy in vn-core is untouched.

The code is Copyright (C) 2026 vecnode and licensed MIT OR Apache-2.0, at your option,
the same terms as the installer (see the repository's
[LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE)). The bundled
Schibsted Grotesk typeface is under the SIL Open Font License 1.1; its licence text is
[beside the font](assets/fonts/LICENSE-SchibstedGrotesk.txt).

## Layout

| Path | Contents |
| --- | --- |
| `src/lib.rs` | `InstallerUi`, its transient selection/search state and the public exports |
| `src/view.rs` | Display-only `InstallerView` snapshot types |
| `src/action.rs` | Owned `Intent`, `FolderSlot` and `ThemeChoice` requests |
| `src/ui.rs` | Palette, type, line icons and shared controls |
| `src/rack.rs` | Rack, plug-in browser, preview pane, footer, folders drawer, overlays and banners |
| `assets/fonts/` | Schibsted Grotesk variable font and its OFL licence |

`InstallerUi::show(ui, &view, &mut intents)` is the whole drawing entry point; the host
builds the view in `src/app/view.rs` and applies the returned intents in
`src/app/intents.rs`. `src/app/ui_tests.rs` exercises the same path headless. The original
ownership boundary and frame contract are recorded upstream in
[`vn-core/docs/INSTALLER-UI.md`](https://github.com/vecnode/vn-core/blob/v0.8.0/docs/INSTALLER-UI.md).

## Tests

`cargo test` at the repository root runs this crate's unit tests with the installer's.
`cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` cover it too: it is a
workspace member, not an opaque dependency.

## Updating from vn-core

A future sync is a deliberate copy, not a build step:

```sh
# from a vn-core checkout at the tag you want, e.g. v0.9.0
git archive v0.9.0 crates/vn-installer-ui | tar -x -C .
```

Then restore this directory's `Cargo.toml` (standalone package fields and lints),
`rustfmt.toml`, `README.md` and `NOTICE.md`, run `cargo update -p vn-installer-ui`
if the version changed, and run `cargo fmt --check`, clippy and the tests. The installer's
adapter in `src/app/view.rs` and `src/app/intents.rs` may need matching changes when a new
tag changes `InstallerView` or `Intent`; the compiler will name them.
