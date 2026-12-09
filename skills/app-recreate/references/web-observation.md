# Web observation

`recreate` drives 1 shared headless Chrome with its own client. Each worker
opens its own isolated browser context with 1 tab, and disposes only that
context. The controller or the operator runs these commands. Each `web`
command except `web sourcemap` needs a task.

`web capture` and `web scenario` work only on a web task, which
`recreate acquire <origin> --web --allow-origin ORIGIN` makes. Each
`--allow-origin` and each `navigate` URL must be in `web.allowed_origins` of
that task. A task from source has no such list, so both commands refuse it.
`web har` and `web bundle` work on both task kinds.

## browser

- `recreate browser probe [--endpoint URL] [--timeout S]` prints the endpoint
  source and the Chrome version.
- `recreate browser session-check --allow-origin ORIGIN --url URL
  [--endpoint URL] [--timeout S]` loads 1 allowed URL and prints the request
  methods and URLs. It exits 2 with `origin_refused` when the page tried to
  load a document outside the allowlist.
- `recreate browser stop` stops the standalone Chrome that `recreate`
  started. It never stops the Chrome of `horch`.

Exit 0 done, 1 browser or protocol failure, 2 caller mistake. A timeout is
above 0 and at most 3600 seconds.

## Endpoint

The order is: `--endpoint`, then `APP_RECREATE_CDP_ENDPOINT`, then
`horch browser endpoint`, then a standalone Chrome. The address must be
loopback. `APP_RECREATE_CHROME` names the Chrome program for the standalone
case. It must resolve to an installed Google Chrome, see
[threat model](threat-model.md).

Error codes of the browser: `chrome_refused` (not a trusted Chrome, or a
`horch` Chrome with popup blocking off or with no pid), `chrome_identity`
(`ps` cannot read a live Chrome), `chrome_state` (the state folder or file is
shared or a link) and `page_escaped` (an extra page opened in the context of
the tab). `page_escaped` fails the tab.

## web

`ORIGIN` is `scheme://host[:port]`. Repeat `--allow-origin` for each one.
Traffic outside the list is counted as excluded, not recorded. `web capture`,
`web scenario`, `web har` and `web bundle` take `--secrets-file FILE` for
secrets that you declare (a JSON list, or 1 per line). `web sourcemap` takes
no task and no secrets file.

- `recreate web capture --task C --allow-origin ORIGIN --url URL
  [--storage-seed FILE] [--endpoint URL] [--timeout S]` records what 1 page
  does: navigations, DOM, console, HTTP, WebSocket, screenshots and scripts.
- `recreate web scenario --task C --allow-origin ORIGIN --scenario FILE
  [--endpoint URL] [--timeout S]` runs steps and records evidence per step.
- `recreate web har --task C --har FILE --allow-origin ORIGIN` imports a
  saved HAR file without Chrome.
- `recreate web bundle --task C --bundle DIR` imports a folder of JavaScript
  bundles and source maps.
- `recreate web sourcemap --map FILE [--generated FILE]` decodes 1 version 3
  source map and prints its sources.

A capture goes to `C/runs/<capture-id>/capture.json` (schema `web-capture`),
redacted. It stays on the contaminated side. The output counts the
`coverage_unknowns`: routes and entry points that no step reached. The capture
has a size budget. Each omission is counted. A page load outside the
allowlist is blocked, and the step fails with `origin_refused`. A refusal
after the last step adds a failure with `what` `origin`. A map that the page
did not load is a `source_map` unknown. A redirect gives a `redirect` unknown.
A request with no end gets the failure `loading`. An invalid screenshot fails
the run. A skipped script or a map error makes the fingerprint coverage
incomplete, and an incomplete coverage refuses the handoff.

Exit 0 done, 1 a failed step or a browser failure, 2 caller mistake.

## Scenario file

A JSON object with `name`, `steps` (1 to 200) and an optional `storage_seed`
(`{"local": {}, "session": {}}`). Each step has an `action`, and can set
`screenshot` to `true`:

| `action` | Keys |
| --- | --- |
| `navigate` | `url`, in an allowed origin |
| `click` | `selector` |
| `input` | `selector`, `value` |
| `wait` | `selector` or `ms` (at most 10000); `timeout_ms` |
| `assert` | `selector`, `request` or `storage`; `text`, `status` |

