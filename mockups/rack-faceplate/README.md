# VST_Craft Installer — Rack faceplate concept

A front-end design exploration for the installer: warmer, more authored, and still a
straightforward task screen. This was the visual reference for the egui implementation in
[`vn-installer-ui`'s rack renderer](https://github.com/vecnode/vn-core/blob/main/crates/vn-installer-ui/src/rack.rs);
the HTML preview remains a quick, browser-only way to inspect the direction.

## Preview

- [Dark mockup](mockup-dark.png)
- [Light mockup](mockup-light.png)
- Open `index.html` in a browser for the interactive preview.

The preview uses the real fixture release data: six new suites from `v0.3.0`, with
Breakers Audio selected. The theme follows the operating system unless the switch has
been used. Click a suite to move between series and plug-in lists, switch the theme with
the single top-right button, and expand **Install folders** to see the collapsed panel.

The install, uninstall and update buttons explain that they are preview-only and are not
wired to an installer.

## Direction

**Rack faceplate** — a restrained anodised-charcoal studio unit: ivory text, a single
signal-amber accent, compact LED status marks, and a master-detail layout that gives
each suite room to feel like a collection rather than a line item. The amber accent
comes from the existing app icon and Crafted Audio mark rather than introducing a new
brand colour.

The suite index stays on the left. The selected suite now opens a **plug-in browser**:
a searchable, grouped list (all 38 Breakers Audio plug-ins across its six series)
sits beside a detail panel. Choosing any plug-in shows its real interface capture, role,
series and position, its description from the VST_Craft README, and what comes with it.
This keeps the imagery tied to a specific product instead of using a decorative
screenshot for the whole suite. Search covers names, roles, descriptions and series
names, and the plug-in list supports arrow-key navigation.

Deep links open a specific state, for example `?suite=breakers&plugin=B-LUFS` or
`?suite=nucleon&plugin=Exosphere`; add `&theme=light` or `&theme=dark` to fix the theme.

## Assets

- Suite logos and the Crafted Audio/VST_Craft marks come from the repository's
  `assets/brand`, `assets/logos` and `assets/emblems` folders. `assets/emblems` holds the square
  emblem crops used by the preview and the desktop app.
- The interface is set in **Schibsted Grotesk** (SIL OFL 1.1); the font and license live
  in `crates/vn-installer-ui/assets/fonts` in the `vecnode/vn-core` repository.
- Release and suite copy is based on the repository fixture; per-plugin copy is based
  on Crafted Audio/VST_Craft's published READMEs, mapped to the same 58 plug-ins.
- The 58 interface captures in `assets/previews/` are real plug-in screenshots from
  Crafted Audio/VST_Craft, resized to at most 1200×900 and converted to WebP. They total
  1.7 MB here; the source PNGs are about 17 MB. The egui app embeds the same files and decodes
  them on worker threads into a bounded texture cache.

## Checks

- `fe_detect`: no findings across the HTML, CSS and JS.
- `fe_render`: no measured findings at 1440×900, 1120×800 or 390×844, in dark or light.
- A headless-Chrome harness exercised 33 interactions (suite and plug-in selection,
  images and copy, search and empty state, keyboard navigation, theme persistence,
  folders disclosure and the preview-only notice). The harness was temporary and is not
  part of the deliverable.
