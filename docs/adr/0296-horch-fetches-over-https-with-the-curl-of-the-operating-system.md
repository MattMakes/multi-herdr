# horch fetches over HTTPS with the curl of the operating system

An HTTP crate brings a TLS stack and a crypto library that horch would have to
build and to update for each advisory. `horch`, `herdr-install` and
`herdr-docs-sync` run the `curl` of the operating system instead. The operator
approved this exception to
[ADR 0266](0266-no-third-party-program-runs-in-the-fleet-and-a-needed-tool-is-built-here.md)
on 2026-12-29. macOS and Windows 10 or newer ship `curl`, and its TLS fixes
come with the operating system.

## Consequences

- A fetch needs `curl`. On a Linux without it, the error names the install
  command
- `crates/herdr-install/src/net.rs` is the only code that starts `curl`. It
  never uses a shell, ignores `.curlrc` and allows only HTTPS, also after a
  redirect. A loopback IP address may use HTTP, for the tests
