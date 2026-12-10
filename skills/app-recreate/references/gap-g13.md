# Gap G-13: request steps, saved values, accessibility capture, validation before the run

## Design

`recreate web scenario` gets 3 new step kinds and a full check of the
scenario file before Chrome starts. It adds no command.

Inputs: the scenario file of `--scenario` (1 MiB at most, `app_scan.require_shallow`),
and the present flags. Secrets come only from `--secrets-file`.

New step kinds:

- `request`: `url` (required), `method` (`GET`, `HEAD`, `POST`, `PUT`,
  `PATCH`, `DELETE`; default `GET`), `headers` (at most 32 string values),
  `body` (at most 65536 characters; not on `GET` or `HEAD`), `status`
  (100 to 599). The page sends the request with `fetch` and the cookies of
  its origin. The observer records the exchange in the capture, as for each
  request of the page. The response text, at most 64 KiB, is kept in memory
  for a later `save`.
- `save`: `name` (1 letter or `_`, then up to 63 letters, digits or `_`) and
  exactly 1 of `json` (an RFC 6901 pointer into the response of the last
  `request` step) or `selector` (the trimmed text of the element). The value
  must be a string or a number, 1 to 2048 characters.
- `a11y`: no field. It records the accessibility tree of the page.

`{{name}}` in a string field of a later step is replaced by the saved value.
In `url` the value is percent-encoded. In other fields it is inserted as it
is. `name`, `json`, `method` and `action` take no reference.

Validation before any browser action. Each problem is named, 1 for each step
at most, plus each order problem: a reference to a name that no earlier
`save` step sets, a `request` step with no earlier `navigate` step, and a
`save` step with `json` and no earlier `request` step. Then each `navigate` and
`request` URL, with each reference replaced by `x`, must be in the
allowlist and in `web.allowed_origins` of the task. A reference in the origin
part of a URL therefore fails.

Records:

- `C/runs/<scenario-id>/scenario.json` (schema `scenario`): new actions in
  `steps[].action`, new keys in `steps[].inputs` (`method`, `headers`,
  `body`, `name`, `json`), and the optional `steps[].evidence.a11y`
  (`path`, `sha256`, `nodes`, `truncated`). `inputs` keeps each `{{name}}`
  as written. A saved value is never written to the record.
- `C/runs/<scenario-id>/a11y/<step-index>.json`: `{"url", "nodes": [{"id",
  "parent", "role", "name"}], "truncated"}`. Names are redacted and cut to
  200 characters. At most 5000 nodes, at depth 64 at most. Ignored nodes are
  left out.
- Each a11y file and then `scenario.json` are recorded with `authority.record`
  under 1 `state.transition`.

Failure codes of a step: `request_failed` (the page could not send it or got
no response), `status_mismatch`, `save_failed`, `value_missing`,
`origin_refused` (a value moved a URL outside the allowlist), `a11y_failed`.
A failed `request` or `save` step cancels the later steps. A failed `a11y`
step does not.

Exit codes stay: 0 passed, 1 a failed step or a browser failure, 2 a caller
mistake (`scenario_invalid`, `origin_refused` before the run).

Not done: see the end of this file.
