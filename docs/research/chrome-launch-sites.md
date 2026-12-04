# Google Chrome launch sites

Date: 2026-12-01. Revision: `ca11987e`. Machine: macOS, arm64, 32 CPUs, Google Chrome 158.0.8127.38, Node 24.10.0.

Claim labels:

- **code**: read in this repository or in an installed package, with file and line.
- **measured**: I ran it on this machine, with my own Chrome processes and temporary profiles, or a read-only `ps`.
- **doc**: a URL.
- **not tested**: no run supports the claim.

## Summary

- S1. The test binary `browser_driver` is the cause of the count. At 14:47:38, 60 of the 64 main Chrome processes on the machine
  had a `ui-prop-tester-profile-*` profile, and the other 4 had a `.tmp*` profile, which is the name form of `ExternalChrome`. They came
  from 2 copies of the binary that ran at the same time. No main Chrome belonged to 1 of the 8 running Playwright MCP servers (measured).
- S2. **The 21 instances very probably did have `--headless`.** All 60 live instances had it (60 of 60). It is the second-to-last argument,
  at character 740 of a 761-character `ps` line, so a shortened line does not show it. See Q4.
- S3. A killed parent leaves Chrome alive. `SIGKILL`, `SIGTERM` and `SIGINT` of the parent all left Chrome with parent PID 1 (measured).
- S4. `BrowserDriver` can attach to a running Chrome, but it never makes a browser context. 3 of its calls affect the default context
  when Chrome is shared. See Q2.
- S5. 1 idle Chrome instance costs about 220 MB of physical footprint, and 1 more context with 1 trivial page in a shared Chrome costs about 70 MB (measured).
- S6. A tab per test in the default context, which is the T-29 target, fixes the count but shares cookies and the download folder (measured, section 9, P1).
- S7. The binary `chrome-headless-shell` costs 47 MB for 1 instance and about 18 MB for 1 context (measured). This is a separate
  variable from sharing. It applies to designs A, B and C.

Corrections of the ticket's known facts:

- `pw_bench.py` starts Godot, not a browser. The name means tuning bench. No Playwright or Chrome reference is in its code
  (`skills/incremental-game-design/scripts/pw_bench.py:2-4`, `:3236`).
- `chrome-devtools` is in 3 teammate files, not 1: `teammates/frontend-developer.md:30`, `teammates/landing-page-builder.md:28`,
  `teammates/motion-engineer.md:27`.
- "About 160 MB each before helper processes" understates the tree. See S5 and section 7.

## 1. Search

Search of `crates skills scripts teammates docs/recipes` for `chromium.launch`, `puppeteer`, `playwright`, `chrome-devtools`,
`remote-debugging`, `--headless`, `headless-shell`, `connect_over_cdp`, `Google Chrome`, `google-chrome` and `chromium`: 272 lines.
Most `--headless` matches are Godot. `docs/recipes` starts no browser.

## 2. Launch sites

"Killed parent" is `SIGKILL` of the parent unless the row says otherwise. No launcher in this table has a watchdog for a dead parent.

