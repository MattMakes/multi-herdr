## What changes

- Incidents are recorded in the authority root A, with a copy on C as evidence. `app_domain.halted` and `app_domain.unit_incident` read both. A C copy with no A record also stops.
- `spawn`, `brief` and `role-result` take the task transition lock before the roles lock. An auditor cannot start after a GATE 1 decision.
- `next` and `status`: a unit with a stopped upstream is `blocked`, and independent units go on. Status shows a halt even when a later record is broken.
- A clean role of a unit that replays an http seam waits for a published stand-in bundle. A sanitizer needs a passed scan. Each clean role checks `K/context.json` through authority. Clean roles on a unit and its direct upstream or dependent do not run at the same time (exit 14).
- 1 review selector (`app_roles.review_bound`) binds the reviewer to the spec and contract digests, its report and the unit tree. `current_pass` needs a current pass of each upstream, recursively.
- The pre-gate order in `next`: capabilities, web capture, curate for an empty list, graph, triage, auditor, then triage again or GATE 1.
- An observer plan must pass the runner check. A plan is consumed only by a `run.json` with an authority record and the same `plan_sha256`. The operator step shows the digest and the loopback ports.
- The report must be final and match the board. The staged export step uses the destination in O.
- The role log has a size limit, and own digests of an end line are in `A/ends/`.

## Why

The second review (V09) found that incident state, controller publications, reviews and upstream passes could be changed or misread during parallel roles, and that `next` could skip or repeat steps.

## Gotchas

- Overlapping roles on 1 side can still write into each other's sets when the owner lists the file (R09-F2). The fix needs per-role write roots in `horch spawn`.
- `app_report.py` must add `gate2.BLOCKED` to `STOPPED`, or `next` repeats the report step for a blocked unit.
