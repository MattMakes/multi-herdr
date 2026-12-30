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

## Use

The controller or the operator runs the command on a web task, after
`recreate acquire '<origin>' --web --allow-origin 'ORIGIN'`. Use it to scope a
unit: it names the scripts, and through a source map the original files and
functions, behind 1 visible control.

```
recreate web-listeners --task C --allow-origin https://shop.example \
  --url https://shop.example/cart --selector '#checkout' --click
```

The output names the record and the capture, and counts the listeners and
the functions. An analyst reads the record on C. Each `location` with
`stored` true points to `C/runs/<capture-id>/scripts/<sha256>.js`. Each
`original` names a file and a line of the original source.

## Not done

- Listeners of the ancestors of the element, and delegated listeners on
  `document` or `window`: the protocol lists them only for the node it gets.
  Run the command again with a selector for the ancestor.
- Proof that a function ran because of the click: a timer or a socket message
  in the action window also counts. The baseline take right before the click
  keeps the window short. A longer `--settle-ms` catches more async work and
  more noise.
- The function of a listener: the protocol gives its location only. The record
  names no handler and keeps no function text.
- A function name or a location in a script outside the origin allowlist: the
  observer does not admit such a script, so the record counts it only.
- A source map that the page did not load: the observer never fetches a map
  by itself, so that location is `unavailable`. Import the bundle with
  `recreate web bundle` to read the code with its maps.
- Clicks with a real pointer, hover, focus and keys: the tab refuses the
  `Input` domain, so the click is `element.click()` in the page, as in a
  scenario `click` step.
- More than 1 action or 1 page: a scenario of steps before the probe is not
  supported. Use `recreate web scenario` for the steps and this command for
  the last page.
- Block coverage: the command counts calls per function, not per branch.
