# Gate authority

A gate trusts a file only when `recreate` wrote it. A role that a gate judges
cannot write a record that the gate trusts. The controller cannot approve
GATE 1.

## The 5 roots

Each root is a folder under the state base, 1 per task.

| Root | Path | Mode | Who writes it |
| --- | --- | --- | --- |
| C | `<base>/contaminated/<task>` | 0700 | `recreate`, the auditor, the observer |
| D | `<base>/drafts/<task>` | 0700 | `recreate`, the analyst, the sanitizer |
| K | `<base>/clean/<task>` | 0700 | `recreate`, the writer, the reviewer |
| A | `<base>/authority/<task>` | 0700 | `recreate` only |
| O | `<base>/operator/<task>` | 0700 | `recreate gate1 --decision`, run by the operator |

No role sandbox opens A or O. Each role teammate has `denyRead`, a `Read`
deny and an `Edit` deny for both roots. The controller runs `recreate`, which
writes A. The controller has `denyWrite` and an `Edit` deny for O.

## Trusted files

A trusted file stays at its path in C or K. A holds 1 record for it, at
`A/digests/<C|K>/<path>.json`. The record holds the path, the SHA-256 of the
bytes that `recreate` wrote, and the time.

| File | Step that records it |
| --- | --- |
| `C/task.json` | `acquire`, `capabilities`, `triage`, `gate1` |
| `C/sweep/acquire.jsonl` | `acquire` |
| `C/inventory.json` | `acquire` |
| `C/fingerprints.json` | `acquire`, `web` (adds the scripts and map paths of a capture) |
| `C/asset-manifest.json` | `acquire` |
| `C/capabilities.json` | `capabilities`, `curate`, `graph` |
| `C/graph.json` | `graph` |
| `C/sweep/app-triage.json` | `triage` |
| `C/gate1-packet.json` | `triage` |
| `C/asset-slots.json` | `brief` or `spawn` of an analyst |
| `K/handoff/<unit>/spec.json` | `handoff` |
| `K/handoff/package.json` | `handoff` |
| `K/context.json` | `handoff` |
| `K/standin/bundle.json` | `standin publish` |
| `K/contract-record.json` | `contract` |
| `K/units/<unit>/fixes.json` | `verify` only |
| `C/units/<unit>/verify.json` | `verify` |

`K/contract.json` is a writer file. `K/contract-record.json` holds its
SHA-256, so a later change to the contract is refused.

These records are in A and have no copy in C, D or K:

- `A/roles.jsonl` and `A/roles.lock`: the role ledger.
- `A/snapshots/<id>.json`: the domain snapshot taken when a role starts.
- `A/handoff.lock`: the lock of `handoff`.
- `A/gate1.lock`: the lock of `triage` and `gate1 --decision`. Each one
  refuses while the other holds it.
- `A/capability-ids.json`: the map from each clean id to its capability id.
  `recreate` resolves `--unit` through it.
- `A/capabilities.lock`: the lock of `capabilities`, `curate` and `graph`.
- `A/scans/D/drafts/<unit>/<file>.json`: the passed scan of a draft.

The clean id of a capability is an HMAC of the capability id. Its key is
`<base>/authority/clean-id-secret`: 32 random bytes, mode 0600, made 1 time
for the state base. So every task of 1 state base gives a capability the same
clean id, and an export keeps the owners of earlier exports. A secret with
another mode or size is refused and is not replaced. A state base on another
machine has another secret. To keep the clean ids there, copy the file.

The GATE 1 decision is `O/gate1-decision.json`. It holds the SHA-256 of the
exact packet bytes that the operator judged.

## Functions

The functions are in `intakelib/recreate/authority.py`.

- `record(t, path, data)` writes `data` (bytes or JSON) to `path`, then
  writes its record in A. Both use the same bytes. `data` None deletes the
  file and its record. A path outside C, D and K is refused.
- `check(t, path)` returns the bytes of `path`. It raises `AuthorityRefused`
  when the record is missing, the file is missing or not a regular file, or
  the SHA-256 differs. The message names the file.
- `recorded(t)` lists every path that has a record.

Rules for a step:

1. A step reads a trusted file only through `check`.
2. Only the step that made or judged a file calls `record` for it.
3. A step never records a file that a role wrote after the step ran.

## When a role writes a trusted file

`role-result` compares every trusted file of the task with its record in A.
A difference, or a trusted file with no record, is a task incident at once.
The next gate also refuses the file.

## GATE 1

`recreate gate1 --decision` refuses when `HORCH_ROLE` or `HORCH_RECORD_ID`
is set. It prints the exact command for the operator:
`recreate gate1 --task <C> --decision <file>`. `recreate gate1 --check` runs
in any pane.

The approval is valid only while these conditions are true:

- `C/gate1-packet.json` has the SHA-256 that the decision holds.
- `C/capabilities.json` has the SHA-256 that the packet holds in
  `capability_list.sha256`.
- `C/sweep/audit.jsonl` has the SHA-256 that the packet holds in
  `audit.sha256`. `gate1 --decision` refuses a changed log, and
  `gate1 --check` refuses a log that changed after the decision.

A stop decision in O closes GATE 1, whatever `C/task.json` says. `triage`
refuses when O holds a decision.

## The stand-in bundle

`standin build` writes the draft `D/standin/bundle.json` only. A sanitizer
checks it as the reserved unit `standin`. `standin publish` copies it to
`K/standin/bundle.json` and records it in A. It refuses when GATE 1 is not
approved, or when no done sanitizer claim on `standin` holds the
`draft_sha256` of the draft. A refusal or a leak removes the earlier
`K/standin/bundle.json` and its record in A. `handoff` and `standin publish`
are the only 2 commands that write to K from C or D.

## Known limits

- A role sandbox opens the side root of every task, not 1 task folder. The
  teammate file is static and cannot name the task. A role can write C, D or
  K of another task. That task then gets an incident at its next
  `role-result`. The fix needs a change to `horch spawn`.
- The controller sandbox allows writes to the whole state base, so a Bash
  command of the controller can write A. The persona tells the controller to
  write the state base only through `recreate`. No check finds a controller
  that changes a file and its record together. The controller cannot write O.
- The controller can read the quarantine with Bash. See
  [threat model](threat-model.md).
- No check finds who starts `intake-observer`. A teammate with an empty
  `spawn_only` list can start it. Only the roster keeps it out of the offered
  list.
- `standin test` refuses on a host with no usable OS sandbox, unless the
  caller passes `--no-sandbox`.
