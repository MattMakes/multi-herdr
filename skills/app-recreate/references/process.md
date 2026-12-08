# Process and CLI reference

`recreate` is `python3 -I <skill folder>/scripts/recreate.py`. A command
prints JSON on stdout and lines for humans on stderr. `--task` takes the
contaminated folder `C` that `acquire` prints as `task_dir`. A caller mistake
exits 2.

## The 6 stages

1. Acquire and inventory: `acquire`, `capabilities`, `curate`, `graph`.
2. GATE 1: `triage`, then the operator's decision with `gate1`.
3. Cross the wall: analyst, `scan`, sanitizer, `handoff`.
4. Build: the shared contract (`contract`), then writers and reviewers in
   dependency wave order.
5. GATE 2, per unit: `verify` and the fix loop, then `report`.
6. Export and evolve: `export`, `compare`.

## Acquire and inventory

### acquire

`recreate acquire <source> [--ref R] [--base DIR] [--max-total-bytes N]
[--max-files N] [--max-file-bytes N] [--max-depth N] [--max-read-bytes N]`

Exit 0 done, 1 internal error, 2, 3 refused (`ACQ-01` unsafe archive entry,
`ACQ-04` cap).

### capabilities

`recreate capabilities --task C [--max-read-bytes N] [--json]` writes
`C/capabilities.json` (schema `capability-list`). Each capability is a
feature with a kind: `feature`, `entry`, `support`, `tooling` or `docs`.
stdout is a summary. `--json` prints the whole list. Exit 0, 1 or 2.

### curate

`recreate curate --task C --edits FILE [--json]` corrects the capability list
before the GATE 1 decision. The edits file (schema `capability-edits`) holds
`schema_version` 1, an `author` and `edits`. Each edit has an `op` and a
`capability_id`, and can have `by` and `reason`:

| `op` | More keys |
| --- | --- |
| `merge` | `from`: the capability ids to take in |
| `split` | `parts`: `[{"capability_id", "files", "kind"?, "title"?, "summary"?}]` |
| `rename` | `to`: the new id |
| `drop` | none |
| `set` | 1 or more of `kind`, `title`, `summary` |

Run `graph` again after it. When a GATE 1 packet exists, run `triage` again
too. A task with a decision is closed to edits. Exit 0, 1 or 2.

### graph

`recreate graph --task C [--json]` writes `C/graph.json` (schema
`import-graph`) and sets `depends_on` and `wave` of each capability. It
reports dependency cycles. stdout is a summary. `--json` prints the whole
graph. Run it before `triage`. Exit 0, 1 or 2.

## GATE 1

### triage

`recreate triage --task C` runs the application security sweep and writes
`C/gate1-packet.json` and `C/sweep/app-triage.json`. Exit 0 means GATE 1
waits for the operator. Exit 4 is an abort: a malicious finding, or a
quarantine that changed after acquire. `triage` refuses when
`O/gate1-decision.json` holds a decision: a task is not triaged again. The
packet has a coverage section.

When `C/sweep/audit.jsonl` exists, `triage` reads it. Each auditor line goes
to `audit.entries` of the packet with its file, line and file role. A raise
takes the file, line and role of the scanner finding that it names. A
malicious auditor finding is an abort. A malformed line stops `triage` with
exit 2, names the line and writes no packet: a line that is not JSON, an
unknown kind or key, a bad value, a raise of an unknown finding or a raise
that lowers a severity. `audit.sha256` is the digest of the log that the
packet holds. When the log changes after `triage`, `next` lists `triage`
again in place of `gate1`.

A finding that the sweep cannot decide, such as a data flow with an unknown
end, is in the packet's `acknowledge` list. The operator must name it in the
decision.

### gate1

`recreate gate1 --task C --decision FILE` records the operator's decision in
`O/gate1-decision.json` (see [gate authority](authority.md)). It refuses in a
fleet pane. `recreate gate1 --task C --check` exits 0 only when
GATE 1 is approved. Exit 0 approved, 4 stopped (`proceed` false), 2 refused.

The decision file is a JSON object (schema `gate1-decision`):

