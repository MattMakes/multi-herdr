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
| O | `<base>/operator/<task>` | 0700 | `recreate gate1 --task <C> --decision <file>`, run by the operator |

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
| `C/sweep/acquire.jsonl`, `C/inventory.json`, `C/asset-manifest.json` | `acquire` |
| `C/fingerprints.json` | `acquire`, `web`, `web-import`, `web-record`, `web-listeners` (add the scripts and map paths of a capture), `unbundle` (adds the range of each module file) |
| `C/runs/<capture-id>/capture.json` | `web capture`, `web scenario`, `web har`, `web bundle`, `web-import`, `web-record`, `web-listeners` |
| `C/runs/<scenario-id>/scenario.json` | `web scenario` |
| `C/runs/<run-id>/run.json` | `observe-run` |
| `C/capabilities.json` | `capabilities`, `curate`, `graph` |
| `C/graph.json` | `graph` |
| `C/sweep/app-triage.json`, `C/gate1-packet.json` | `triage` |
| `C/asset-slots.json` | `brief` or `spawn` of an analyst |
| `K/handoff/<unit>/spec.json`, `K/handoff/package.json`, `K/context.json` | `handoff` |
| `K/standin/bundle.json` | `standin publish` |
| `K/contract-record.json` | `contract` |
| `K/units/<unit>/fixes.json` | `verify` only |
| `C/units/<unit>/verify.json` | `verify` |
| `C/report.json`, `C/report.md` | `report` |
| `K/export-stage/export-manifest.json` | `export` |
| `C/unpack.json` | `unpack` |
| `C/apk.json` | `apk` |
| `C/apple-bundle.json` | `apple-bundle` |
| `C/electron.json` | `electron` |
| `C/dotnet.json` | `dotnet` |
| `C/binary.json` | `binary` |
| `C/flow.json` | `flow` |
| `C/app-graph.json` | `app-graph` |
| `C/trace.json`, `C/trace-edits.json` | `trace` |
| `C/routes.json`, `C/route-edits.json` | `routes` |
| `C/contracts.json`, `C/contracts-edits.json` | `contracts` |
| `C/endpoints.json` | `endpoints` |
| `C/unbundle/<bundle-id>/unbundle.json` | `unbundle` |
| `C/compare-bundle.json` | `compare-bundle` |
| `C/compare-versions.json` | `compare-versions` |
| `C/runtime-reconcile.json` | `runtime-reconcile` |
| `C/runs/<capture-id>/web-import.json` | `web-import` |
| `C/runs/<capture-id>/web-record.json` | `web-record` |
| `C/runs/<capture-id>/listeners.json` | `web-listeners` |
| `C/observe-compare/<left>.<right>.json` | `observe-compare` |
| `C/scenario-compare/<reference-id>_<candidate-id>.json` | `scenario-compare` |
| `C/standin/probe.json` | `standin-probe` |
| `C/evidence.json` | `evidence` |
| `C/obligations.json` | `obligations` |
| `C/unknowns.json` | `unknowns` |
| `C/readiness.json` | `readiness` |

Only the operator writes O. A file in O needs no record:

- `O/gate1-decision.json`: `recreate gate1 --task <C> --decision <file>`
  writes it.
- `O/public-names.json`: `{"public_names": [...]}`, at most 500 names. A
  `public_contract` name passes the leakage scan only when this list holds
  the exact name. A damaged file fails every scan.
- `O/toolchains.json`: the folders that GATE 2 can read for a toolchain. See
  [process](process.md).
- `O/draft-approvals.json`: in plain mode, the SHA-256 of each draft that
  `handoff` can move. See [process](process.md).

`K/contract.json` is a writer file. `K/contract-record.json` holds its
SHA-256, so a later change to the contract is refused.

These records are in A and have no copy in C, D or K:

- `A/roles.jsonl` and `A/roles.lock`: the role ledger.
- `A/snapshots/<id>.json`: the domain snapshot taken when a role starts.
- `A/handoff.lock`: the lock of `handoff`.
- `A/capability-ids.json`: the map from each clean id to its capability id.
  `recreate` resolves `--unit` through it.
