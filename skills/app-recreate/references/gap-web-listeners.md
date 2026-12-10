# Web listeners

`recreate web-listeners` maps 1 visible control of a web app to the code
behind it. It loads 1 page in the operator's Chrome, lists the event
listeners of 1 element with their script location, and can click that
element and list the functions that ran.

## Design

- Inputs: `--task C`, `--allow-origin ORIGIN` (repeat), `--url URL`,
  `--selector SEL`, optional `--click`, `--settle-ms N`, `--secrets-file F`,
  `--endpoint URL`, `--timeout S`. The task must be a web task: each origin
  and the URL must be in `web.allowed_origins` of `C/task.json`, which the
  command reads through its record in A.
- 1 session, 1 isolated tab, the same client and observer as
  `recreate web capture`. The session records a normal capture:
  `C/runs/<capture-id>/capture.json` and `C/fingerprints.json`. Script bodies
  are stored only by that capture, so the wall has their fingerprints.
- Listeners: `DOMDebugger.getEventListeners` on the first element that
  matches the selector. Only the listeners of that element, not of its
  ancestors.
- Action (`--click`): `Profiler.startPreciseCoverage` with call counts, a
  baseline `Profiler.takePreciseCoverage`, the click as a scenario `click`
  step, a wait of `--settle-ms`, a 2nd take. Each function with a call count
  above 0 in the 2nd take ran in the action window.
- Location: script URL, line and column (both count from 0, as the protocol
  does), the SHA-256 of the script body, and `stored`: true when the capture
  holds that body. A function location comes from its start offset, counted
  in UTF-16 units. A map that the page loaded, or an inline `data:` map,
  resolves the location to its original source, line, column and name.
- Record: `C/runs/<capture-id>/listeners.json`, schema `web-listeners`,
  redacted, with a record in A. Fields: `listeners_id`, `task_id`,
  `created`, `capture`, `url`, `selector`, `status`, `error`, `element`,
  `listeners`, `action`, `omitted`, `teardown`, `redaction`.
- Exit codes: 0 `status` `passed`. 1 a failed step, a missing element, a
  browser failure, a refused task file. 2 a caller mistake: a bad selector, a
  URL outside the allowlist, a bad option.
- Limits: selector 1 to 2048 characters. `--settle-ms` 0 to 10000 (default
  250). At most 500 listener rows and 2000 function rows: each extra row is
  counted in `omitted`. Function names are cut at 200 characters. A map over
  the source map limit of `sourcemap.py` is `error`. The record is at most
  64 MiB.
- Unknowns are explicit: `element` `unknown` when the browser failed,
  `action.functions` null when the profiler failed, `sha256` null when the
  script body was not readable, `map` `unknown`, `unavailable` or `error`.
- A script outside the origin allowlist is not admitted: a listener row keeps
  its event type, with location state `not_admitted` and no URL. A function
  of such a script is not listed and is counted as `not_admitted`.
