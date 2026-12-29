# herdr-install

## Purpose

The installer of the Herdr CLI, as 1 binary that needs no shell, no curl and no PowerShell. It is a Rust port of the official `install.sh` and `install.ps1` of herdr.dev. `horch` releases ship it beside `horch`.

## Ownership

- `src/manifest.rs`: the release manifests, channels and platform targets
- `src/net.rs`: fetching with `ureq` and rustls, the download timeout, the `User-Agent` and the SHA-256 check. `crates/horch/src/cmd/selfupdate.rs` compiles this same file with `#[path]`, because `scripts/check-deps.sh` does not let `horch` depend on `herdr-install`
- `src/archive.rs`: reading a `.zip` and a `.tar.gz` from memory. It checks and unpacks every entry before it writes the first file. `crates/horch/src/cmd/selfupdate.rs` compiles it with `#[path]`, like `src/net.rs`
- `src/place.rs`: placing the binary, promoting and pruning releases
- `src/win.rs`: the Windows layout
- `src/main.rs`: the flags, and the SHA-256 check of an asset

## Local Contracts

- It reads the same release manifests as `herdr update`, so installs and updates agree on what "latest" means ([ADR 0165](../../docs/adr/0165-herdr-install-is-a-rust-port-that-keeps-the-manifests-and-the-windows-layout-of-the-official-installer.md))
- macOS and Linux get 1 binary from the stable channel. Windows gets the preview channel, because Herdr publishes Windows builds only there
- The asset SHA-256 is verified only when the manifest publishes a digest
- On Windows it mirrors the official versioned junction layout ([ADR 0165](../../docs/adr/0165-herdr-install-is-a-rust-port-that-keeps-the-manifests-and-the-windows-layout-of-the-official-installer.md))
- Fetching uses `ureq` with rustls. Do not add a dependency on OpenSSL or on a system tool
- It does not depend on `horch-core`
- `src/net.rs` and `src/archive.rs` use only `anyhow`, `ureq`, `sha2`, `flate2` and `std`, which both crates have. Each `pub` item in them must have a caller in `herdr-install` and in `horch`, or one build fails on dead code

## Work Guidance

## Verification

- `cargo test -p herdr-install`. The archive tests need the programs `zip` and `tar`
- CI builds the workspace on Windows (`build-windows` in `.github/workflows/ci.yml`)

## Child KEYS Index

- None