| # | Site | Caller | Mode | Profile | Instances at the same time for 1 call | What stops it |
|---|---|---|---|---|---|---|
| L1 | `crates/ui-prop-tester/src/browser/process.rs:84` (`ChromeProcess::launch`), reached from `browser/mod.rs:98` | 43 of the 46 tests in `tests/browser_driver.rs` (see below); CLI `browser test` (`commands.rs:10`), `browser fuzz` (`commands.rs:22`) and `browser shrink` (`commands.rs:26`) | Test: headless (`tests/support/mod.rs:36`). CLI: headed, unless `--headless` (`cli.rs:193`, `process.rs:116`) | New `ui-prop-tester-profile-*` folder for each (`process.rs:90`) | Test binary: 1 for each running test, at most the libtest thread count (32 here, no `RUST_TEST_THREADS` or `test-threads` is set for this binary). `fuzz`: `--parallelism`, default 1 (`fuzz.rs:68`). `shrink`: `--parallelism` (`shrink.rs:166`, `:237`) | `Browser.close`, then 5 s, then `SIGKILL` of the process group (`mod.rs:738-747`, `process.rs:202`). Also from `Drop` (`mod.rs:892`, `process.rs:234`). Killed parent: Chrome lives |
| L2 | `crates/ui-prop-tester/tests/support/mod.rs:218` (`ExternalChrome::launch`) | 2 tests (`browser_driver.rs:1385`, `:1413`) | headless (`:222`) | New `.tmp*` folder (`:219`) | 1 for each test | `Drop`: `SIGKILL` of the group (`:316`). Killed parent: Chrome lives, by the same mechanism as L1 |
| L3 | `crates/ui-prop-tester/src/inspect.rs:107` (`open`, `xdg-open`) | CLI `browser inspect` without `--no-open` (`inspect.rs:67`) | Headed, in the user's default browser | The user's | 0 new browser processes if the browser is open | The user. Tests pass `--no-open` (`tests/inspect_server.rs:261`, `:284`, `:298`, `:316`) |
| L4 | `@playwright/mcp@latest`: `design-critic.md:26`, `design-system-engineer.md:27`, `frontend-developer.md:29`, `landing-page-builder.md:27`, `motion-engineer.md:26`, `qa-engineer.md:23` | MCP server of 6 teammates | Headed by default (section 4) | Persistent folder for each workspace | 1 for each worker that used a browser tool | Server exit or `browser_close`. Killed server: not tested |
| L5 | `chrome-devtools-mcp@latest`: `frontend-developer.md:30`, `landing-page-builder.md:28`, `motion-engineer.md:27` | MCP server of 3 teammates | Headed by default (section 4) | Persistent folder, the same for the whole machine | 1 for each machine with the default profile. A second launch fails | Server exit. Killed server: not tested |
| L6 | `skills/video-capture/scripts/capture.mjs:118` | Skill script, `--self-test`, `scripts/live/video.sh:69` | `--headless=new` (`:99`) | New `cap-chrome-*` (`:97`) | 1 for each scene. Self-test: at most 4, 3 `web` and 1 `err` (`:477-478`) | `finally`: `SIGTERM`, then helpers (`:429`, `:442`). No signal handler. Killed parent: not tested for this script. See the note |
| L7 | `skills/video-capture/scripts/materials.mjs:562` | Skill script, `--self-test`, `scripts/live/video.sh:70` | `--headless=new` (`:540`) | New `materials-chrome-*` (`:535`) | 1 | `finally`: `SIGTERM` and wait without a limit (`:573-582`). See the note |
| L8 | `skills/video-render/scripts/render_frames.mjs:285` | Skill script, `--self-test`, `scripts/live/video.sh:67` | `--headless=new` (`:183`) | New `video-render-chrome-*` (`:284`) | `--scene`: 1. `--scenes`: 1 for each worker, default 60 % of CPUs, 1 to 8 (`:941`, `:977`). The worker is a child `node` process | `finally`: `SIGTERM`, 5 s, `SIGKILL`, then helpers (`:230`, `:249`, `:467`). See the note |
| L9 | `skills/video-qa/scripts/text_audit.mjs:470` | Skill script, `--self-test`, `scripts/live/video.sh:71` | `--headless=new` (`:389`) | New `video-qa-text-audit-chrome-*` (`:469`) | 1 | As L8 (`:442`, `:449`). See the note |
| L10 | `skills/one-page-design/scripts/check_page.py:424` | Skill script, `--preview` | `--headless` (`:419`) | None: no `--user-data-dir`, no debugging port | 1 | Exits after the screenshot. 120 s timeout |
| L11 | `skills/one-page-design/scripts/tests/test_starter_page.py:125` | Python test | `--headless` | None | 1 | Exits after the PDF. 120 s timeout |
| L12 | `skills/video-direction/SKILL.md:119`, `skills/video-motion-match/SKILL.md:39` | Command that the skill tells the agent to run | `--headless=new` | None | 1 for each command | Exits after the screenshot |
| L13 | `skills/ui-redesign/references/evidence.md:19` (`chromium.launch()`), `skills/landing-page/references/review-loop.md:16` | Example that the skill tells the agent to run, if the project has Playwright | Playwright default | Playwright default | 1 | The agent's script |

Note for L6 to L9: they spawn without `detached`, so Chrome is in the process group of the script. A `Ctrl-C` at a terminal reaches Chrome.
A kill of the script alone does not (code: no `process.on('SIGTERM')` or `SIGINT` handler in the 4 scripts; the only `process.on` calls
are `exit` handlers that remove self-test folders). `finally` does not run after a signal without a handler.

Not a browser launch: `horch-core` only passes MCP config. The test text in `crates/horch-core/src/harness/launch.rs:1876`, `:2268` and the JSON
oracles start no browser. The `--version` checks in `teammates/video-*.md` and `scripts/live/video.sh` start Chrome only to print its version.
`skills/skill-creator/scripts/run_loop.py:279` and `eval-viewer/generate_review.py:461` call `webbrowser.open` (default browser).

L1 test count: the other 3 of the 46 tests are the 2 `ExternalChrome` tests (L2) and `browser_driver.rs:529`, which returns a setup error before
the launch (`mod.rs:73` runs before `mod.rs:98`). `browser_driver.rs:903` and `:1050` each open 2 sessions, one after the other, not together.

## 3. `ui-prop-tester` questions

### Q1. Can `BrowserDriver` attach to a running Chrome?

Yes. The field is `BrowserConfig::remote_debugger: Option<String>` (`driver.rs:127`). `ws://.../devtools/browser/<id>`, `http://host:port` and a
page URL `ws://.../devtools/page/<id>` all work (`mod.rs:84-96`, `process.rs:240`). `wss://` and `https://` are refused (`process.rs:245`).
`create_target` (`driver.rs:128`) makes the driver open its own page.

