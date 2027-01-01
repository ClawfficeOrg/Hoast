# GPUI macOS backend for stable Rust

Source is the Apache-2.0 [crates.io package](https://crates.io/crates/gpui-pre-macos/0.3.14)
at Zed revision `f126950f9d3b62666f97437ae5d4ccac2272c4db`.
The SHA-256 of `gpui-pre-macos-0.3.14.crate` is `23eeb64494000782e17b0ae0ec2c402ba7d76e5918a6af4759e60094fc8d6dcf`.

The three optional AppKit lookups in `src/window.rs` use
`map(...).unwrap_or_default()` because `Option::map_or_default` is unstable
on Rust 1.97.1. Missing screens and views still return the default geometry.
The normalized manifest disables publishing. The upstream lockfile and
unnormalized manifest are omitted.

Reproduce this copy with Zoid's `scripts/vendor-gpui-macos.py`. Remove the
workspace patch and this directory together once the pinned platform crate
resolves a backend that builds on stable Rust.
