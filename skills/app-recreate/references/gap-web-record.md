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

## Use

The operator runs the command, because only a person can work in the tab.
The controller sends the operator the exact command. No role runs it: a role
pane has no Chrome with a window, and the window needs a person.

1. Make a web task: `recreate acquire '<origin>' --web --allow-origin 'ORIGIN'`.
   Add the origin of each sign-in page: a page load outside the list is
   blocked.
2. Write the secrets file: each password, code or token that you will type.
3. Run the command. Chrome opens 1 new window. Work in it until the window
   ends. Do not close it: the command closes it.
4. Read the output. `status` `failed` names the phase and the error code in
   the record.

Example:

```sh
recreate web-record --task "$C" --allow-origin https://app.example \
  --url https://app.example/login --seconds 120 --secrets-file secrets.json
```

Output: `{"record": "runs/w-.../web-record.json", "capture":
"runs/w-.../capture.json", "status": "passed"}`.

Each later stage (`standin build --capture`, `gate1`, the handoff wall, the
fingerprint check) reads `capture.json` as a `web capture` record. The
analyst and the observer read `web-record.json` to know the window, the
phases and the unknowns.

## Phases

- `load`: the navigation to `--url`, with the DOM and storage evidence. A
  failed load cancels the window.
- `window`: the wait of `--seconds`. Then the DOM and storage of the page
  that the operator left. A page load outside the allowlist during the
  window fails it with `origin_refused`. Events that the client dropped fail
  it with `events_lost`.

After the window, the command takes 1 screenshot, reads the response bodies
and the script sources, and disposes the browser context.

## Limits

- `--seconds` is 1 to 1800. The schema holds the same bound.
- The client queues at most 100000 events during the window. More are
  counted as lost, and the record is `failed`.
- Response bodies are read after the window. Chrome can drop the body of an
  early request in a long window. That request then gets a `body` failure in
  the capture.
- Every limit of `web capture` applies: the capture budget, the row limit,
  the script limit and the artifact size.

## Not done

- The keys, clicks and pointer moves of the operator are not recorded. The
  page effects are the evidence, and a key log would hold the secrets. The
  record lists `operator_input` as an unknown.
- The window does not end early. An end key needs a second input channel
  that the command does not have. Ctrl-C stops the command and writes no
  capture; the rules for an interrupted `web` command then apply.
- A sign-in on an origin outside the allowlist is blocked. Opening the
  allowlist for the window would record traffic that the task did not allow.
- The headless check reads the product name of `Browser.getVersion` only. A
  Chrome that reports a headed product but shows no window passes it.
- The 2 records are written under 2 transitions. A stop between them leaves a
  capture with no `web-record.json`. The capture stays valid.
- `next`, `SKILL.md` and `references/process.md` do not offer the command yet.
  The integration task adds them.