A failed `navigate`, `click`, `input` or `wait` step cancels the later steps.
A failed `assert` does not. The record goes to
`C/runs/<scenario-id>/scenario.json` (schema `scenario`).

## standin

A stand-in backend answers a web unit's tests from recorded traffic, with no
network.

- `recreate standin build --task C (--capture FILE | --scenario FILE)...
  [--secrets-file FILE]` infers an API and its create, read, update and delete
  state from redacted captures inside `C`. It needs 1 or more `--capture` or
  `--scenario` inputs. `next` lists the command with every input. At its
  start it removes `D/standin/bundle.json`, `K/standin/bundle.json` and its
  record in `A`. With no leak, it writes `D/standin/bundle.json` (schema
  `standin-bundle`). With a leak, it writes no draft: the rejected bytes stay
  in `C/standin/rejected-bundle.json`. A script, style, HTML or source map
  body, a body that is not JSON, form data or empty, a redirect, a failed
  exchange, a 2xx answer with no body (not 204 or 205) and a path under
  `/__standin/` are excluded. Exit 0, 1 when a leak blocks the draft, 2.
- A sanitizer checks the draft bundle as the reserved unit `standin`.
- `recreate standin publish --task C [--secrets-file FILE]` copies the draft
  bundle to `K/standin/bundle.json`. It refuses when GATE 1 is not approved,
  when the last build did not end `built`, when `--secrets-file` is not the
  file of that build, or when no done sanitizer claim on unit `standin` holds
  the `draft_sha256` of the draft. Exit 0 published, 1 a leak finding, 2 a
  refusal. A refusal or a leak removes the earlier `K/standin/bundle.json` and
  its record in `A`.
- `recreate standin serve --bundle FILE` serves on `127.0.0.1` at a free port
  until stopped. It prints the URL.
- `recreate standin replay --bundle FILE [--scenario ID]...` replays the
  recorded scenarios. Each is `passed`, `failed` or `incomplete`. Exit 0 only
  when each one passed, 1 else, 2.
- `recreate standin test --bundle FILE [--timeout S] [--no-sandbox] --
  COMMAND...` serves on `127.0.0.1` at a free port, runs 1 test command with
  `RECREATE_STANDIN_URL` set, then stops the server. It reads only the bundle,
  so a writer or a reviewer runs it with `K/standin/bundle.json`. It exits
  with the exit code of the test command, 124 after `--timeout` (default 300
  seconds), and 2 for a bad bundle, a command that does not exist or a host
  with no usable sandbox. The command gets a scrubbed environment. On macOS,
  `recreate` wraps it in Seatbelt. Inside a sandboxed pane, where Seatbelt
  does not nest, the sandbox of the pane holds it, and that sandbox can refuse
  the bind on `127.0.0.1`. On Linux, `standin test` has no sandbox, so it
  exits 2. `--no-sandbox` runs it with only the scrubbed environment on a
  host with no usable sandbox. GATE 2 runs each test command again in its own
  sandbox.

Each scenario of the bundle has 3 fields:

- `units`: the clean ids of the units that it proves. `build` sets it from
  the `name` of a `scenario.json` when that name is a capability id. A
  `--capture` input gives `[]`.
- `capture`: the loss counts (`dropped`, `lost`, `failures`) of its capture.
- `checks`: 1 row for each step, with the state `checked`, `excluded` or
  `missing` and a reason.

A passed `assert` step with `request` and `status` is `checked`. A
`navigate`, `click`, `input` or `wait` step is `excluded` (`browser-action`).
A step whose exchange the wall removed is `excluded` (`source-body` or
`unclassified-body`). Each other step without a check is `missing`. A
scenario is `passed` only with 0 missing steps, no gap and 1 or more checked
steps. The gaps are `no-scenario-record`, `capture-dropped`, `capture-lost`,
`capture-failures` and `no-checked-step`. A scenario from `--capture` always
has the gap `no-scenario-record`, so it never passes. Its exchanges still
model the backend.

Each endpoint is `stateful`, `static-replay` or `unmodeled`. An unmodeled
endpoint answers 501. `POST /__standin/reset?scenario=ID` resets the state and
`GET /__standin/coverage` lists the endpoints. `verify` starts the server by
itself for a unit with an `http` test seam without `"replay": "none"`. It
replays only the scenarios whose `units` names the unit. See
[process](process.md).
