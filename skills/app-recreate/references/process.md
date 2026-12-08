# Process and CLI reference

`recreate` is `python3 -I <skill folder>/scripts/recreate.py`. A command
prints JSON on stdout and lines for humans on stderr. `--task` takes the
contaminated folder `C` that `acquire` prints as `task_dir`. A caller mistake
exits 2.

## The steps in order

`recreate next` gives this order. **(operator)** marks a step that the
operator runs in an own terminal.

| Order | Step | Actor |
| --- | --- | --- |
| 1 | `acquire` | controller |
| 2 | `capabilities` (`curate` can follow) | controller |
| 3 | `graph` | controller |
| 4 | auditor (`spawn auditor`) | controller |
| 5 | `triage` | controller |
| 6 | `gate1 --decision` | **(operator)** |
| 7 | for each unit: analyst, `scan`, sanitizer, `handoff` | controller |
| 8 | contract writer, then `contract` | controller |
| 9 | unit `scaffold`: writer, reviewer | controller |
| 10 | unit `scaffold`: `verify` | **(operator)** |
| 11 | for each unit in dependency order: writer, reviewer | controller |
| 12 | for each of these units: `verify` | **(operator)** |
| 13 | `report` | controller |
| 14 | `export` | controller |
| 15 | `export --dest`, only when step 14 exits 3 | **(operator)** |

An observer plan adds 1 step at any time after `acquire`: `observe-run`
**(operator)**. `next` does not list `acquire`, an observer, a `web` command,
a `standin` command or `compare`.

## Acquire and inventory

### acquire

`recreate acquire <source> [--ref R] [--base DIR] [--max-total-bytes N]
[--max-files N] [--max-file-bytes N] [--max-depth N] [--max-read-bytes N]
[--web] [--allow-origin ORIGIN]...`

Exit 0 done, 1 internal error, 2, 3 refused (`ACQ-01` unsafe archive entry,
`ACQ-04` cap).

With `--web`, the source is a live web origin with no source code. The origin
must be in the `--allow-origin` list. The task has `web.origin` and
`web.allowed_origins` in `C/task.json`, an empty inventory and an empty
capability list with a global unknown. `--ref` applies to a git URL only.

### capabilities

`recreate capabilities --task C [--max-read-bytes N] [--json]` writes
`C/capabilities.json` (schema `capability-list`). Each capability is a
feature with a kind: `feature`, `entry`, `support`, `tooling` or `docs`.
Each has a `clean_id` (`u-` and 12 hex digits), which is its unit id. The ids
`scaffold` and `standin` are reserved. Each generated capability has the
unknown "The behavior rules are not authored" until the `curate` op `rules`
writes them.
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
| `rules` | `behaviors` (Given, when, then) and `acceptance_criteria` |
| `add` | `kind`, `title`, `summary`, `captures`: capture ids (`w-` and 16 hex) |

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
`O/gate1-decision.json` holds a decision: a task is not triaged again.

The packet has a `coverage` section: `complete`, `unread`, `submodules`,
`skipped`, `unscanned` and the task-wide `unknowns`. When `complete` is
false, `triage` prints "the assessment is incomplete". The `malicious` total
counts the scanner findings and the malicious auditor findings.

When `C/sweep/audit.jsonl` exists, `triage` reads it. Each auditor line goes
to `audit.entries` of the packet with its file, line and file role. A raise
takes the file, line and role of the scanner finding that it names. A
malicious auditor finding is an abort. A malformed line stops `triage` with
exit 2, names the line and writes no packet: a line that is not JSON, an
unknown kind, a repeated or unknown key, a bad value, a raise of an unknown
finding or a raise that lowers a severity. The log must be a regular file in
a plain `C/sweep` folder. `audit.sha256` is the digest of the log that the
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
| `destination_path` | absolute, not in any multi-herdr checkout or the state base |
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
- a capability with a reserved id, `scaffold` or `standin`;
- an approval while an auditor role runs. A stop stays possible.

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
| `auditor` | none | an acquired task; `next` lists it before `triage` |
| `analyst` | `--unit U` | GATE 1 approved, U marked `build` |
| `sanitizer` | `--unit U` | the same; `U` can also be `standin` |
| `writer` (contract) | none | a handed-off unit |
| `writer` (unit) | `--unit U`, `--fix` for a fix run | U handed off, contract recorded, each upstream unit passed GATE 2 |
| `reviewer` | `--unit U` | the same as the writer of the unit |

