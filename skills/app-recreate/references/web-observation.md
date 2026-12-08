# Web observation

`recreate` drives 1 shared headless Chrome with its own client. Each worker
opens its own isolated browser context with 1 tab, and disposes only that
context. The controller or the operator runs these commands. Each `web`
command needs a task.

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
  methods and URLs.
- `recreate browser stop` stops the standalone Chrome that `recreate`
  started. It never stops the Chrome of `horch`.

Exit 0 done, 1 browser or protocol failure, 2 caller mistake.

## Endpoint

The order is: `--endpoint`, then `APP_RECREATE_CDP_ENDPOINT`, then
`horch browser endpoint`, then a standalone Chrome. The address must be
loopback. `APP_RECREATE_CHROME` names the Chrome program for the standalone
case.

## web

`ORIGIN` is `scheme://host[:port]`. Repeat `--allow-origin` for each one.
Traffic outside the list is counted as excluded, not recorded. Each command
takes `--secrets-file FILE` for secrets that you declare (a JSON list, or 1
per line).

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
allowlist is blocked, and the step fails with `origin_refused`. A map that the
page did not load is a `source_map` unknown.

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

- `recreate standin build --task C [--capture FILE]... [--scenario FILE]...
  [--secrets-file FILE]` infers an API and its create, read, update and delete
  state from redacted captures inside `C`. It writes `D/standin/bundle.json`
  (schema `standin-bundle`) only. A script, style, HTML or source map body, a
  redirect, a failed exchange and a path under `/__standin/` are excluded.
  Exit 0, 1 when a leak blocks the copy, 2.
- A sanitizer checks the draft bundle as the reserved unit `standin`.
- `recreate standin publish --task C [--secrets-file FILE]` copies the draft
  bundle to `K/standin/bundle.json`. `--secrets-file` has the same meaning as
  in `build`. It refuses when GATE 1 is not approved, or when no done
  sanitizer claim on unit `standin` holds the `draft_sha256` of the draft.
  Exit 0 published, 1 a leak finding, 2 a refusal. A refusal or a leak
  removes the earlier `K/standin/bundle.json` and its record in `A`.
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
  the bind on `127.0.0.1`. `--no-sandbox` runs it with only the scrubbed
  environment on a host with no usable sandbox.

A scenario from `--scenario` (a `scenario.json`) carries a check for each
step. Only a passed `assert` step with `request` and `status` has an HTTP
check. A step with no check is missing coverage, and the scenario is
`incomplete`. So a scenario with a `navigate`, `click`, `input` or `wait` step
is always `incomplete`. A scenario from `--capture` has no step checks. A
scenario with excluded exchanges or with no step is `incomplete`.

Each endpoint is `stateful`, `static-replay` or `unmodeled`. An unmodeled
endpoint answers 501. `POST /__standin/reset?scenario=ID` resets the state and
`GET /__standin/coverage` lists the endpoints. `verify` starts the server by
itself for a unit with an `http` test seam and replays the scenarios. See
[process](process.md).