CLI: `browser test-external --remote-debugger URL [--create-target]` (`cli.rs:275`, `:280`, `commands.rs:14-20`).
Tests: `browser_driver.rs:1385` (HTTP URL, attaches to the open page) and `:1413` (browser WebSocket URL, `create_target`).

### Q2. Browser context, or does the driver own the browser?

It never calls `Target.createBrowserContext`. No match is in `crates/ui-prop-tester/src` (search of `src/browser`). It creates a page with
`Target.createTarget` and no `browserContextId` (`mod.rs:212`), so the page is in the default context.

| Concern | Behavior | Safe when Chrome is shared? |
|---|---|---|
| Cookies and storage | `Network.setCookie` on the page session (`mod.rs:290`), into the context of that page. The fresh profile is the only isolation | No. Two pages in the default context share cookies and storage |
| Permissions | `Browser.grantPermissions` with an origin and no `browserContextId` (`mod.rs:354`, `:365`) | Only for the default context. In a new context this call did not change the result: `geolocation` stayed `prompt`. With `browserContextId` it became `granted` in that context only (measured) |
| Downloads | `Browser.setDownloadBehavior` without `browserContextId` (`mod.rs:305`, `:777`) | Only for the default context. In a new context no file reached the folder. With `browserContextId` the file reached it (measured). Each driver also overwrites and, on exit, resets the browser default |
| Window size | Page-level `Emulation.setDeviceMetricsOverride` (`mod.rs:331`). `--window-size` is only a launch argument (`process.rs:97`) | Yes for the viewport. The window size comes from the launch |
| Coverage | Page session `Profiler` (`mod.rs:260-268`, `:695`) | Yes, per page session |
| Popups | `Target.setDiscoverTargets` (`mod.rs:314`), then closes only targets whose `openerId` is its own page (`reflex.rs:94-104`) | Yes by code, since it checks the opener |
| Browser close | `Browser.close` only if the driver launched Chrome (`mod.rs:738-741`). An attached driver closes only its created page, or detaches (`mod.rs:749-774`) | Yes, for attach mode. In my test a `Browser.close` from any client ended Chrome for all clients, exit 0 (measured) |
| Page choice | Without `create_target`, a launched driver takes the first page of the browser (`mod.rs:206`). An attached driver takes the first page in its boundary (`mod.rs:189`) | No. Two attached drivers without `create_target` take the same page |

`mod.rs:213` sets `created_target = external`, so a page made on a launched Chrome is not closed separately. The browser close covers it.

### Q3. Tests that need a headed browser, a fresh profile or a browser-level setting

- **Headed:** none. `support::config` sets `headless: true` (`support/mod.rs:36`), and no test sets it to `false`.
- **Fresh profile or context** (they read or set cookies, or rely on clean state): `:986` (cookies). All others need only that no state of
  another test leaks in, for example `:470` (`file:` origin) and `:546` (downloads).
- **Browser-level setting:** `:948` (permissions), `:546` (download folder). `Browser.grantPermissions` and `Browser.setDownloadBehavior` run for every test
  (`mod.rs:305`, `:354`), not only these 2.
- **Launch argument:** no test passes one. The launch arguments of L1 are fixed, except `--headless` and `--no-sandbox`, which the config fields set.
- **Own Chrome by intent:** `:1385` and `:1413` check that the driver leaves the browser running, so they need a Chrome that they own.
- **Page-level settings, no browser need:** `:1029` (device scale), `:1050` (coverage), `:1139` (virtual time), `:752` (resize), `:967` (headers).
- **Virtual time:** `:1139` sets `Emulation.setVirtualTimePolicy` on the page session (`mod.rs:273`). Its effect on other pages of 1 Chrome is not tested.
- **Back/forward cache:** `:358` requires a `bfcache` restore. Whether it holds in a shared Chrome is not tested.

### Q4. Why no `--headless` on the 21 instances?

The config is headless, and the code passes it: `process.rs:116-117`, with `headless: true` from `support/mod.rs:36`. At 14:47 I read full command
lines, and all 60 had it:

```
$ ps -axww -o pid,ppid,pgid,rss,command | grep ui-prop-tester-profile | grep -v -- --type= | wc -l        -> 60
$ (same lines) | grep -c -- --headless                                                                    -> 60
... --use-mock-keychain --mute-audio --headless about:blank
```

`--headless` is appended after 19 other arguments (`process.rs:94-117`), so any `ps` output that cuts the line hides it. I could not see the
21 processes, so the cut line is the likely cause and not a proven one. The alternative, that those instances came from the CLI without
`--headless` (`cli.rs:193`), is not excluded by evidence. The `--window-size` of that run can tell: the CLI default is 1024x768 (`cli.rs:198-200`), the test is 800x600.

### Q5. Does a killed test binary leave Chrome?

Yes for a kill; the code has no protection.

