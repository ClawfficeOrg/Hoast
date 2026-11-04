# Hoast — Learnings

> Durable technical discoveries from the Electron→Rust port.

---

## GPUI window placement on multiple displays

- `WindowOptions::display_id` — not the window bounds — decides which display a
  GPUI window opens on. On macOS each display reports its bounds at origin
  `(0, 0)`, so bounds can never disambiguate displays there; the display must be
  named. Without an id GPUI opens on the primary display.
- macOS window bounds are *display-relative*: compute them from the AppKit
  button/window/screen frames of the icon's own screen, and flip y against that
  screen's top edge — not against the primary screen's height.
- `cx.displays()` order is not a stability guarantee, so resolve a display by
  id (`cx.find_display`) with a geometry fallback, never by index.

## GPUI theming in a tray app

- `gpui_kit::init` installs the light theme regardless of the system setting;
  a tray app has to apply its own choice afterwards.
- Do not pass a fixed `.bg(theme.background)` to the `Root` wrapper: it freezes
  the background, so the window stops repainting when the theme changes. `Root`
  already paints the theme's background.
- `observe_window_appearance` only fires on change, and a tray app can sit with
  no window for hours — read the appearance again when each window opens.

## Porting notes

- `objc2` 0.6 renamed the activation-policy constant to
  `NSApplicationActivationPolicy::Accessory` and dropped the
  `MainThreadMarker` argument from `NSStatusBar::systemStatusBar()`; most AppKit
  calls are now safe, so leftover `unsafe` blocks become `unused_unsafe`.
- Rust 2024 requires `unsafe` blocks *inside* `unsafe fn`
  (`unsafe_op_in_unsafe_fn`); `core-foundation-sys` 0.8 exposes
  `CFDictionaryRef` / `CFMutableDictionaryRef` from `dictionary`, not `base`.
- A `tempfile::TempDir` dropped while a `rusqlite` connection is still open
  deletes the database file; subsequent writes fail with "attempt to write a
  readonly database". Return the `TempDir` from test helpers that hand back a
  connection.

## Hosts-file parsing

- Preserve every line's `raw` text so `parse → mutate → serialize` round-trips
  byte-exactly. Comments and blank lines stay `CommentLine`; disabled entries
  (`# 127.0.0.1 foo`) parse as entries with `enabled = false`.
- A trailing newline in the source produces a trailing empty line when splitting
  on `\n` — account for it in line counts.
- Clippy flags manual `&str[2..]` prefix stripping — use `strip_prefix`.

## GPUI tray apps

- Scrollable `div` needs an `.id()` (overflow methods live on
  `StatefulInteractiveElement`, not plain `Div`).
- Edition 2024: `std::env::set_var` is unsafe — wrap in `unsafe {}` in tests.