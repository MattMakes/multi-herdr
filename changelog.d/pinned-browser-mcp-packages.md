- `horch browser mcp` starts `@playwright/mcp` 0.0.88 and `chrome-devtools-mcp`
  1.17.0, and horch installs `chrome-headless-shell` with
  `@puppeteer/browsers` 3.3.3. Before, each start could run a new package
  version. To update a pin, a maintainer reads the new version with
  `npm view <package> version`, changes it in
  `crates/horch-core/src/browser/mcp.rs` or `install.rs` and in the tests that
  name it, starts the server with `horch browser mcp <server>`, and lists its
  tools.