- Chrome is started in its own process group (`process.rs:130`). Cleanup is only `Drop`, `shutdown` or `kill` (`process.rs:234`, `mod.rs:892`).
  Rust runs `Drop` after a panic. No `panic` setting is in `Cargo.toml`. A signal that ends the process runs no destructor, and the separate
  group means a signal to the parent's group does not reach Chrome. No signal handler exists in the test binary. The CLI handler is only for
  `SIGINT`, and a second `SIGINT` calls `_exit(130)` (`engine.rs:189-205`).
- Measured with a Node parent that started Chrome in its own group: `SIGKILL`, `SIGTERM` and `SIGINT` of the parent all left Chrome alive,
  with parent PID 1. Output: `parent SIGKILL -> Chrome: 68704 1 Ss` (same form for the other 2 signals). This models the launcher; I did not kill the Rust binary.
- A leftover Chrome keeps its temporary profile folder.
- Process 49092 is a different case. Its parent PID was 1 while it and its instances lived, so the test binary itself was alive. The same
  shape is on the machine now: test binary 56461 and later 65035 had parent PID 1. They were started by `($B > log &)` in a shell loop, whose
  subshell ends and leaves the binary to PID 1. Its Chrome children had the binary as their parent, not PID 1. So PID 1 on the test
  binary alone does not show a leak. A Chrome with parent PID 1 does. I do not know how 49092 itself was started.

## 4. MCP servers

Docs were read today from the `main` branches. Installed code read: `@playwright/mcp` 0.0.86 (`playwright-core` 1.66.0-alpha-2026-11-18) and
`chrome-devtools-mcp` 1.14.0, both in `~/.npm/_npx`. `npx -y ...@latest` in the teammate files can give another version later.

| | Playwright MCP | Chrome DevTools MCP |
|---|---|---|
| Attach flags | `--cdp-endpoint` (env `PLAYWRIGHT_MCP_CDP_ENDPOINT`), `--cdp-header`, `--cdp-timeout`; `--extension`; `--endpoint` ("Bound browser endpoint to connect to") (doc P) | `--browserUrl`/`--browser-url`, `--wsEndpoint`/`--ws-endpoint`, `--wsHeaders`, `--autoConnect` (doc D1, D2) |
| Default mode | Headed; `--headless` for headless (doc P) | Headed; `--headless` default `false` (doc D1) |
| Default profile | Persistent, `~/Library/Caches/ms-playwright/mcp-{channel}-{workspace-hash}`, one folder for each workspace root (doc P) | `~/.cache/chrome-devtools-mcp/chrome-profile`, the same for all projects and not cleared (doc D2) |
| Profile sharing | "can only be used by one browser instance at a time" and concurrent clients "will conflict" (doc P) | "Only one browser can use it at a time" (doc D2). The code turns a clash into an error that names `--isolated` (`BrowserManager.js:340-341`) |
| Isolation flag | `--isolated`: profile in memory. With `--cdp-endpoint` it selects `browser.newContext()`; without it, `browser.contexts()[0]` (the default context) (code: `coreBundle.js:76574`, `:76314`) | `--isolated`: temporary profile (doc D1). A tool parameter `isolatedContext` makes a named isolated context (doc D3) |
| Lifetime | Own browser: `--idle-timeout` default 1 hour if headless, never if headed; exit closes it (doc P; `coreBundle.js:75715-75727`, `:75746`, `:76306`) | Browser starts at first use of a tool (README, doc D4). `--idle-timeout`: closes an own browser, only disconnects from an attached one; off by default (doc D1, `BrowserManager.js:470-482`, `:526-532`) |

Isolation between 2 clients of 1 browser, Playwright (measured with `playwright-core` `connectOverCDP`, not through the MCP server):

- Both clients saw the same default context. Client B listed client A's page and read its cookie.
- `A.newContext()` was isolated: no cookie, no storage. B did not list that context.
- `A.close()` removed A's isolated context and left Chrome and the pages of the default context running.
- `B.contexts()[0].close()` (default context) did not end Chrome, and the 2 pages stayed.

So with `--cdp-endpoint` alone, 2 Playwright MCP servers share cookies, storage and pages. With `--cdp-endpoint --isolated`, each has its own
context (code, at `coreBundle.js:76574`; that flag pair was not run). A stale page of the default context stays after a client leaves.

Chrome DevTools MCP with 2 clients of 1 browser: not tested. The code attaches with `puppeteer.connect` (`BrowserManager.js:436`), and on
exit it disconnects and leaves the browser (`:530`). Its isolation is per page through `isolatedContext`, chosen by the model at call time, not by
a flag on the server.

Docs: P = https://raw.githubusercontent.com/microsoft/playwright-mcp/main/README.md ,
D1 = https://raw.githubusercontent.com/ChromeDevTools/chrome-devtools-mcp/main/docs/configuration.md ,
D2 = https://raw.githubusercontent.com/ChromeDevTools/chrome-devtools-mcp/main/docs/advanced-usage.md ,
D3 = https://raw.githubusercontent.com/ChromeDevTools/chrome-devtools-mcp/main/docs/tool-reference.md ,
D4 = https://raw.githubusercontent.com/ChromeDevTools/chrome-devtools-mcp/main/README.md .