| Key | Rule |
| --- | --- |
| `proceed` | required, `true` or `false` |
| `capabilities` | `{"<capability_id>": "build" \| "later" \| "never"}`, every capability once, at least 1 `build` |
| `destination_path` | absolute, not in a multi-herdr checkout or the state base |
| `target_language` | optional; the default is the primary language of the source |
| `dependency_policy` | `stdlib-only`, `approved-list` or `any-vetted` |
| `allowed_dependencies` | required for `approved-list`, not allowed for `stdlib-only` |
| `acknowledged_findings` | every finding id in the packet's `acknowledge` list |

With `proceed` false, only `proceed` is needed. A stop decision in `O`
closes GATE 1, whatever `C/task.json` says.

`gate1 --decision` also refuses:

- when `C/sweep/audit.jsonl` differs from `audit.sha256` of the packet. Run
  `triage` again;
- a `build` capability that depends on a `later` or `never` capability;
- a capability with a reserved id, `scaffold` or `standin`.

`gate1 --check` refuses when the audit log changed after the decision.
`triage` and `gate1 --decision` take the lock `A/gate1.lock`. Each one
refuses while the other holds it.

## Roles

A role is 1 worker for 1 unit or 1 observation run. Its **brief** names the
paths it reads and writes. Its **status file** is its result.

### spawn and brief

`recreate spawn <role> --task C [--unit U] [--run-id ID] [--fix]` writes the
brief, records the files of the task and starts the teammate `intake-<role>`.
It runs in fleet mode only. `recreate brief` takes the same arguments and
only writes the brief.

| Role | Arguments | Needs |
| --- | --- | --- |
| `observer` | `--run-id ID` | an acquired task |
| `auditor` | none | an acquired task; run it after `triage` |
| `analyst`, `sanitizer` | `--unit U` | GATE 1 approved, U marked `build` |
| `writer` (contract) | none | a handed-off unit |
| `writer` (unit) | `--unit U`, `--fix` for a fix run | U handed off, contract recorded |
| `reviewer` | `--unit U` | U handed off, contract recorded |

`ID` and `U` are lower case letters, digits and `-`. `U` is a unit id that
`recreate status` lists with its title: the clean id of a capability, or
`scaffold`. A capability id is refused. `--fix` needs a non-empty
`K/units/<U>/fixes.json`.

Exit 0, 2, 9 the clean brief would leak, 10 not in fleet mode (`spawn`), 11
`horch spawn` failed, 14 a role is active on the same scope.

### role-result

`recreate role-result <status file>` checks the status file, the unit report
and the files that changed while the role ran. It closes the role. Run it for
each DONE line. Until then the scope stays busy.

Exit 0, 2, 12 a bad result. A change outside the role's write paths is a
**domain incident**. It is recorded under `C`, and the unit or the whole task
stops.

### status and next

`recreate status --task C` prints the GATE 1 state, each unit with its state
and wave, the active roles and `next`. `recreate next --task C` prints only
`next`: each entry has an `actor` (`controller` or `operator`), a `step` and
an `argv`. `next` is empty when a task incident halted the run. Exit 0 or 2.

`next` lists operator entries first, then the other entries in wave order.
After the reviewer of a unit passes, `next` lists `verify --unit U` for the
operator. A `verify.json` is current until a reviewer of the unit starts
after it, or a file of the unit or of `K/out/` changes. By the record:

| Unit state | Next step |
| --- | --- |
| `reviewed` (no current record) | `verify` (operator) |
| `unverified` | `verify` (operator) |
| `needs-fix` | `spawn-writer-fix`: `spawn writer --unit U --fix`; a plain writer when `K/units/<U>/fixes.json` is empty |
| `passed` | none |
| `failed`, `blocked` | none; the record wins over every other stage |

After a fix writer, `next` lists a fresh reviewer, then `verify` again. A
review round count starts again after each writer. `verify` sets the limit of
3 fix iterations. When each unit is `passed`, `failed` or `blocked`, `next`
lists `report`. It lists `report` again when a `verify.json` is newer than
`C/report.json`. Then, when a unit passed, it lists `export`. When the export
is staged, it lists `export --dest D` for the operator.

