# horch review serves a local review page

`horch review <file>` lets the operator review a spec or a ticket map. It was
a terminal UI built on `ratatui` and `crossterm`. It is now a web page that
horch serves on `127.0.0.1` (`crates/horch/src/cmd/review/server.rs`). The
server reuses the HTTP and security layer of the telemetry server: the
`Host` and `Origin` checks, the per-page token and the body limit. The page
files are in `crates/horch/review-ui/` and are embedded in the binary. They
follow the rules of `crates/horch/ui/`: only `index.html`, `.js` and `.css`
files, and a test checks that each file is served. The page walks the
operator through the steps of the walkthrough sidecar (`<spec>.walk.yaml`),
or 1 step for each `## ` heading when there is no sidecar.

## Consequences

- `ratatui` and `crossterm` are no longer dependencies.
- `horch review` prints `http://127.0.0.1:<port>/` and opens the browser.
  `--no-open` only prints the address, and `--port` sets the port.
- `horch review check <file>` validates the walkthrough sidecar, and `horch
  review answer` answers an operator question in an active review thread.
- The page listens only on the loopback address. It is not a remote review
  tool.
