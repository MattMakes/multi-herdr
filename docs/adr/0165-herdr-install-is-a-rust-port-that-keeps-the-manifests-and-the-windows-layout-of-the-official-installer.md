# herdr-install is a Rust port that keeps the manifests and the Windows layout of the official installer

`crates/herdr-install` installs the latest Herdr CLI. It is the Rust port of
<https://herdr.dev/install.sh> and <https://herdr.dev/install.ps1>, as 1
binary that needs no shell, no curl and no PowerShell. It reads the same
release manifests as `herdr update` (`crates/herdr-install/src/manifest.rs`),
so installs and updates agree on what "latest" means. Fetching uses ureq
with rustls (`crates/herdr-install/src/net.rs`), so there is no OpenSSL to
find at build or run time on any platform. Avoiding that system dependency
is the reason the installer is a Rust binary rather than a shell script
plus curl.

On Windows, `crates/herdr-install/src/place.rs` puts each Herdr version in
its own release directory and points a `current` junction plus a visible
bin directory at it, exactly as the official installer does. An update then
never has to overwrite a `herdr.exe` that is running, and `herdr update`
keeps working against an install made by herdr-install. Unix is simple: 1
binary at `~/.local/bin/herdr`, matching `install.sh`. The Windows
complexity is load-bearing.

## Consequences

- The 2 channels publish 2 different asset shapes, and `manifest::RawAsset`
  accepts both: the stable manifest maps each platform key to a bare URL,
  and the preview manifest maps it to a URL with a SHA-256 and a format.
- The platform differences are deliberate. macOS and Linux get the stable
  channel. `manifest::Channel::default_for` picks preview on Windows because
  Herdr publishes Windows builds only on preview prereleases while native
  Windows support is in beta. The official PowerShell installer refuses
  `-Channel stable` for the same reason.
- `manifest::Target::asset_key` maps Windows on ARM64 to the
  `windows-x86_64` asset. There is no native ARM64 Windows asset, and the
  x86_64 build runs under emulation.
- The asset SHA-256 is verified only when the manifest publishes a digest.
  Stable manifests publish no digests, so on the stable channel TLS to the
  release host is the only integrity guarantee.
- Release directories are named with the sanitised version and the Rust
  target triple, the same way the official installer names them.
- The Windows asset is a zip that carries an app-local ConPTY runtime next
  to the binary. The whole archive is extracted, not just the executable.
- `extract_zip` resolves every entry through zip's `enclosed_name`, which
  rejects `../` and absolute paths. A hostile archive cannot write outside
  the release directory.
- Path computation lives in pure functions so it can be verified off
  Windows.
- `win::set_junction` makes directory junctions with `mklink /J`, not
  symlinks. Creating a directory symlink on Windows needs Developer Mode or
  elevation, and a junction does not. `mklink` is a cmd built-in, so no
  extra tooling is needed.
- `win::clear_link` removes an existing junction with `std::fs::remove_dir`,
  never `remove_dir_all`. `remove_dir_all` follows the junction and deletes
  the release directory it points at.
- `win::ensure_user_path` writes the user PATH directly to
  `HKCU\Environment` rather than using `setx`, because `setx` truncates
  PATH at 1024 characters.
- `place_binary` writes a bare binary to a staged file and renames it over
  the target. Overwriting a running binary in place fails on Windows and can
  crash the live process on Unix.
