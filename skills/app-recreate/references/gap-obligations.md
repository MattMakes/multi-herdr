# Obligations

`recreate obligations --task C [--json]` derives the required claims of the
internal app from the evidence on C. It writes the obligations ledger, which
says for each claim if 1 unit owns it and if a current GATE 2 pass proves it.

## Design

Inputs, each read through `authority.check` with `retry=False`:

- `C/capabilities.json` (required): the behaviors and acceptance criteria of
  each capability whose decision is not `later` or `never`, and its unknowns.
- Each recorded `C/runs/w-<16 hex>/capture.json`: the HTTP exchanges.
- Each recorded `C/runs/w-<16 hex>/scenario.json`: the `assert` steps.
- Each recorded `C/runs/r-<16 hex>/run.json`: the exit code of each run.
- After a handoff: `K/handoff/package.json`, each handed-off spec,
  `C/units/<unit>/verify.json` and the GATE 1 decision.
- Claims, untrusted: `D/drafts/<unit>/claims.json`, written by the analyst.

A file in `C/runs/` that has no record in A is not evidence and is not read.

The record is `C/obligations.json` (schema `obligations`), recorded in A. It
holds `obligations`, `unknowns`, `uncovered`, `problems`, the `inputs` with
their SHA-256, a `summary` and `complete`. Each obligation has an id
(`o-` and 16 hex digits of the SHA-256 of its kind and key), a `kind`, a
`claim`, its `evidence`, the `observed` values, the `capabilities` that name
its evidence, a `status` and `problems`. Status:

| Status | Rule |
| --- | --- |
| `contradicted` | 2 runs of the same evidence key disagree |
| `duplicate` | a capability repeats the text of an earlier capability; `duplicate_of` names it |
| `open` | no unit claims it, or more than 1 unit claims it |
| `owned` | 1 unit claims it with test ids of its handed-off spec |
| `closed` | `owned`, and the unit has a current GATE 2 pass |

`owner` holds `unit`, `tests`, `spec_sha256`, `claims_sha256` and
`verifier_sha256` (the digest of `C/units/<unit>/verify.json`, or null).
`complete` is true only when each obligation is `closed`, and the record has
no unknown and no problem.

Exit codes: 0 the ledger is complete, 3 the ledger is open, 2 refused (a
changed or unrecorded input, no capability list, a changed package), 1 the
record fails its own schema.

Limits: 1000 evidence records, 64 MiB for each evidence record, 256 KiB for
a claims file, 5000 obligations, 50 evidence rows for each obligation, 500 unknowns, 400
characters for each claim text. A record over its limit, and each count
over its limit, gives an unknown. A claims file over its limit gives a
problem. So the ledger stays open.

Not done: see the list at the end.

## How the evidence gives obligations

| Kind | Source | Key | Observed |
| --- | --- | --- | --- |
| `http` | each exchange of a capture whose origin is in the capture `origins` | method, origin and path (no query), status | `status <n>` |
| `assert` | each `assert` step of a scenario | scenario name, target, inputs | `passed` or `failed` |
| `run` | each observed run with status `exited` | argv, workdir | `exit <n>` |
| `behavior` | each behavior and acceptance criterion of a capability | capability id, text in lower case with 1 space | `authored` |

The same key in 2 records gives 1 obligation with 2 evidence rows. These give
an unknown and no obligation: an exchange with no complete response, a
cancelled assert step, a scenario with no assert step, an assert that failed
in each run, a run that did not exit, a capability unknown, a record that is
not JSON, nests too deep, fails its schema or names another task. A record
that changed after its authority entry refuses the command.

## Claims

The analyst of a unit writes `D/drafts/<unit>/claims.json` next to the
draft spec. Only the analyst and the sanitizer can write D, so a writer or a
reviewer cannot claim an obligation.

```json
{"schema_version": 1, "unit": "u-0ca100000001",
 "claims": [{"obligation_id": "o-3f0a9c1d2b4e5f60", "tests": ["b1", "checkout-flow"]}]}
```

`tests` are `behavior_id` and `scenario_id` values of the handed-off spec of
the unit. A claim counts only when each test id is in that spec, the spec has
the digest of its package entry, and only 1 unit claims the obligation. The
obligation is `closed` when the unit has a current GATE 2 pass (the test of
`recreate next`). GATE 2 runs each behavior and scenario id of the spec, so a
pass proves each claimed test id.

## Use

The controller runs `recreate obligations --task C` after `capabilities` and
after each new capture, scenario or run. The analyst reads
`C/obligations.json`, writes behaviors for the `uncovered` obligations and
claims them. The controller runs it again after each `verify`. Exit 0 means
each obligation is closed.

Example: a capture with `GET /api/items` 200 and a capability with 1
behavior give 2 open obligations and exit 3. The analyst of unit `u-1` claims
both with behavior `b1`. After handoff they are `owned`. After `verify`
passes unit `u-1`, they are `closed`, and the command exits 0.

## Not done

- The command does not check that a claimed test proves the claim. The
  reviewer judges the meaning; the command checks only ids and digests.
- Exchanges of 1 route with different statuses are not a contradiction. The
  capture does not record the state that gave each status.
- The query string of a URL is not part of the key. One route gives 1
  obligation for each status.
- An assert that failed in each run gives no "must not" obligation. A failed
  assert does not say what the outside app showed.
- Steps other than `assert`, console lines, DOM snapshots, storage and
  WebSocket frames give no obligation. They have no stated expectation.
- An obligation is not matched to another of a different kind, so an `http`
  and an `assert` obligation of 1 request are 2 obligations.
- A record over the size limit is not checked against its authority entry,
  because it is not read.
- The command does not offer itself in `recreate next` and writes no gate
  decision. GATE 2 does not read the ledger.
