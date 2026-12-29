# herdr-install

## Purpose

The installer of the Herdr CLI, as 1 binary that needs no shell and no PowerShell. It needs the `curl` of the operating system. It is a Rust port of the official `install.sh` and `install.ps1` of herdr.dev. `horch` releases ship it beside `horch`.

## Ownership

- `src/manifest.rs`: the release manifests, channels and platform targets
- `src/net.rs`: the only code that fetches over HTTPS. It runs the system `curl` with a timeout, a size limit and the `User-Agent`. `crates/horch/src/cmd/selfupdate.rs` and `crates/herdr-docs-sync/src/main.rs` compile this same file with `#[path]`, because `scripts/check-deps.sh` does not let `horch` depend on `herdr-install`
- `src/download.rs`: the download of a release asset and its SHA-256 check. `crates/horch/src/cmd/selfupdate.rs` compiles it with `#[path]`, like `src/net.rs`
- `src/archive.rs`: reading a `.zip` and a `.tar.gz` from memory. It checks and unpacks every entry before it writes the first file. `crates/horch/src/cmd/selfupdate.rs` compiles it with `#[path]`, like `src/net.rs`
- `src/place.rs`: placing the binary, promoting and pruning releases
- `src/win.rs`: the Windows layout
- `src/main.rs`: the flags, and the SHA-256 check of an asset

## Local Contracts

- It reads the same release manifests as `herdr update`, so installs and updates agree on what "latest" means ([ADR 0165](../../docs/adr/0165-herdr-install-is-a-rust-port-that-keeps-the-manifests-and-the-windows-layout-of-the-official-installer.md))
- macOS and Linux get 1 binary from the stable channel. Windows gets the preview channel, because Herdr publishes Windows builds only there
- The asset SHA-256 is verified only when the manifest publishes a digest
- On Windows it mirrors the official versioned junction layout ([ADR 0165](../../docs/adr/0165-herdr-install-is-a-rust-port-that-keeps-the-manifests-and-the-windows-layout-of-the-official-installer.md))
- Fetching runs the system `curl` with an argument list, never through a shell. `--disable` stays the first argument, so that no `.curlrc` applies. Only HTTPS is allowed, also after a redirect. A loopback IP address may use HTTP, for the tests
- Do not add an HTTP, TLS or OpenSSL crate
- It does not depend on `horch-core`
- `src/net.rs` uses only `anyhow` and `std`. `src/download.rs` and `src/archive.rs` also use `sha2` and `flate2`, which `herdr-install` and `horch` have. Each `pub` item in a shared file must have a user in every crate that compiles it, or one build fails on dead code

## Work Guidance

## Verification

- `cargo test -p herdr-install`. The archive tests need the programs `zip` and `tar`
- CI builds the workspace on Windows (`build-windows` in `.github/workflows/ci.yml`)

## Child KEYS Index

- None
