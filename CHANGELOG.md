# Changelog

All notable changes to Hoast will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Changed
- Migrated to the Zoid crates.io dependency convention: `gpui-kit 0.6.1`
  (`component`+`assets` features) plus the
  `gpui = { package = "gpui-pre", version = "0.3" }` alias (with
  `test-support` on the gpui dev-dep), matching the parent repo's
  gpui-kit 0.6.1 bump. Added `Win32_Graphics_Gdi` to the Windows
  features (tray icon class registration needs it) and an empty
  `[workspace]` table so the example stays standalone instead of being
  pulled into the Zoid parent workspace.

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