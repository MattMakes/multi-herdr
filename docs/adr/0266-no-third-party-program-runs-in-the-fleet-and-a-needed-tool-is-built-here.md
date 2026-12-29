# No third-party program runs in the fleet, and a needed tool is built here

No third-party app, binary, CLI or npm package runs in the fleet or on the
operator machine. When the fleet needs a tool, it is built in this
repository. The operator decided this on 2026-11-24, when 3 outside projects
were imported: a tool that the fleet downloads and runs is code that nobody
here reviewed, and it runs with the operator's access.

## Consequences

- An outside project comes in as its behaviour, not as its program. A source
  that has an owner comes in by clean-room rewrite: no source text and no
  source code is copied. `horch review`, the palette script of
  `design-system` and the tokenizer of application recreation
  ([ADR 0200](0200-recreation-builds-its-import-graph-with-its-own-tokenizer.md))
  were written here for this reason.
- Chrome is an exception. The fleet shares 1 `chrome-headless-shell` that
  horch installs with `npx -y @puppeteer/browsers`
  ([ADR 0256](0256-horch-runs-1-shared-chrome-headless-shell-per-fleet-and-never-the-operators-chrome.md)),
  and application recreation drives the Google Chrome that the operator
  installed
  ([ADR 0201](0201-application-recreation-drives-the-installed-google-chrome-with-its-own-cdp-client.md)).
- The `node` of the operator
  ([ADR 0295](0295-ui-prop-tester-runs-a-specification-in-the-node-js-of-the-operator.md))
  and the `curl` of the operating system
  ([ADR 0296](0296-horch-fetches-over-https-with-the-curl-of-the-operating-system.md))
  are exceptions.
- horch itself runs 3 npm packages with `npx`: `@puppeteer/browsers` for
  that install (`crates/horch-core/src/browser/install.rs`), and the
  Playwright MCP server and the Chrome DevTools MCP server of
  `horch browser mcp` (`crates/horch-core/src/browser/mcp.rs`). No record
  makes them an exception.
- The agent CLIs of the harnesses are not tools in this sense. They are the
  fleet.
- The outside app of a recreation run is not a tool. It is the subject of
  observation and runs only inside an OS sandbox.
- A new exception is an operator decision and gets its own record.
