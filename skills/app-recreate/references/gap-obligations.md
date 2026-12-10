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
characters for each claim text. Each limit that is passed gives 1 unknown,
so the ledger stays open.

Not done: see the list at the end.
