# Hoast — Project Memory

> Cross-cutting decisions and porting notes for the Rust/GPUI Hoast.

---

## 2026-10-21 — Tray anchoring: IconAnchor instead of screen_rect

- Decision: Port Zoid's `tray` template tray fix (9c2fba2, modelled on Swaygent
  60f199f) so a window opened from the tray appears on the display the icon was
  clicked on, and so the app's theme follows the system.
- Context: `TrayIcon::screen_rect()` returned a bare `(x, y, w, h)`. On macOS
  every display reports its bounds at origin `(0, 0)`, so a rect alone cannot
  name the display; on Windows the rect is global. `open_popover_window` then
  positioned against the *primary* display's bounds, so on a multi-display Mac
  the popover could open on the wrong screen. The macOS rect was also computed
  against the primary screen's height rather than the icon's own screen.
- Impact: `TrayIcon::anchor()` returns `IconAnchor { rect, display }`, where
  `display` is the platform-named display id (macOS `NSScreenNumber`; `None` on
  Windows where geometry suffices). `IconAnchor::display_id(cx)` prefers the
  named live display and falls back to the display containing the rect's
  centre. `open_popover_window` / `open_settings_window` pass that id as
  `WindowOptions::display_id`, and `popover_bounds` clamps inside the resolved
  display rather than re-adding a display origin. `src/tray_icon.rs` keeps its
  `screen_rect`/`display_id` as private platform internals feeding `anchor()`.
- Follow-up: real two-display behaviour (which screen the popover lands on, and
  that it follows the icon between displays) is human-check only — the headless
  test platform reports a single 1920×1080 display.

## 2026-08-21 — Rust port of the Electron Hoast

- Decision: Hoast is a Rust/GPUI tray app scaffolded from Zoid's `tray`
  template, porting the hosts-file management from the Electron version
  (CompewterTutor/Hoast). Repo: ClawfficeOrg/Hoast.
- Context: The Electron app is bloated for a hosts-file utility. Hoast is also
  a second `tray` template example for Zoid (alongside RightHandMan), so
  `zoid create Hoast --template=tray --git` exercised the new `--git` flag.
- Impact: `src/hosts.rs` is a dependency-free port of `hostsFileParser.ts` +
  `hostsFileWriter.ts`. Icons copied to `assets/icons/`.
- Follow-up: Group support (groupManager.ts) and external file watcher
  (hostsFileWatcher.ts) not ported yet — candidate for later phases.

## Zoid Example Relationship

- Hoast lives at ClawfficeOrg/Hoast and is referenced from ClawfficeOrg/Zoid
  as `examples/tray-hoast` (per-template example submodules).
- Template/codegen fixes land in Zoid first, then the example regenerates or
  updates to track them.