- `A/capabilities.lock`: the transition lock.
- `A/scans/D/drafts/<unit>/<file>.json`: the passed scan of a draft.
- `A/incidents/task/` and `A/incidents/units/<unit>/`: the domain incidents.
  Only these records halt the task or stop a unit. The copies under C are for
  the reader and stop nothing.
- The state of the last `standin build` and the digest of its declared
  secrets.

## Transitions

- `state.transition(t)` waits for this lock. A step holds it from its first
  read to its last write, and takes it before a unit lock such as `roles.lock`.
- `authority.trusted(t, path)` returns `body`, `doc` and `sha256` of the bytes
  that it checked with A. A file in O needs no record. Never read the path again.

The clean id of a capability is an HMAC of the capability id. Its key is
`<base>/authority/clean-id-secret`: 32 random bytes, mode 0600, made 1 time
for the state base. So every task of 1 state base gives a capability the same
clean id, and an export keeps the owners of earlier exports. A secret with
another mode or size is refused and is not replaced. A state base on another
machine has another secret. To keep the clean ids there, copy the file.

## Functions

The functions are in `intakelib/recreate/authority.py`.

- `authority.record(t, path, data)` writes `data` (bytes or JSON) to `path`
  with its record in A. Both use the same bytes. `data` None deletes the file
  and its record. A path outside C, D and K is refused. A body over 256 MiB is
  refused before any write.
- A record is written in 3 steps: the A entry with the key `previous`, the
  file, the A entry without `previous`. While `previous` is present, a gate
  refuses the file and names the step to run again. Only a writer that reads
  the file before it writes it again accepts the previous digest
  (`retry=True`: `capabilities`, `curate` and `graph` for
  `C/capabilities.json`, and `web` for `C/fingerprints.json`).
- `authority.check(t, path, retry=False)` returns the bytes of `path`. It
  raises `AuthorityRefused` when the record is missing or holds `previous`,
  the file is missing or not a regular file, or the SHA-256 differs. The
  message names the file.
- `authority.trusted(t, path, retry=False)` also refuses a file that is not 1
  JSON object with unique keys.
- `authority.recorded(t)` lists every path that has a record.

Rules for a step:

1. A step reads a trusted file only through `check` or `trusted`.
2. Only the step that made or judged a file calls `record` for it.
3. A step never records a file that a role wrote after the step ran.

## When a role writes a trusted file

`role-result` compares every trusted file of the task with its record in A.
A difference, or a trusted file with no record, is a task incident at once.
The next gate also refuses the file.

## GATE 1

`recreate gate1 --task <C> --decision <file>` refuses when `HORCH_ROLE` or
`HORCH_RECORD_ID` is set. It then prints that exact command for the operator.
`recreate gate1 --task <C> --check` runs in any pane.

An approval in `O/gate1-decision.json` is valid while these files keep the
SHA-256 that it binds:

- `C/gate1-packet.json`: `packet_sha256`, copied from the output of `triage`.
- `C/graph.json`: `graph_sha256`. The graph must match the list.
- `C/capabilities.json`, `C/sweep/audit.jsonl`: the digests in the packet.

A stop in O closes GATE 1, whatever `C/task.json` says. A stop needs no fresh
packet. After a build role starts, `gate1` records only a stop. `triage`
refuses when O holds a decision.

## Known limits

- A role sandbox opens the side root of every task, not 1 task folder. The
  teammate file is static and cannot name the task. So a role can write C, D
  or K of another task. The fix needs per-task write roots in `horch spawn`.
  Detection of such a write is partial:
  - A file with a record in A: the next gate or `role-result` of that task
    finds the changed digest and refuses the file.
  - A file with no record in A: `role-result` of that task compares the
    snapshots of its own role only. It finds the write only when the write
    falls between the start and the end of a role of that task.
  - A write before any role of that task starts is in both snapshots. No
    check finds it.
- The controller sandbox allows writes to the whole state base, so a Bash
  command of the controller can write A. The persona tells the controller to
  write the state base only through `recreate`. No check finds a controller
  that changes a file and its record together. The controller cannot write O.

[Threat model](threat-model.md) lists the other known limits.