`ID` and `U` are lower case letters, digits and `-`. `U` is a unit id that
`recreate status` lists with its title: the clean id of a capability, or
`scaffold`. The id `standin` is for the sanitizer only. A capability id is
refused. `--fix` needs a non-empty `K/units/<U>/fixes.json`. A task incident,
or an incident of the unit, refuses the role. A changed audit log refuses
every role after GATE 1.

Exit 0, 2, 9 the clean brief would leak, 10 not in fleet mode (`spawn`), 11
`horch spawn` failed, 14 a role is active on the same scope.

### role-result

`recreate role-result <status file>` checks the status file, the unit report
and the files that changed while the role ran. It closes the role. Run it for
each DONE line. Until then the scope stays busy.

Exit 0, 2, 12 a bad result. A change outside the role's write paths is a
**domain incident**. It is recorded under `C`, and the unit or the whole task
stops. When a pane ended with no result, `status` lists the `close` command
of that role. Run it to free the scope.

### status and next

`recreate status --task C` prints the GATE 1 state, each unit with its state
and wave, the active roles and `next`. `recreate next --task C` prints only
`next`: each entry has an `actor` (`controller` or `operator`), a `step` and
an `argv`. `next` is empty when a task incident halted the run. Exit 0 or 2.

`next` lists operator entries first, then the other entries in wave order.
After the reviewer of a unit passes, `next` lists `verify --unit U` for the
operator. A `verify.json` is current until a file of the unit or of `K/out/`
changes, or until a newer review, handoff, contract record, stand-in bundle
or upstream record exists. A unit with a failed upstream unit is `blocked`.
3 failed reviews make a unit `failed`. An incident gives the state
`incident`. By the record:

| Unit state | Next step |
| --- | --- |
| `reviewed` (no current record) | `verify` (operator) |
| `unverified` | `verify` (operator) |
| `needs-fix` | `spawn-writer-fix`: `spawn writer --unit U --fix`; a plain writer when `K/units/<U>/fixes.json` is empty |
| `passed` | none |
| `failed`, `blocked` | none; the record wins over every other stage |

After a fix writer, `next` lists a fresh reviewer, then `verify` again. A
review round count starts again after each writer. `verify` sets the limit of
3 fix iterations. When each unit is `passed`, `failed`, `blocked` or
`incident`, `next` lists `report`. It lists `report` again when a `verify.json` is newer than
`C/report.json`. Then, when a unit passed, it lists `export`. When the export
is staged, it lists `export --dest D` for the operator.

## Cross the wall and build

### scan

`recreate scan --task C <file>...` runs the leakage scan on files in `D` or
`K`. Exit 0 clean, 1 a leak, 2. `next` lists it for each draft before the
sanitizer of that draft starts. A pass on a draft is recorded in `A`.

### handoff

`recreate handoff --task C <draft>...` moves sanitizer-approved specs from
`D/drafts/<unit>/` to `K/handoff/<unit>/spec.json` without `provenance` and
`review`. It writes `K/handoff/package.json` (with SHA-256 digests),
`K/context.json` and `C/asset-slots.json`. It needs an approved GATE 1 and a
`review.status` of `approved`. In fleet mode, the last analyst or sanitizer
run of the unit must be a done sanitizer that ended on the bytes of the
draft. `unit_id` and `capability_id` of the spec are the clean id, and
`depends_on` equals the plan from `C/graph.json`. The scan refuses a task
whose fingerprint coverage is not complete. A draft that leaks is copied to
`D/quarantine-cr/` with an incident record.
Exit 0, 1 when a draft is rejected, 2.

