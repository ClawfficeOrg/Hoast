# Hoast — Learnings

> Durable technical discoveries from the Electron→Rust port.

---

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