## 5. Scripts: can they take an endpoint?

None has an endpoint option now. The 4 Node scripts speak CDP directly over Node's built-in `WebSocket`; they use no Playwright or Puppeteer
(`skills/video-capture/SKILL.md:37` forbids it).

| Script | Place where an endpoint would enter | Library call | What it assumes |
|---|---|---|---|
| `capture.mjs` | `new WebSocket(wsUrl)` at `:140`, `wsUrl` from `startChrome` at `:139` | `WebSocket`, `Target.createTarget` (`:163`) | Own page, no context; stop at `:429` is by process |
| `materials.mjs` | `new WebSocket(chrome.url)` in `openPage`, `:610` | `WebSocket`, `Target.createTarget` (`:619`) | Own page, no context; `closeChrome` kills the process (`:578`) |
| `render_frames.mjs` | `connect(proc)`, `:217-226` | `WebSocket` | Needs launch flags: `--force-device-scale-factor=1`, `--disable-gpu`, `--disable-lcd-text`, `--force-color-profile=srgb`, `--font-render-hinting=none`, `--allow-file-access-from-files` (`:181-191`). These are process-wide, so a shared Chrome must have them |
| `text_audit.mjs` | `openSocket`, `:419` | `WebSocket`, attaches to the first existing page (`attachPage`, `:498-501`) | Takes the first page, so it is unsafe on a shared Chrome. Launch flags at `:388-396` |
| `check_page.py` | None | None. It runs Chrome as a command with `--screenshot` (`:419`) | No CDP client in the script |
| `pw_bench.py` | Not applicable: starts Godot | | |

`capture.mjs` and `materials.mjs` also use process-wide launch flags: `--force-color-profile=srgb` and (in `capture.mjs`) `--disable-lcd-text` and
`--font-render-hinting=none` (`capture.mjs:99-102`, `materials.mjs:540-542`).

## 6. A second process with the same `--user-data-dir`

1. **Headless + headless, same folder (measured):** the second Chrome did not start. It printed
   `Failed to create .../SingletonLock: File exists (17)` and `Aborting now to avoid profile corruption`, and exited with code 21. It opened nothing in the first
   Chrome. `DevToolsActivePort` did not change. The first Chrome kept its 1 page.
2. **Headed second process (not tested on this machine):** Chromium's source says that the second process sends its directory and command line to the
   first through a socket, and then exits. Source: https://chromium.googlesource.com/chromium/src/+/refs/heads/main/chrome/browser/process_singleton_posix.cc ,
   file comment. I did not run it, to avoid a window on the operator's screen. The first process may open a page for it.
3. **Lock:** `SingletonLock` is a symlink to `<hostname>-<pid>` (measured: `Matthews-Mac-Studio.local-61282`; same source). If the first process does
   not answer, the source says the second one kills it with `SIGKILL` and starts (same source; not tested).
4. **`DevToolsActivePort`:** Chrome writes it in the `--user-data-dir` folder. Line 1 is the port and line 2 is the browser path
   (measured: `57043\n/devtools/browser/3ebf8011-...`). The source writes it atomically after the port is bound:
   https://chromium.googlesource.com/chromium/src/+/refs/heads/main/content/browser/devtools/devtools_http_handler.cc (lines 302-322).
   `--remote-debugging-port=0` was used, so a fixed port is not needed.
5. **The file outlives Chrome (measured):** after `SIGKILL`, and after a normal `Browser.close` with exit 0, the file was still there. A new Chrome in the
   same folder replaced it. So the file alone does not show that Chrome is alive. A connect or a `/json/version` request is needed.
6. **Stale lock (measured):** after `SIGKILL`, a new Chrome with the same folder started and gave a new address.
7. **Default profile:** Chrome 136 and later ignore `--remote-debugging-port` for the default data directory. A non-default `--user-data-dir` is needed.
   Source: https://developer.chrome.com/blog/remote-debugging-port .

## 7. Memory measurements

Method: 1 Chrome in its own process group, with the flags of L1 in substance. Pages are trivial `data:` pages. `footMB` is the sum of `phys_footprint` from
`footprint` over all processes of the group. `rssMB` is the sum of RSS, which counts shared pages more than once. Wait 10 to 15 s before each reading.

| Case | Google Chrome 158 `--headless` | `chrome-headless-shell` (Playwright build 1248) |
|---|---|---|
| 1 idle instance | 10 processes, 221 MB footprint, 898 MB RSS | 4 processes, 46 MB, 243 MB RSS |
| 5 instances, each | 217 to 236 MB | 46 to 47 MB |
| 1 instance + 1 context | 293 MB | 65 MB |
| 1 instance + 5 contexts | 529 MB | 137 MB |
| 1 instance + 10 contexts | 879 MB, 37 processes | 228 MB, 14 processes |
| After contexts are disposed | 169 to 225 MB | 48 to 56 MB |
| Slope for each context (5 to 10) | 70 MB | 18 MB |

