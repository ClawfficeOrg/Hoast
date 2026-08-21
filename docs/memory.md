# Hoast — Project Memory

> Cross-cutting decisions and porting notes for the Rust/GPUI Hoast.

---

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