# Behavior evidence

## Design

`recreate evidence --task C [--json]` checks the basis and the evidence of
each behavior, and writes `C/evidence.json` (schema `evidence`) with its
record in A. It runs at any time after `acquire`. It takes
`state.transition(t)` and no unit lock. It never writes D or K.

Inputs:

- `C/capabilities.json`, read with `authority.check`. A capability can have
  `behavior_evidence`: 1 entry for 1 behavior, keyed by the exact text of the
  behavior.
- Each `D/drafts/<unit>/spec.json`, at most 1 MiB. A draft can have
  `provenance.behaviors`: 1 entry for 1 `behavior_id`.
- The records that an evidence id names, each read with `authority.check`.

An entry has `basis` (`observed`, `derived`, `inferred`, `unknown`),
`evidence` (0 to 64 ids) and an optional `confidence` (`high`, `medium`,
`low`). The 4 forms of an evidence id:

| Id | Exists when |
| --- | --- |
| `capture:w-<16 hex>` | `C/runs/<id>/capture.json` exists |
| `capture:w-<16 hex>#<seq>` | the capture also has a row with that `seq` |
| `scenario:<id>`, `run:<id>` | `C/runs/<id>/scenario.json` or `run.json` exists |
| `file:<path>` | `C/inventory.json` lists the path |

Rules:

- `observed` needs 1 found capture, scenario or run id.
- `derived` needs 1 found id of any form.
- `inferred` and `unknown` can cite 0 ids.
- A behavior with no entry has the basis `unlabeled`.

The record holds `sources` (the digest of each input), `behaviors` (each
behavior with its basis, confidence and the status of each id: `found`,
`missing` or `unchecked`), `no_evidence` (each behavior that cites 0 ids),
`problems`, `counts` by basis and `ids` by status.

Problems: `missing-id`, `malformed-id`, `unchecked-id`, `dangling` (an entry
names no behavior), `repeated` (2 entries for 1 behavior), `too-many-ids`,
`observed-without-observation`, `derived-without-evidence`,
`unreadable-draft`.

Exit 0 with no problem, 1 with a problem (the record is written), 2 refused:
no task, no capability list, a trusted input that changed after its record,
or more than 500 drafts or 20000 behaviors.

Limits: a draft is read up to 1 MiB, a record that a row id or a `file:` id
needs is parsed up to 64 MiB (over it, the id is `unchecked`), each JSON input
passes `app_scan.require_shallow`.

Not done: the command does not check that the evidence supports the text of
the behavior. See "Not done" at the end.
