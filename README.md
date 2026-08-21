# Hoast

A hosts-file manager for local development, built as a Rust/GPUI system-tray
app from Zoid's `tray` template. This is the Rust port of the original
[Electron Hoast](https://github.com/CompewterTutor/Hoast).

## Purpose

Hoast lives in the system tray / menu bar and manages `/etc/hosts` (or
`C:\Windows\System32\drivers\etc\hosts` on Windows). The tray popover lists the
parsed host entries; clicking an entry enables or disables it (comment/uncomment)
and writes the change back — with a timestamped backup in `~/.hoast/backups`.

## Commands

```sh
cargo run
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

## Structure

| Module             | Purpose                                                        |
|--------------------|----------------------------------------------------------------|
| `main.rs`          | App entry point: tray creation, popover window, platform setup |
| `hosts.rs`         | Hosts-file parsing, serialization, validation, mutations, backup |
| `tray_icon.rs`     | Platform abstraction for system tray icon                      |
| `popover_view.rs`  | GPUI view listing host entries with click-to-toggle            |
| `settings_window.rs` | Settings window opened from the popover                      |
| `assets/icons/`    | Hoast app icons (ported from the Electron version)             |

## Hosts Module

`src/hosts.rs` is a dependency-free port of the Electron app's
`hostsFileParser.ts` and `hostsFileWriter.ts`:

- **Parse** — splits the file into `HostEntry` / `CommentLine`, preserving the
  raw text of every line so round-trips are byte-exact.
- **Serialize** — rebuilds file text from the parsed model, preserving order,
  comments, aliases, and disabled (`# `-prefixed) entries.
- **Validate** — IPv4 / IPv6 and RFC-1123 hostname checks.
- **Mutate** — `toggle_entry`, `add_entry`, `remove_entry`.
- **Backup** — timestamped copies in `~/.hoast/backups` before every write.

## Platform Notes

### macOS

The app uses `NSStatusBar` / `NSStatusItem` from `objc2-app-kit`. The Dock icon
is hidden via `NSApplicationActivationPolicyAccessory` (`LSUIElement = true` in
a bundle). Writing `/etc/hosts` requires elevated permissions; run the binary
via `sudo` or a launchd wrapper for the write path.

### Windows

`Shell_NotifyIconW` (NIM_ADD + VERSION_4) with a hidden message-only HWND.
Writing the hosts file needs Administrator privileges.

### Linux

No `libappindicator` dependency — a normal GPUI window opens instead. Writes
to `/etc/hosts` need `sudo`.

## GPUI Baseline

- GPUI crate: `zed-git e0931d5`
- Source checked by Zoid: docs.rs `gpui/latest`, gpui.rs examples, and Zed `main` `crates/gpui`.

GPUI is pre-1.0. Re-check current GPUI docs before changing app lifecycle,
window management, or `WindowOptions` fields.