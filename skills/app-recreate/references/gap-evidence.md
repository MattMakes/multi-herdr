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
- Each `D/drafts/<unit>/spec.json`, at most 1,000,000 bytes. A draft can have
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

Problems: `missing-id`, `unchecked-id`, `dangling` (an entry
names no behavior), `repeated` (2 entries for 1 behavior), `too-many-ids`,
`observed-without-observation`, `derived-without-evidence`,
`unreadable-draft`.

Exit 0 with no problem, 1 with a problem (the record is written), 2 refused:
no task, no capability list, a trusted input that changed after its record,
or more than 500 drafts or 20000 behaviors.

Limits: a draft is read up to 1,000,000 bytes, a record that a row id or a `file:` id
needs is parsed up to 64 MiB (over it, the id is `unchecked`), each JSON input
passes `app_scan.require_shallow`.

Not done: the command does not check that the evidence supports the text of
the behavior. See "Not done" at the end.

## The wall

Evidence ids, paths and behavior texts are contaminated data. In a draft
they stay in `provenance`, which `handoff` removes before the spec crosses to
K. The basis and the confidence stay there too, so the clean side gets no
label. A `basis`, `evidence` or `confidence` key inside a behavior object fails
the `app-unit-spec` schema, and `handoff` rejects the draft. The tests
`EvidenceWallTest` prove both.

## Use

- The analyst adds 1 entry to `provenance.behaviors` of its draft for each
  behavior: `observed` for a behavior seen in a capture, a scenario or a run;
  `derived` for a rule read from a listed source file; `inferred` for a
  conclusion with no direct evidence; `unknown` when the analyst could not
  decide. It then runs `recreate evidence --task C` and corrects each
  problem.
- The sanitizer reads `C/evidence.json`: it refuses to approve a draft whose
  unit has a problem, or whose `observed` behaviors cite no observation.
- The operator reads `counts` before GATE 1 and before `handoff`: a high
  `unlabeled` or `inferred` count means that the specs hold guesses.

Example. The draft of unit `u-0123456789ab` has:

```json
"provenance": {"unit_id": "u-0123456789ab", "behaviors": [
  {"behavior_id": "b1", "basis": "observed", "confidence": "high",
   "evidence": ["capture:w-00aa11bb22cc33dd#4", "run:r-notes-1"]},
  {"behavior_id": "b2", "basis": "inferred", "evidence": []}]}
```

`recreate evidence --task C` prints the counts (`observed` 1, `inferred` 1),
lists `b2` in `no_evidence`, and exits 0 when the capture has a row with
`seq` 4 and the run record exists.

## Not done

- No step writes `behavior_evidence` into `C/capabilities.json`. Only
  `recreate` writes that file, and the `curate` op `rules` does not carry the
  field yet. The schema and the command accept it now.
- The questions of a spec are not marked answered, partly answered or
  unresolved. The spec has no question list; `unknowns` is free text.
- No search boundary is recorded: the command cannot know where an analyst
  looked.
- The command checks that each cited record exists and is trusted. It does not
  check that the record supports the behavior. That needs a reader.
- `recreate next` does not offer the command, and `SKILL.md` does not name it.
  An integration task adds both.
- The clean side gets no basis label. A label is safe text, but this keeps
  every evidence field on 1 side of the wall.