Context cost in full Chrome includes 3 new renderers for each page. I saw them in the process counts. I did not identify each renderer.
In the live run the 60 instances had a mean of 10 processes and 915 MB RSS, 53.6 GB RSS in total (measured by process group). RSS counts shared
memory many times. The footprint for 60 is about 60 x 220 MB = 13 GB (calculated, not measured on those processes).
This machine is a Mac Studio with 512 GB (`sysctl hw.memsize`, `hostname`). The ticket says laptop. I measured only this machine.

`disposeOnDetach: true` worked: after the client socket closed, 0 contexts were left and Chrome stayed alive (measured). Contexts of 2 clients were
isolated for cookies, both pages reported `visible` and `hasFocus() == true` (measured, 1 page in each context).

## 8. Designs compared

Facts only. "Context" is a CDP browser context. Memory is from section 7.

### A: 1 Chrome for each process, shared by its tests through contexts

- **Memory:** for 32 parallel tests, about 220 MB + 32 x 70 MB = 2.5 GB, against 32 x 220 MB = 7 GB (calculated from measured slopes with trivial pages). Two copies of the binary still give 2 Chromes.
- **Isolation risks:** Q2 table. `BrowserDriver` needs a context, and `browserContextId` on `createTarget`, `grantPermissions` and `setDownloadBehavior`. The 2 measured failures (permissions and downloads) appear if only the page is put in a context. A browser crash, or 1 `Browser.close`, ends all tests of the process.
- **Lifetime and leaks:** the owner is the test process, so the Chrome of a killed binary still leaks (Q5), but it is 1 Chrome and not up to 32. A Rust `static` is not dropped at process exit, so a stop rule for a Chrome in a `static` must not depend on `Drop` (language rule, not tested).
- **Covers:** L1 for tests. `fuzz` and `shrink` run several drivers in 1 process, so they fit the same shape. `test` has 1 driver. L2 stays, by intent. Not L4 to L13.

### B: 1 Chrome for each machine, from a fixed profile in the horch state folder

- **Memory:** about 220 MB + 70 MB for each open context for the machine. 2 test binaries share 1 Chrome.
- **Isolation risks:** as A, plus all workers and runs share 1 browser process. A crash, `Browser.close` from any client, or a Chrome update affects all of them. `Browser.setDownloadBehavior` without a context is shared state. Process-wide flags must serve all clients at the same time: L8 and L9 need `--disable-gpu`, `--force-device-scale-factor=1` and others, L6 needs `--disable-lcd-text`, and L1 sets `--disable-smooth-scrolling` (section 5, `process.rs:97-114`). Headed L4 and L5 do not fit 1 headless Chrome without `--headless` on each side (code; a headed view is then lost).
- **Finding it:** `DevToolsActivePort` is in a fixed place, but it is stale after a crash or a normal close (section 6.5), so a client must verify it. Only 1 Chrome can hold the profile (section 6.1), so a losing starter exits with 21 and can then read the file. A profile lock gives the start race a safe result.
- **Lifetime and leaks:** Chrome does not stop when its clients leave (measured: after the socket closed, Chrome stayed). `disposeOnDetach` removes the contexts of a dead client, so only the count of clients is needed for the stop rule. A process that owns the count (for example a daemon) can itself be killed, and then Chrome lives on with parent PID 1 (Q5). Its one leftover Chrome stays findable in the fixed profile, unlike the random folders of L1.
- **Covers:** L1, L2 partly, and any client that takes an endpoint: L4 (`--cdp-endpoint`, with `--isolated`), L5 (`--wsEndpoint` or `--browserUrl`, with `isolatedContext` per call), and L6 to L9 after a code change (section 5). L10 to L12 have no endpoint: they are one-shot commands.

### C: a machine-wide limit on the count, no sharing

- **Memory:** limit x 220 MB for L1 (limit 4: about 0.9 GB). With `chrome-headless-shell`, about 47 MB each.
- **Isolation risks:** none new. Each instance keeps its own profile and flags.
- **Lifetime and leaks:** a leaked Chrome (Q5) uses no slot if the slot is a lock held by the dead parent, and then the limit counts too few. If the slot is held until Chrome ends, a leak takes a slot for good. Tests wait for a slot, and libtest has no time limit, so a run gets slower: 46 tests with `n` slots take at least `46 / n` sessions in series. Tests hold their slot for the full time of the session, and `LAUNCH_TIMEOUT` is 90 s (`process.rs:13`), so waiting for a slot must not count as part of the launch.
- **Covers:** all launch sites whose launcher asks for a slot: L1, L2 and L6 to L9 after a code change. L4 and L5 are started by `npx`, so a limit must wrap the command. L10 to L12 need a wrapper too.

### Facts common to A, B and C