### contract

`recreate contract --task C` checks `K/contract.json` against the schema, the
handed-off units, the asset slots, the GATE 1 target language and dependency
policy and the leakage scan. On success it writes `K/contract-record.json`
for this handoff. A later `handoff` makes the contract unrecorded again.
Exit 0, 1 invalid, 2.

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
| `reviewer-coverage` | `review.json` is the report of the last done reviewer, of these files; `verdicts` has `pass` for each behavior and scenario, and `scenarios` has `pass` for each scenario |
| `security-resweep` | the clean files have no threat and no high or critical finding |
| `copied-text` | no copied text, and each file is text that it can read |
| `sandbox-execution` | each test command of `review.json` passes in an OS sandbox and runs more than 0 tests |

No test command runs when `handoff-integrity`, `domain-snapshot` or
`security-resweep` failed. A program in a test command is a name on `PATH`, or
a path in the clean files or a system folder.

`--timeout` is 1 to 3600 seconds per command, default 300. A test command
starts in `K/units/<U>/out/`, on a read-only copy of the files, with no
network, no `C` or `D`, and a temporary `HOME`.

For a unit with an `http` test seam that does not say `"replay": "none"`,
`verify` serves `K/standin/bundle.json`, sets `RECREATE_STANDIN_URL` and
replays each scenario of the bundle. The record names each scenario with its
status and its missing steps. A scenario with a step that the replay cannot
check is `incomplete`. `incomplete` is not a pass, and the report shows the
missing steps.

A unit other than `scaffold` waits until `scaffold` has a `passed` or
`unverified` record of the current `K/out/`. Its row then says `waiting`, and
`verify` writes no record. An internal failure on 1 unit gives the row
`error`, also with no record.

Unit status: `passed`, `needs-fix` (a fix list is in
`K/units/<U>/fixes.json`), `failed` (after 3 fix iterations, or a check that
no fix can repair), `blocked` (a unit it depends on failed) or `unverified`
(a check could not run in full, for example with no OS sandbox). `failed` and
`blocked` stay.

Exit 0 all passed, 5 a unit is `needs-fix`, `failed`, `blocked`, `waiting` or
`error`, 13 the only problem is `unverified`, 2.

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
counts and the coverage unknowns. The key `scaffold` holds the scaffold row.
A `build` outcome is `passed`, `failed`, `blocked`, `incident`, `needs-fix`,
`unverified`, `pending` or `error`. `final` is true when each `build` unit and
the scaffold are `passed`, `failed`, `blocked` or `incident`. Exit 0 or 2.

### copied-check

`recreate copied-check --task C --unit U [--config FILE]
[--code-similarity F] [--prose-similarity F] [--min-tokens N] [--line-run N]
[--data-run N]` runs the copied-text check alone, on `K/units/<U>/out/`, or on
`K/out/` for unit `scaffold`. It uses the references of GATE 2: the outside
source, the captured web scripts and the handed-off specs. It writes no file.
It prints `status`, `unchecked`, `references`, `fixes` and `notes`. `verify`
also runs the check, and only `verify` writes `K/units/<U>/fixes.json`.

The 4 layers:

- n-gram overlap (6 words of prose, 8 words, 12 code tokens);
- identifier-normalized similarity (limits 0.30 code and 0.20 prose, for
  files of 50 tokens or more);
- runs of identical lines (limit 5);
- runs of copied data values (limit 6).

A fix entry (schema `unit-fixes`) names clean-side files and lines only. A
reference file over the read limit makes the result unverified. Exit 0 pass,
2, 3 fail, 13 unverified.

## Other commands

`observe-run` and `redact`: see [threat model](threat-model.md). `browser`,
`web` and `standin`: see [web observation](web-observation.md). `export` and
`compare`: see [export and compare](export-and-compare.md).
