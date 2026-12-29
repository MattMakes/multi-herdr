# horch runs 1 shared chrome-headless-shell per fleet, and never the operator's Chrome

`horch browser` owns the Chrome of a fleet. It installs `chrome-headless-shell`
into the data root
([ADR 0267](0267-programs-that-horch-installs-live-in-the-data-root.md)) and runs 1 instance per fleet. Each worker, MCP
server and test gets an isolated browser context in that instance. Before
this, every component started its own Chrome: a run measured 64 Chrome main
processes, about 13 GB of memory and a load of 49.

The fleet never runs the Google Chrome of the operator headless. macOS then
treats that Chrome as open, and the Dock icon no longer opens the operator's
own browser. The instance is per fleet and not per machine, so that the
`stop` or the idle timeout of 1 fleet cannot end the Chrome of another.

## Consequences

- A script that needs its own Chrome flags runs under
  `horch browser run-exclusive`, 1 at a time on the machine
  ([ADR 0289](0289-the-line-for-the-exclusive-browser-lock-gives-an-order-and-never-the-lock.md)).
- A page or a context that no client is attached to is not a client, so it does
  not keep the instance alive.
- The process-count guard only notifies. It stops no process, because a
  Chrome that it did not start can belong to the operator.
- A teammate reaches a browser MCP server through `horch browser mcp`, and
  not through a Chrome of its own.
- Application recreation is the exception: it drives the Google Chrome that
  the operator installed
  ([ADR 0201](0201-application-recreation-drives-the-installed-google-chrome-with-its-own-cdp-client.md)).
