# A browser MCP server keeps no tab and no context after its connection ends

The tabs and contexts that an MCP server opens in the shared Chrome
([ADR 0256](0256-horch-runs-1-shared-chrome-headless-shell-per-fleet-and-never-the-operators-chrome.md))
must end with that server, also when it gets SIGKILL. A fleet found 108 tabs
and 157 contexts in a Chrome that had run for 22 hours.

Chrome disposes a context by itself only when the client made it with
`disposeOnDetach`, and only when the connection that made it ends. Playwright
asks for this. `chrome-devtools-mcp` does not: its isolated contexts and its
tabs in the default context stay.

`horch browser mcp chrome-devtools` therefore gives the server the URL of a
forwarder in its own process (`browser/tether.rs`). The forwarder adds
`disposeOnDetach` to each context that the server makes, and opens each tab
with no context in a context of that connection. Chrome then does the cleanup,
so no death of the server or of `horch` can skip it.

## Rejected

- Closing unused tabs from the supervisor. A tab does not say which client
  opened it. A client that attaches to all targets, as Playwright and
  Puppeteer do, makes each tab of each client look used.
- Closing the tabs from `horch` when the server ends. SIGKILL of `horch` skips
  it.

## Consequences

- A tab of this server does not share cookies or storage with the default
  context of the Chrome.
- A script that connects to the URL of `horch browser endpoint` has no
  forwarder. It makes its own context with `disposeOnDetach: true`.
