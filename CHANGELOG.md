# Changelog

All notable changes to Hoast will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Changed
- **Tray anchoring ported from Zoid's `tray` template (9c2fba2).** Replaced
  `TrayIcon::screen_rect` with `TrayIcon::anchor()` returning `IconAnchor`
  (icon rect plus the display id the icon is on, where the platform names it).
  `open_popover_window` now resolves the anchor's display and passes it as
  `WindowOptions::display_id`, so the popover opens on the display the icon
  was clicked on instead of the primary one. The macOS `screen_rect` is now
  display-relative (window frame + button frame − screen frame, y flipped
  against that screen's top) instead of assuming the primary display's
  height. Placement is clamped inside the resolved display, and the no-anchor
  fallback is the display's bottom-right corner rather than centre-screen.
- **Windows in the tray app now activate the app.** A tray app is an accessory
  app, so a window it opens while inactive appeared behind the frontmost
  window; both the popover and settings call `cx.activate(true)`.
- **Theme follows the system setting.** The settings window gained a
  `ThemeChoice` global (System/Light/Dark) with `apply_theme`, and
  `follow_system_theme` re-reads the system appearance for each window as it
  opens and on every change the window reports — a tray app can sit with no
  window for hours. `main` applies `ThemeChoice::System` after `gpui_kit::init`
  (which otherwise installs light regardless). The `Root` wrapper no longer
  gets a fixed `.bg(cx.theme().background)`, which froze the background and
  stopped the window repainting on a theme change.
- **Settings window opens on the caller's display.** `open_settings_window`
  takes the display the request came from (the tray icon's, or the popover
  window's).
- Migrated to the Zoid crates.io dependency convention: `gpui-kit 0.6.1`
  (`component`+`assets` features) plus the
  `gpui = { package = "gpui-pre", version = "0.3" }` alias (with
  `test-support` on the gpui dev-dep), matching the parent repo's
  gpui-kit 0.6.1 bump. Added `Win32_Graphics_Gdi` to the Windows
  features (tray icon class registration needs it) and an empty
  `[workspace]` table so the example stays standalone instead of being
  pulled into the Zoid parent workspace.

### Fixed

- macOS builds now use a local GPUI backend compatible with stable Rust 1.97.1. No machine-local Cargo configuration is needed.
- Both examples failed to build against `objc2`/`objc2-app-kit` 0.6/0.3 at
  HEAD: `NSApplicationActivationPolicyAccessory` → `::Accessory`,
  `NSStatusBar::systemStatusBar()` takes no `MainThreadMarker`, and most
  AppKit calls no longer need `unsafe`. Fixed while porting the anchoring
  change.

### Added
- Rust/GPUI port of the Electron Hoast hosts-file manager, scaffolded from
  Zoid's `tray` template (`zoid create Hoast --template=tray --git`).
- `src/hosts.rs` — dependency-free hosts-file core: parse (byte-exact round
  trip), serialize, IPv4/IPv6 + RFC-1123 validation, toggle/add/remove
  mutations, and timestamped backups in `~/.hoast/backups`. Ported from the
  Electron app's `hostsFileParser.ts` / `hostsFileWriter.ts`.
- Tray popover lists parsed host entries with click-to-toggle (enabled entries
  get a status dot; clicking writes the change back after a backup).
- `assets/icons/` — Hoast icon set (PNG/ICNS/ICO) ported from the Electron
  repo.
- README with structure, hosts-module docs, and per-platform write-permission
  notes.