# Application recreation drives the installed Google Chrome with its own CDP client

Application recreation observes a web app in the Google Chrome that the
operator already installed, and drives it with its own client of the
Chrome DevTools Protocol (CDP). This is an operator-approved exception to
[ADR 0255](0255-no-third-party-program-runs-in-the-fleet-and-a-needed-tool-is-built-here.md).
Playwright, Puppeteer and other browser tools stay forbidden for it. The
outside app is not a tool. It is the subject of observation, and it runs
only inside an OS sandbox.

`recreate` runs only a file whose resolved path is 1 of the install paths
in `cdp.TRUSTED_CHROMES`
(`skills/skill-intake/scripts/intakelib/recreate/cdp.py`). A name check is
not enough, because any program can have the name `google-chrome`. Each
worker gets its own isolated browser context and tab, which keeps cookies,
storage and recordings apart.

## Consequences

- In a fleet, `recreate` asks `horch browser endpoint` for the shared
  browser of the fleet and names its Chrome. It uses the answer only when
  `ps` shows that the pid runs a trusted path with 1 profile and popup
  blocking on. With popup blocking off, a page can open a second page that
  sends a request outside the origin allowlist before the client closes
  it.
- The shared browser of a fleet is normally the `chrome-headless-shell` of
  [ADR 0256](0256-horch-runs-1-shared-chrome-headless-shell-per-fleet-and-never-the-operators-chrome.md).
  `recreate` refuses that one and tells the operator to stop it or to give
  an endpoint. Without `horch`, `recreate` starts a headless Chrome of its
  own under its state folder.
- A worker creates its context with `disposeOnDetach: true`, and the
  client refuses `Browser.close`. A worker that stops does not end the
  browser for the others.
- An explicit debugger endpoint is not checked. It stays the choice of the
  operator and the seam of the tests.
- Every Chrome that it starts follows
  [ADR 0005](0005-chrome-starts-with-mac-app-code-sign-clone-disabled.md).
