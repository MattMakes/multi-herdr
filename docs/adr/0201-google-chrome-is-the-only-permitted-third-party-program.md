# Google Chrome is the only permitted third-party program

Application recreation uses 1 third-party program: the Google Chrome that
the operator already installed. This is an operator-approved exception to
decision D1 in `docs/specs/external-imports.md`. The fleet runs 1 shared
instance. Each worker gets its own isolated browser context and tab. Our own
client drives Chrome with the Chrome DevTools Protocol (CDP). Playwright,
Puppeteer and other browser tools stay forbidden. 1 shared instance keeps
memory bounded, and a context per worker keeps cookies, storage and
recordings apart.

The outside app is not a tool. It is the subject of observation, and it runs
only inside an OS sandbox (`docs/specs/recreate.md`, stories 13 to 17).

## Consequences

- A worker creates its context with `disposeOnDetach: true` and never sends
  `Browser.close`. A worker that stops does not end the browser for others.
- The client connects to the endpoint of `horch browser`, which starts
  Chrome as [0005](0005-chrome-starts-with-mac-app-code-sign-clone-disabled.md)
  requires.
- Only the Chrome-client tests can start or attach to Chrome. All other
  tests use a loopback mock of the debugger endpoint or no browser.
- `recreate` runs only an installed Google Chrome: a file whose resolved path
  is 1 of the install paths in `cdp.TRUSTED_CHROMES`. A name check is not
  enough, because any program can have the name `google-chrome`. Before it
  reuses the Chrome of `horch browser`, it checks with `ps` that the pid runs
  a trusted path with 1 profile and popup blocking on.
- An explicit debugger endpoint is not checked. It stays the choice of the
  operator and the seam of the tests.