- The count comes from libtest threads: 32 CPUs here give up to 32 at once for each binary. `--test-threads` or `RUST_TEST_THREADS` limits it (code: neither is set).
- CI does not run these tests unless `UI_PROP_TESTER_BROWSER_TESTS=1` (`support/mod.rs:17-21`).
- A is a subset of B for L1: both need the same driver change, and differ in who owns Chrome.

## 9. The 7 proposals of run `telemetry-ui`

Input files, read in the main checkout: `ai_docs/plans/shared-chrome/telemetry-ui-findings.md`, `ai_docs/plans/telemetry-ui/shared-chrome.sh` and
`browser-rule.md`. The proposals are named P1 to P7 in the order of that file.

### Claims of that file

| Claim | Result |
|---|---|
| 65 main processes, 461 helpers, load 70 to 81, about 21:45Z | Not verified for that time. My reading at 14:47:38 local (21:47:38Z): 64 main processes, 592 helpers (396 renderers, 130 utility, 66 GPU), load about 49 at 14:47 |
| 60 used `ui-prop-tester-profile-*`; parent is `browser_driver-<hash>` | Verified: 60, parents 56461 and 56462, both `browser_driver-199d428fd725a32c` |
| `ChromeProcess::launch` at `process.rs:84` | Verified. The earlier fact file has no line; this is the function line |
| 46 tests, about 32 instances for each `cargo test` | 46 tests verified. 32 is the CPU count, so it is the libtest default. 2 binaries held 60 + 4 = 64 |
| 2 copies of the binary ran at the same time, now stopped | Verified: the shell loop `($B ... &) ; $B` at 14:47. No `deps/browser_driver` process at my last reading after 14:58 |
| The same tests fail at random under load | **Not shown by the logs I read.** 4 of 4 runs of that loop failed 44 of 46 tests in about 285 s, all with `the page was not ready within 120s` (`$TMPDIR/a1.log`, `b1.log`, `a2.log`, `b2.log`). The message comes from `await_ready`, an uncommitted change in the T-29 worktree. The 2 passing tests do not call it. The logs do not separate load from that change. The earlier failures are only in the ticket text (`fix-browser-driver-load-ticket.md`) |
| Each Playwright MCP teammate starts its own browser | By docs and code, yes, on first use of a tool. At my reading 8 servers ran and 0 of the 64 main Chromes was theirs, so an idle server holds no browser |
| T-29 not landed | Verified at 14:58: its branch equals `fleet/telemetry-ui` (`2a0e327e`), with 2 uncommitted files. At that time the diff added waits to `tests/support/mod.rs`; it had no shared Chrome in the part I read |
| The script starts or reuses Chrome on 9333 and prints the address | Verified by reading (`shared-chrome.sh:3-17`). A Chrome with that port and profile was running at 14:58, parent PID 1 (PID 72426), and answered `/json/version` |

### P1. 1 Chrome for each test binary; take T-29

