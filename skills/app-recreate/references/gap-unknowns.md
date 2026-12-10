# Residual unknowns: `recreate unknowns`

## Design

The command keeps each residual unknown of a task as a record with
revisions. A record closes only with a trusted evidence file.

Inputs, each read under `state.transition(t)`:

- `C/task.json` and `C/capabilities.json`, through `authority.trusted`
  (`retry=False`).
- `C/unknowns.json`, the ledger, through `authority.check`. No file and no
  record means an empty ledger.
- The spec of each unit: `D/drafts/<unit>/spec.json` (a plain read, at most
  1 MB) and `K/handoff/<unit>/spec.json` (through `authority.trusted`).
- An evidence file: `C/runs/<id>/run.json`, `capture.json`,
  `scenario.json`, or `C/units/<unit>/verify.json`, through
  `authority.trusted`.

The record: `C/unknowns.json`, schema `unknowns.schema.json`, recorded with
`authority.record`. It is contaminated-side data and never crosses the wall.

- `records[]`: `unknown_id` (`unk-0001`), `capability_id` (null for a
  task-wide unknown), `status` (`open` or `resolved`), `revisions[]`,
  `seen[]`.
- A revision: `revision`, `at`, `by` (a role), `action` (`add`, `revise`,
  `resolve`), `text`, `note`, `evidence` (null, or `id` and `sha256`).
- `seen[]`: each place where the text of the record was found (`capabilities`,
  `draft` or `handoff`) and the SHA-256 of that file at that time.

Rules:

1. `add` refuses a text that an open record of the same capability holds
   already. The same text for another capability is a new record.
2. `revise` and `resolve` refuse a resolved record.
3. `resolve` needs `--evidence <kind>:<id>`. The file must have its authority
   record and the same SHA-256. `verify:<unit>` must be the unit of the
   record when the record concerns a capability.
4. Each write and `audit` adds the places where the record text is found now.
   A place stays in `seen` for ever.
5. `audit` reports an unknown line with no record of the same capability
   (`unrecorded`), an open record that the latest spec of its unit or the
   capability list no longer holds (`disappeared`), and a draft that does not
   parse (`unreadable`). The latest spec is the handoff spec, else the draft.
6. Text matches after case folding and whitespace collapse.

Exit codes: 0 done; 1 `audit` found at least 1 problem; 2 refused (a caller
mistake, a missing or changed trusted file, a damaged ledger, a limit).

Limits: a text or a note at most 4000 characters, 1 line, no control
character; at most 1000 records; at most 50 revisions in a record; a ledger
at most 4 MiB; an evidence id at most 128 characters after the kind.

Not done: see the end of this file.

## Use

The controller runs each action. A role does not run `recreate`: it reports an
unknown in its result, and the controller records it with `--by <role>`.

| Action | Command |
| --- | --- |
| Record | `recreate unknowns add --task C --text "<line>" --by <role> [--capability ID \| --unit UNIT] [--note "<line>"]` |
| Revise | `recreate unknowns revise --task C --id unk-NNNN --text "<line>" --by <role> [--note "<line>"]` |
| Close | `recreate unknowns resolve --task C --id unk-NNNN --evidence <kind>:<id> --by <role> [--note "<line>"]` |
| Read | `recreate unknowns list --task C [--status open\|resolved\|all] [--capability ID \| --unit UNIT]` |
| Check | `recreate unknowns audit --task C` |

`add`, `revise` and `resolve` print the record. `list` prints `{"records"}`.
`audit` prints `{"unrecorded", "disappeared", "unreadable"}`. Each prints 1
summary line on stderr.

Run `audit` after `capabilities`, `curate` and `graph`, after each analyst
result and after each `handoff`. A spec revision that `audit` did not see
cannot be compared later.

## Example

```text
recreate unknowns add --task C --text "The retry delay of a failed checkout is not known" --by analyst --capability cart
recreate unknowns audit --task C                         # exit 0, the draft holds the line
recreate unknowns audit --task C                         # after handoff: exit 1, disappeared unk-0001 place spec
recreate unknowns resolve --task C --id unk-0001 --evidence run:checkout-retry --by auditor --note "the run shows 2 s"
recreate unknowns audit --task C                         # exit 0
```

## Not done

- No `reopen`. A resolved record stays closed; a new `add` makes a new record.
  Reason: the ticket asks only for close with evidence.
- No move of a record to another capability. Reason: a changed concern is a new
  unknown, so `add` covers it.
- The evidence must exist and be trusted, but the command does not judge that
  it answers the unknown. Reason: that is a semantic check, for the auditor.
- A run, capture or scenario is not checked against the unit of the record.
  Only `verify:<unit>` is. Reason: those records name no capability.
- `audit` does not check again the evidence of a resolved record. Reason: not
  in the scope of the gap.
- `audit` sees only the current draft and handoff spec. A draft that an
  analyst rewrote 2 times between 2 audits leaves no trace of the first text.
  Reason: drafts have no history; run `audit` after each analyst result.
- `recreate next`, `SKILL.md` and `references/process.md` do not name the
  command yet. Reason: other files; the integration task adds the lines.
