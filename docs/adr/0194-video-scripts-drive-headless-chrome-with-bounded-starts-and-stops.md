# Video scripts drive headless Chrome with bounded starts and stops

The video skills (`video-capture`, `video-render`, `video-qa`) and
`skills/one-page-design/scripts/check_page.py` drive headless Chrome over
CDP with Node or Python built-ins and no browser library. Every start and
stop is bounded and retried, because Chrome can hang in each of them. A
script that needs a Chrome with its own flags starts it behind
`horch browser run-exclusive`, 1 at a time on the machine.

## Consequences

- Chrome can deadlock in its own start-up fork, before it prints the
  DevTools URL. Each start gets a time limit, then that Chrome and its
  child processes are killed and the start is tried again, a fixed number
  of times.
- Chrome's helpers (network service, GPU, renderers) outlive the main
  process for a short time, and the network service writes its cache index
  into the user-data dir as it exits. A stop polls for them, then kills the
  rest, before the dir is removed.
- A window below Chrome's minimum size can stall `Page.captureScreenshot`
  for good. The window never goes below a minimum, and a device metrics
  override sets the viewport.
- The render uses the tab that Chrome opened at launch. A tab from
  `Target.createTarget` can stay in the background, where it stops
  producing frames and a screenshot never returns.
- `--allow-file-access-from-files` lets a `file://` scene read its own
  image pixels. Without it the canvas is tainted and the pre-upscale check
  cannot run.
- On macOS, Chrome copies its app into a `code_sign_clone` folder at each
  start. A Chrome killed during its start leaves that copy on the disk,
  and macOS records each copy as 1 more "Google Chrome" in its privacy
  lists. Every launch passes `--disable-features=MacAppCodeSignClone`.
- Code sent to the page is serialised with `toString`, so it is written as
  named function declarations that use only browser globals and each
  other. A reference to a module-level name breaks inside the page. A
  self-test runs before the module-level constants are set, and a `const`
  reference throws there.
- The materials capture loads only local URLs by default. Any other URL,
  and any request to another host, needs `--allow-network`, which only the
  operator may pass. A teammate cannot make the capture reach the network
  on its own.
- The materials capture caps a full-page screenshot at the height that
  Chrome can capture, and treats a cross-origin style sheet, whose rules
  throw when read, as having no readable rules.