- **For:** removes up to 31 of 32 Chromes of 1 run. It is design A in tests only. The T-29 ticket says the driver can attach and create a target, which is true (Q1). It changes no product file.
- **Against (measured):** T-29 uses a new tab, not a context. With 2 tabs in the default context of 1 Chrome, A set `Browser.setDownloadBehavior`, then B did, and A's download landed in B's folder (A's folder was empty). A cookie set for A's origin was sent with B's request on another port of `127.0.0.1`. Each driver sets the download folder at open (`mod.rs:305`) and resets it at close (`mod.rs:777`), so `:546` races with every parallel test, and `:986` can affect or be affected by other tests that use cookies on `127.0.0.1`. T-29 names only browser-wide permission, launch and profile tests as exceptions.
- **Against:** a context, which removes these 2 problems, needs `browserContextId` in product code (Q2). The T-29 ticket forbids a product change without a QUESTION.
- **Against:** its own limit is at most 3 main Chromes for 1 run, not 1. It does not change `fuzz`, `shrink` or any non-test site.

### P2. A machine-wide limit for the `check` step of `horch ledger finish`

- **For:** the step has 1 entry point: `check` (`crates/horch-core/src/taskledger/finish/land.rs:284`) and `run_check` (`:63`). It bounds every heavy check, not only Chrome. The repository has no machine-wide semaphore for `check` (a search for `semaphore`, `flock` and `try_lock` in `crates/horch*/src` found only file and mail locks). A `flock` pattern exists (`fsx.rs:573`).
- **Against:** it limits steps, not Chromes: 1 slot still runs up to 32. A worker that runs `cargo test` by hand, as T-29 did, is not limited. `run_check` has a timeout (`:68`), so the wait for a slot must not count in it. Workers that wait can also pass the 10-minute progress check. A `flock` is released by the OS when its holder dies; a count in a file is not.

### P3. A fleet browser service with `HORCH_BROWSER_CDP`

- **For:** the machine-wide address that design B needs. A fixed profile makes a leftover Chrome findable. `shared-chrome.sh` already shows that the launch works.
- **Against:** the script has no stop rule, and Chrome lives on with parent PID 1 (verified: PID 72426). `close_run_cmd` exists (`crates/horch/src/cmd/taskledger.rs:1752`) and `fleet_stop` (`recipes.rs:708`) only records a stop, so "stops it when unused" needs a new client count. `fleet_stop` is per project, and 1 machine can have several runs at the same time.
- **Against:** the script checks only that a process answers `/json/version` on port 9333, so any Chrome with that port is accepted. If the port is taken, the launch fails after 10 s of polling and the script exits 1, but the background Chrome of the failed launch is not stopped (code, not tested). Two starts at the same time: the second Chrome exits with 21 and the first answers (section 6.1); the second shell also truncates `chrome.log`. A random port with `DevToolsActivePort` avoids the port clash, but the file can be stale (section 6.5).
- **Against:** the script omits `--use-mock-keychain`, `--password-store=basic` and `--disable-features=MacAppCodeSignClone`, which L1 sets. Whether that shows a keychain prompt is not tested.
- **Against:** one set of launch flags for all clients (design B).

### P4. Playwright MCP entries attach; base prompt rule

- **For:** `--cdp-endpoint` and `PLAYWRIGHT_MCP_CDP_ENDPOINT` exist (doc P), so 6 entries, or 1 environment variable that the server inherits, are enough. Inheritance through the harness is not tested. The entries are static JSON in the teammate files: `mcp_servers_config` copies them without a change (`crates/horch-core/src/harness/claude.rs:179`).
- **Against:** without `--isolated`, 2 attached workers share cookies, storage and pages (section 4). The rule "open a tab, close it" (`browser-rule.md:9-10`) does not give isolation. `--isolated` or `PLAYWRIGHT_MCP_ISOLATED` is needed (code, not run as a pair).
- **Against:** the rule is prose. `browser-rule.md:11` says not to use the MCP tools of the session, which is the opposite of P4: the two cannot both hold. A worker that calls `browser_close` did not end Chrome in my `connectOverCDP` test, but the MCP tool itself is not tested. If the address is dead, a worker has no browser, since the server does not fall back to its own launch (code: `coreBundle.js:76314` selects CDP first).
- **Against:** the `chrome-devtools` entries of 3 teammates are not covered. `--wsEndpoint` and `--browserUrl` exist (doc D1), and each session can use `isolatedContext`, but not by flag. A worker's view becomes headless.

### P5. `ui-prop-tester` CLI attaches with `--create-target` when the address is set

- **For:** the mechanism exists for `browser test-external` (`cli.rs:275-280`).
- **Against:** `browser test` and `fuzz` pass `None` for `remote_debugger` (`commands.rs:11`, `:23`); `shrink` takes its target from the trace header (`shrink.rs:88`). A silent attach changes isolation: cookies persist in the default context, downloads and the download folder clash as in P1 and Q2, and launch flags (`--disable-smooth-scrolling`, `--window-size`) do not apply. `--headless` and `--chrome` would be ignored. For `fuzz --parallelism`, all runs share that context.

### P6. Forbid 2 copies of a test command at the same time (briefing and ticket format)

- **For:** the cause of the doubling at 14:47 was exactly that loop, and the T-29 ticket asked for it ("run a second copy of the same command"). No code is needed.
- **Against:** it is prose, so it does not limit separate workers: N workers in `finish` still run N copies, and 1 copy still holds up to 32. The existing rule (`browser-rule.md:13`) has the same scope.

### P7. A guard that counts Chrome main processes of fleet workers and sends a NOTE

- **For:** the count is a read-only `ps`, as here. The watchdog and status code already exist (`taskledger_watch.rs`, `taskledger_wake.rs`). It sees L1 to L9, whichever launcher started them.
- **Against:** it detects, it does not prevent. A main process is told from a helper by the lack of `--type=` (as in my count). A PID tree alone misses a leaked Chrome, whose parent is PID 1 (Q5), so the guard must match the profile folder name. A shared Chrome of P3 has no worker parent either.

### Cross-proposal facts

- P1 and P6 cover only `browser_driver`. P2 covers checks. P3, P4 and P5 cover the MCP servers and the CLI. No proposal covers L6 to L9 or L10 to L13.
- P3 to P5 depend on one another: P4 and P5 need the address of P3.
- Open questions of the file: 1 Chrome for each machine or run (design B has facts for the machine). No test needs a headed browser (Q3). The MCP docs give headed as the default for both servers, so a headless shared Chrome changes what those workers see.

## Not tested

- The 21 processes of the ticket, and a kill of the Rust test binary itself.
- A headed second process on a busy profile, the Windows and Linux behavior, and `chrome-headless-shell` against the 46 tests (Chrome and the shell can render differently, and the shell has no `Browser.close` difference checked here).
- Playwright MCP and Chrome DevTools MCP as real servers with 2 clients. `--idle-timeout` for either.
- Virtual time, `bfcache` and real app pages in a shared Chrome. Memory of contexts with real app pages.
