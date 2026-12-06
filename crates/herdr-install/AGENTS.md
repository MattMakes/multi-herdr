# herdr-install

## Purpose

The installer of the Herdr CLI, as 1 binary that needs no shell, no curl and no PowerShell. It is a Rust port of the official `install.sh` and `install.ps1` of herdr.dev. `horch` releases ship it beside `horch`.

## Ownership

- `src/manifest.rs`: the release manifests, channels and platform targets
- `src/net.rs`: fetching with `ureq` and rustls
- `src/place.rs`: placing the binary, extracting a zip, promoting and pruning releases
- `src/win.rs`: the Windows layout
- `src/main.rs`: the flags, and the SHA-256 check of an asset

## Local Contracts

- It reads the same release manifests as `herdr update`, so installs and updates agree on what "latest" means ([ADR 0165](../../docs/adr/0165-herdr-install-is-a-rust-port-that-reads-herdr-update-manifests.md))
- macOS and Linux get 1 binary from the stable channel. Windows gets the preview channel, because Herdr publishes Windows builds only there
- The asset SHA-256 is verified only when the manifest publishes a digest
- On Windows it mirrors the official versioned junction layout ([ADR 0166](../../docs/adr/0166-herdr-install-mirrors-the-official-windows-junction-layout.md))
- Fetching uses `ureq` with rustls. Do not add a dependency on OpenSSL or on a system tool
- It does not depend on `horch-core`

## Work Guidance

## Verification

- `cargo test -p herdr-install`
- CI builds the workspace on Windows (`build-windows` in `.github/workflows/ci.yml`)

## Child KEYS Index

- None