## Cross the wall and build

### scan

`recreate scan --task C <file>...` runs the leakage scan on files in `D` or
`K`. Exit 0 clean, 1 a leak, 2. `next` lists it for each draft before the
sanitizer of that draft starts.

### handoff

`recreate handoff --task C <draft>...` moves sanitizer-approved specs from
`D/drafts/<unit>/` to `K/handoff/<unit>/spec.json` without `provenance` and
`review`. It writes `K/handoff/package.json` (with SHA-256 digests),
`K/context.json` and `C/asset-slots.json`. It needs an approved GATE 1. A
draft that leaks is copied to `D/quarantine-cr/` with an incident record.
Exit 0, 1 when a draft is rejected, 2.

### contract

`recreate contract --task C` checks `K/contract.json` against the schema, the
handed-off units, the asset slots and the leakage scan. On success it writes
`K/contract-record.json`. Exit 0, 1 invalid, 2.

## GATE 2

### verify

`recreate verify --task C [--unit U]... [--timeout S] [--config FILE]` and the
limit flags of `copied-check`. Without `--unit` it checks every handed-off
unit. It writes `C/units/<U>/verify.json` (schema `unit-verify`) with 6
checks:

| Check | What passes |
| --- | --- |
| `handoff-integrity` | the handed-off spec did not change |
| `domain-snapshot` | no domain incident is open |
| `reviewer-coverage` | `review.json` gives `pass` for each behavior and scenario |
| `security-resweep` | the clean files have no threat and no high or critical finding |
| `copied-text` | no copied text, and each file is text that it can read |
| `sandbox-execution` | each test command of `review.json` passes in an OS sandbox |

`--timeout` is 1 to 3600 seconds per command, default 300. A test command
starts in `K/units/<U>/out/` with no network, no `C` or `D`, and a temporary
`HOME`. For a unit with an `http` test seam, `verify` serves
`K/standin/bundle.json` and sets `RECREATE_STANDIN_URL`.

Unit status: `passed`, `needs-fix` (a fix list is in
`K/units/<U>/fixes.json`), `failed` (after 3 fix iterations, or a check that
no fix can repair), `blocked` (a unit it depends on failed) or `unverified`
(no OS sandbox ran the tests). `failed` and `blocked` stay.

Exit 0 all passed, 5 a unit is `needs-fix`, `failed` or `blocked`, 13 the
only problem is `unverified`, 2.

macOS does not nest sandboxes. In a sandboxed pane, `verify` gives
`unverified`. Send the command to the operator.

### The fix loop

For a `needs-fix` unit: the writer command that `next` lists (`spawn writer
--unit U --fix`, or `spawn writer --unit U` when the fix list is empty),
`role-result`, `spawn reviewer --unit U`, `role-result`, then `verify` again.
`next` lists each of these steps.

### report

`recreate report --task C` writes `C/report.json` (schema `app-report`) and
`C/report.md`: the outcome of each capability, the reasons, the finding
counts and the coverage unknowns. `final` is true when each `build` unit is
`passed`, `failed` or `blocked`. Exit 0 or 2.

### copied-check

`recreate copied-check --task C --unit U [--config FILE]
[--code-similarity F] [--prose-similarity F] [--min-tokens N] [--line-run N]
[--data-run N]` runs the copied-text check alone, on `K/units/<U>/out/`
against `C/quarantine/src`. `verify` also runs it.

The 4 layers:

- n-gram overlap (6 words of prose, 8 words, 12 code tokens);
- identifier-normalized similarity (limits 0.30 code and 0.20 prose, for
  files of 50 tokens or more);
- runs of identical lines (limit 5);
- runs of copied data values (limit 6).

A fail writes `K/units/<U>/fixes.json` (schema `unit-fixes`), with clean-side
files and lines only. A pass removes that file. Exit 0 pass, 3 fail, 2.

## Other commands

`observe-run` and `redact`: see [threat model](threat-model.md). `browser`,
`web` and `standin`: see [web observation](web-observation.md). `export` and
`compare`: see [export and compare](export-and-compare.md).
