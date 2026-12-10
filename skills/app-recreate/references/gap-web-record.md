# Web record

## Design

`recreate web-record` opens 1 isolated tab of the operator's Chrome, loads 1
allowed URL, and then keeps the tab open for `--seconds` while the operator
works in the page: a sign-in, a form, a page that a scenario cannot script.
It records what `web capture` records, through `web_observe.observe_live`.

Inputs:

- `--task C`: a web task. Its `C/task.json` is read through
  `authority.check` and must hold `web.allowed_origins`.
- `--allow-origin ORIGIN` (repeat), each in `web.allowed_origins`.
- `--url URL` in an allowed origin.
- `--seconds N`: an integer, 1 to 1800.
- `--secrets-file FILE`: required. A sign-in sends what the operator types,
  so the operator declares it. An empty JSON list `[]` is valid.
- `--endpoint URL`, `--timeout S` (0 to 600 seconds, per browser step).

Records, both on C and both recorded with `authority.record`:

- `C/runs/<capture-id>/capture.json` (schema `web-capture`): the normal
  capture, written by `web_observe`. Each later stage reads it as it reads a
  `web capture` record.
- `C/runs/<capture-id>/web-record.json` (schema `web-record`): `record_id`
  (the capture id), `task_id`, `created`, `url`, `seconds`, `capture`,
  `capture_sha256`, `status` (`passed` or `failed`), `phases` (`load` and
  `window`, each with `status` and `error`), `teardown.disposed`,
  `coverage_unknowns` (a count), `unknowns` and `redaction`.

Exit codes: 0 passed, 1 a failed phase or a browser failure, 2 a caller
mistake (a bad argument, an origin outside the lists, a damaged secrets
file).

Checks, in order, before Chrome opens a tab: the arguments, the secrets
file, the task record, the origins. Then the browser must not be headless:
`Browser.getVersion` must name a product that does not start with
`HeadlessChrome`, else exit 1 with `chrome_headless`.

Limits: the window is at most 1800 seconds. Each limit of `web capture`
applies (capture budget, row limit, script limit, events queue).

Not done (summary; the full list is below):

- No record of the operator's input events.
- No early end of the window.
- No sign-in on an origin outside the allowlist.
