# Seeded faults

Each fault changes 1 condition or 1 constant in an area file. The suite `node --test tests/skills/ddd/rgr/steps-code/*.test.mjs` runs with the fault, then `git checkout -- <file>` restores the file.
"First run" names the result before the test was made stricter. Every fault now fails at least 1 test.

| id | file | function | change | failing test | first run |
|---|---|---|---|---|---|
| F1 | check.mjs | main | `!stat \|\| !stat.isDirectory()` to `!stat` | code check: dir-is-file | passed: added `dir-is-file` |
| F2 | check.mjs | main | `!truthy(code) \|\| !isDict(code)` to `!truthy(code)` | code check: code-not-dict | failed |
| F3 | check.mjs | main | drop `!(a.strict && rep.warnings.length)` from `ok` | code check: strict-warn-only | failed |
| F4 | check.mjs | main | drop `ok &&` from the `.prefill` removal | code check: prefill-kept-on-fail | failed |
| F5 | check.mjs | main (`checkMd`) | design size limit `200` to `100` | code check: design-short | passed: added `design-short` |
| F6 | check.mjs | main | `aggs.length` to `aggs.length > 1` for a non-aggregate pattern | code check: pattern-aggregates | failed |
| F7 | check.mjs | main | consumer delivery `=== "at-least-once"` to `!== "sync"` | code check: consumer-exactly-once | passed: added `consumer-exactly-once` |
| F8 | check.mjs | main | Slice 1 body window `600` to `6` | code check: plan-slice-body-core | failed |
| F9 | _py.mjs | parseArgs | prefix match `=== 1` to `>= 1` | parseArgs refuses an ambiguous prefix | failed |
| F10 | _py.mjs | parseArgs | a value may not be `--` | parseArgs takes -- as a value | failed |
| F11 | _py.mjs | parseArgs | `--` does not set `onlyPositional` | parseArgs treats every argument after -- as positional | failed |
| F12 | _py.mjs | parseArgs | positional default only when a positional is given | parseArgs gives the defaults for no arguments | failed |
| F13 | prefill.mjs | buildBriefs (`resolveVia`) | `a === b` to `a !== b` for the deployable transport | code prefill: skeleton-rich (and 16 more) | failed |
| F14 | prefill.mjs | buildBriefs | skip `query` messages in place of `response` | code prefill: skeleton-rich (and 16 more) | failed |
| F15 | prefill.mjs | buildBriefs | drop `intersects(emits, ownEvs)` from the candidate test | code prefill: emits-only-candidate | passed: added `emits-only-candidate` |
| F16 | prefill.mjs | buildBriefs | keep external producers in `event_edges.in` | code prefill: skeleton-rich (and 14 more) | failed |
| F17 | prefill.mjs | buildSkeleton | dropped collection `aggregate_candidates` to `aggregates` | code prefill: skeleton-all-transaction-scripts | failed |
| F18 | prefill.mjs | buildSkeleton | idempotency test only for `at-least-once`, not for a missing delivery | code prefill: skeleton-edge-sources | passed: added `menu-published` to `edgeSources` |
| F19 | prefill.mjs | buildSkeleton | multi-deployable `> 1` to `> 2` | code prefill: skeleton (and 30 more) | failed |
| F20 | prefill.mjs | buildSkeleton (`ask`) | delete the loop that skips a taken question id | code prefill: skeleton-taken-question-id | passed: added `skeleton-taken-question-id` |
| F21 | prefill.mjs | main | unknown-context error without `--context` | code prefill: no-contexts | passed: added `no-contexts` |
| F22 | prefill.mjs | main | `--print` only without `--context` | code prefill: context-print | failed |
| F23 | prefill.mjs | main | require only `discover`, not `decompose` | code prefill: missing-discover | failed |
| F24 | prefill.mjs | main | delete the `mkdirSync` of the `--out` folder | code prefill: out | failed |
| F25 | prefill.mjs | buildSkeleton (`servesGrpcCommands`, after the refactor) | gRPC via `"grpc"` to `"grpc2"` | code prefill: skeleton-loose-design | failed (case added after the refactor, snapshot generated from the code at ed41b6de2) |
