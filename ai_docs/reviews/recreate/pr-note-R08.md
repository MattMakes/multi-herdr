## What changes

- Handoff writes each file through folder descriptors opened with `O_NOFOLLOW` from the state base, so a folder link into the clean side is not followed.
- In fleet mode, handoff accepts a draft only when the last sanitizer run of the unit ended `done`, no run of the unit still runs, and the draft sha256 equals `draft_sha256` of that end line.
- Handoff checks GATE 1 under the handoff lock and again before it publishes. It builds the unit plan from `units.nodes` of `C/graph.json` and refuses a graph of another capability list.
- Handoff stages every unit and checks the context first. It writes the package last.
- The scanner blocks credential values that are not whole redaction markers, source paths with Unicode or spaces, keys of generic JSON, entity-encoded fences, unsupported JSON numbers and surrogates, and incomplete fingerprint coverage. It reads web source paths from `C/fingerprints.json`.
- `recreate scan` records each draft scan in the authority root. `recreate next` gives a `scan` step after the analyst, and the sanitizer step only after every draft file has a current passed scan.
- The contract record holds the handoff generation. `contract_state` is `recorded` only for the current generation. The contract language and dependencies follow the GATE 1 decision.
- Unit spec coverage ids are unique and resolved. A test seam has the optional field `replay`.

## Why

The review of the leakage wall found ways for source text, credentials or a changed draft to reach the clean side, and ways for a stale contract or decision to pass a gate.

## Gotchas

- `app_handoff` and `app_roles` import each other. Each use is inside a function.
- Plain mode keeps the `review` field of the spec as the sanitizer approval, because the operator runs handoff there.
