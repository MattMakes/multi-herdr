# Process and CLI reference

`recreate` is `python3 -I <skill folder>/scripts/recreate.py`. A command
prints JSON on stdout and lines for humans on stderr. `--task` takes the
contaminated folder `C` that `acquire` prints as `task_dir`. A caller mistake
exits 2.

## The steps in order

The Pipeline of `SKILL.md` gives the order and marks each operator step. An
observer plan adds `observe-run` **(operator)** at any time after `acquire`.

## Acquire and inventory

### acquire

`recreate acquire '<source>' [--ref R] [--base DIR] [--max-total-bytes N]
[--max-files N] [--max-file-bytes N] [--max-depth N] [--max-read-bytes N]
[--web] [--allow-origin ORIGIN]...`

Exit 0 done, 1 internal error, 2, 3 refused (`ACQ-01` unsafe archive entry,
`ACQ-04` cap).

With `--web`, the source is a live web origin with no source code. The origin
must be in the `--allow-origin` list. The task has `web.origin` and
`web.allowed_origins` in `C/task.json`, an empty inventory and an empty
capability list with a global unknown. `--ref` applies to a git URL only.
A raw commit ID (40 or 64 hex digits) as `--ref` of a SHA-256 remote with no
commit on HEAD fails with exit 2: use a branch or tag name.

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

The op `add` needs a valid `web-capture` record of this task for each capture
id: `C/runs/<capture-id>/capture.json` with its record in A. Run `graph` again
after it. When a GATE 1 packet exists, run `triage` again too. A task with a
decision in O is closed to edits. Exit 0, 1 or 2.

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

Run `triage` before you spawn the auditor: the auditor starts from the scanner
findings in `C/sweep/app-triage.json`. When the auditor is done, run `triage`
again. It puts each auditor line in the GATE 1 packet.

The packet has a `coverage` section: `complete`, `unread`, `submodules`,
`skipped`, `unscanned` and the task-wide `unknowns`. When `complete` is
false, `triage` prints "the assessment is incomplete". The `malicious` total
counts the scanner findings and the malicious auditor findings.

When `C/sweep/audit.jsonl` exists, `triage` reads it. Each auditor line goes
to `audit.entries` of the packet with its file, line and file role. A raise
takes the file, line and role of the scanner finding that it names. A
malicious auditor finding is an abort. A malformed line stops `triage` with
exit 2, names the line and writes no packet. A raise that lowers a severity is
malformed. The log must be a regular file in a plain `C/sweep` folder. `audit.sha256` is the digest of the log that the
packet holds. When the log changes after `triage`, `next` lists `triage`
again in place of `gate1`.

A finding that the sweep cannot decide, such as a data flow with an unknown
end, is in the packet's `acknowledge` list. The operator must name it in the
decision.

### gate1

`recreate gate1 --task C --decision FILE` records the operator's decision in
`O/gate1-decision.json` (see [gate authority](authority.md)). It refuses in a
fleet pane. `recreate gate1 --task C --check` exits 0 only when
GATE 1 is approved and the trusted `C/graph.json` has the `graph_sha256` that
the approval holds. Exit 0 approved, 4 stopped (`proceed` false), 2 refused.

The decision file is a JSON object (schema `gate1-decision`):

| Key | Rule |
| --- | --- |
| `proceed` | required, `true` or `false` |
| `packet_sha256` | required for `proceed` true: the `packet_sha256` that the last `triage` printed |
| `task_id` | optional; when it is given, it must be the id of this task |
| `capabilities` | `{"<capability_id>": "build" \| "later" \| "never"}`, every capability once, at least 1 `build` |
| `destination_path` | absolute, not in any multi-herdr checkout or the state base |
| `target_language` | optional; the default is the primary language of the source |
| `dependency_policy` | `stdlib-only`, `approved-list` or `any-vetted` |
| `allowed_dependencies` | required for `approved-list`, not allowed for `stdlib-only` |
| `acknowledged_findings` | every finding id in the packet's `acknowledge` list |

With `proceed` false, only `proceed` is needed. A stop needs no current
packet, so the operator can stop while the auditor runs or after the audit log
changed. A recorded stop is final.

`gate1 --decision` also refuses an approval in these cases:

- `packet_sha256` is not the digest of the current `C/gate1-packet.json`;
- `C/sweep/audit.jsonl`, `C/capabilities.json` or `C/graph.json` differs
  from the digest in the packet. Run `graph` and `triage` again;
- a `build` capability depends on a `later` or `never` capability;
- a capability has a reserved id, `scaffold` or `standin`;
- an auditor role runs;
- the last auditor ended `error`. Spawn an auditor again, then run `triage`
  again. A task with no auditor run can be approved;
- a build role started. After that, `gate1` records only a stop.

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
| `auditor` | none | an acquired task; run it after the first `triage` |
| `analyst` | `--unit U` | GATE 1 approved, U marked `build` |
| `sanitizer` | `--unit U` | the same, and a passed `scan` of each current file of `D/drafts/U/`; `U` can also be `standin`, which needs a draft from `standin build` |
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
**domain incident**. It is recorded in `A/incidents/`, with a copy under `C`
for the reader. Only the record in A stops the unit or the whole task. A copy
under `C` stops nothing. When a pane ended with no result, `status` lists the
`close` command of that role. Run it to free the scope.

### status and next

`recreate status --task C` prints the GATE 1 state, each unit with its state
and wave, the active roles and `next`. In plain mode it also prints `drafts`:
the `unit`, `sha256` and `approved` of each `D/drafts/<unit>/spec.json`.
In each mode, when a handed-off spec does not match the package, it also
prints `handoff_lost`: each unit with its reason. Hand off the draft of each
such unit again.
`recreate next --task C` prints only
`next`: each entry has an `actor` (`controller` or `operator`), a `step` and
an `argv`. `next` is empty when a task incident halted the run. It also
prints `analysis`: the optional commands of
[Analysis commands](#analysis-commands) whose record is missing or older than
an input record. `analysis` is empty when the inventory has no record or a task
incident halted the run. Exit 0 or 2.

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

`D` holds unchecked drafts. The analyst writes `D/drafts/<unit>/` directly,
and the sanitizer reads and changes the same folder. The wall is between `D`
and `K`. No clean role can read `D`. Only `handoff` and `standin publish`
copy bytes from `D` to `K`, and each checks the sanitizer result of those
exact bytes first.

### scan

`recreate scan --task C <file>...` runs the leakage scan on files in `D` or
`K`. Exit 0 clean, 1 a leak, 2. `next` lists it for each draft before the
sanitizer of that draft starts, and again after the draft changes. A pass on a
draft is recorded in `A` with the digest of the draft. `spawn sanitizer
--unit U` refuses when a file of `D/drafts/U/` has no passed scan of its
current bytes. When the scan of the current draft failed, `next` lists a new
analyst for the unit, and not the same scan again.

### handoff

`recreate handoff --task C <draft>...` moves sanitizer-approved specs from
`D/drafts/<unit>/` to `K/handoff/<unit>/spec.json` without `provenance` and
`review`. It writes `K/handoff/package.json` (with SHA-256 digests),
`K/context.json` and `C/asset-slots.json`. It needs an approved GATE 1 and a
`review.status` of `approved`. In fleet mode, the last analyst or sanitizer
run of the unit must be a done sanitizer that ended on the bytes of the
draft. In plain mode, the operator approves the exact bytes of each draft in
`O/draft-approvals.json`:
`{"approved": [{"unit": "<unit>", "sha256": "<SHA-256 of the draft file>"}]}`.
`recreate status` prints the unit and the digest of each draft in `drafts`.
Handoff reads the file at each run. A missing file approves nothing. A
damaged or linked file refuses every draft with its reason. A draft that
changed after the approval is refused. `unit_id` and `capability_id` of the spec are the clean id, and
`depends_on` equals the plan from `C/graph.json`. The scan refuses a task
whose fingerprint coverage is not complete. A draft that leaks is copied to
`D/quarantine-cr/` with an incident record.
Exit 0, 1 when a draft is rejected, 2.

Exit 1 does not mean that no unit moved. The output has 1 `handed off <unit>`
line for each unit that moved and 1 `REJECTED` line for each problem. Before a
new package, `handoff` checks each unit of the current package again. A unit
that fails this check leaves the package, and its `REJECTED` line says "hand
off its draft again". When `K/handoff/package.json` does not match its record
in A, `handoff` starts a new package and says so: hand off the draft of each
earlier unit again. After a failed write of the package, the gates refuse the
handed-off set until the next handoff. When the restore after that failed
write also fails, the message names each unit to hand off again.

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
checks, and a 7th check for a replayed unit:

| Check | What passes |
| --- | --- |
| `handoff-integrity` | the handed-off spec did not change |
| `domain-snapshot` | no domain incident record of the task or of the unit is in A |
| `reviewer-coverage` | `review.json` is the report of the last done reviewer, of these files; `verdicts` has `pass` for each behavior and scenario, and `scenarios` has `pass` for each scenario |
| `security-resweep` | the clean files have no threat and no high or critical finding |
| `copied-text` | no copied text, and each file is text that it can read |
| `sandbox-execution` | each test command of `review.json` passes in an OS sandbox, runs more than 0 tests, and the result lines name a `pass` for each required id |
| `standin-replay` | only for a unit with an `http` test seam without `"replay": "none"`: each scenario of the bundle whose `units` names the unit replays `passed`, and no current `C/standin/probe.json` shows an endpoint of the unit that the stand-in does not answer as the live app |

No test command runs when `handoff-integrity`, `domain-snapshot` or
`security-resweep` failed.

`--timeout` is 1 to 3600 seconds per command, default 300. A test command of
a unit starts in `K/units/<U>/out/`. A test command of `scaffold` starts in
`K/out/`. See [threat model](threat-model.md) for the sandbox.

#### Result lines

GATE 2 gives each test command the variable `RECREATE_RESULTS`. It names a
new, empty file. The test commands append 1 JSON line for each `behavior_id`
and each `scenario_id` of the handed-off spec: `{"id": "<id>", "result":
"pass"}` or `{"id": "<id>", "result": "fail"}`. For `scaffold`, they append 1
line with the id `scaffold`. The check fails for 0 lines, a line that is not
such an object, an unknown id, 2 different results for 1 id, a missing id, a
`fail` or a file over 1 MiB. When `RECREATE_RESULTS` is not set, the tests
write no result file.

#### Programs and toolchains

A program in a test command is in the clean files, or in a system folder on
`PATH`. The system folders on macOS are `/usr`, `/bin`, `/sbin`, `/System`,
`/Library`, `/Applications/Xcode.app`, `/private/etc`, `/private/var/db`,
`/private/var/select`, `/opt/homebrew` and `/dev`. On Linux they are `/usr`,
`/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64`, `/etc` and `/opt`. GATE 2 grants
no other runtime folder. So a toolchain in the home folder (pyenv, nvm,
rustup) does not run.

To run such a toolchain, the operator writes `O/toolchains.json`:
`{"read_roots": ["/abs/folder", ...]}`. No file means no grant. The grant is
read-only and exact. The run `PATH` keeps only its entries inside the system
folders and the approved folders. GATE 2 refuses the file, and gives each
unit an `error` row, when a folder:

- is not an absolute real path (a symlink, a `.` or `..` part), or is not a
  folder;
- is the home folder or holds it;
- holds or is inside the state base of the task or the fleet state base
  (this includes `K`), a credential folder of the operator or the source
  input;
- holds or is inside a place that can hold credentials, such as `~/.ssh`,
  `~/.aws`, `~/.config`, `~/.cargo`, `~/.gem` or `~/.local/state`;
- holds a file with a credential name (`.netrc`, `.npmrc`, `.pypirc`,
  `.git-credentials`, `credentials`, `credentials.toml`, `credentials.json`,
  `id_rsa`, `id_dsa`, `id_ecdsa`, `id_ed25519`) that is not an empty regular
  file, or a folder that cannot be read.

GATE 2 checks the file at each run. For example,
`~/.rustup/toolchains/<name>` and `~/.nvm/versions/node/<version>` can be
approved, and `~/.cargo` cannot. Put the toolchain `bin` folder on `PATH`.
The same grant applies to the integration checks of `export`.

#### Stand-in replay

For a unit with an `http` test seam that does not say `"replay": "none"`,
`verify` serves `K/standin/bundle.json` and sets `RECREATE_STANDIN_URL`. It
replays only the scenarios whose `units` list names the unit. A unit with no
such scenario is `unverified`. The record names each scenario with its status
and its missing steps. A scenario with a step that the replay cannot check is
`incomplete`. `incomplete` is not a pass, and the report shows the missing
steps. A scenario of another unit does not change the result of this unit.

A DOM assert step of a unit scenario is `checked` only when a current
`C/scenario-compare/` record of its outside run shows the step `same`. A
record is current when it and its 2 runs and their captures still match their
records in A. No record, a stale or changed record, an alignment failure, a
`different` or an `unknown` step keeps the step `missing`. A record never
checks an HTTP step. The check counts `pages_checked` and `pages_missing`, and
a note names each record that it skips.

`verify` also reads `C/standin/probe.json`. The record is current when it
matches its record in A, its `bundle_sha256` is the digest of the replayed
`K/standin/bundle.json`, and each probe input matches its record in A. No
record: the note `fidelity: not measured`, and the result is as before. A
stale or changed record counts as no record, and the note names it. A current
record with an endpoint of the unit that is `differs`, `not-served` or
`partial` makes the check `unverified`, and the note names the endpoint.
Rebuild the stand-in, probe again, then verify again. A current record whose
endpoints of the unit all agree gives `fidelity: measured`. `status` shows
both results of a unit in `replay`.

On Linux, `verify` runs this server inside the `bwrap` sandbox of each test
command. `recreate standin test` uses only `sandbox-exec`, and a caller
sandbox does not count. Where `sandbox-exec` cannot start (Linux, or a fleet
pane on macOS), it exits 2 without `--no-sandbox`. In a fleet pane, a writer
or a reviewer runs it with `--no-sandbox`, and the pane sandbox then holds the
test command. The pane sandbox of a writer or a reviewer has no network. When
it refuses the connection to the stand-in, the test cannot run in the pane.
This is a known limit of the role sandbox. A reviewer who cannot run a test
command does not report it as passed, and names the limit in `questions`.

#### Waiting rows

When `K/out/` holds files, a unit other than `scaffold` waits until
`scaffold` has a `passed` or `unverified` record whose files equal the current
`K/out/`. A unit also waits until each upstream unit has a current `passed`
record of its current files. A waiting unit gets the row `waiting`, and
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
source, the captured web scripts with the source-map originals of each
capture, and the handed-off specs. It writes no file.
It prints `status`, `unchecked`, `references`, `fixes` and `notes`. `verify`
also runs the check, and only `verify` writes `K/units/<U>/fixes.json`.

The 4 layers: n-gram overlap (6 words of prose, 8 words, 12 code tokens),
identifier-normalized similarity (0.30 code, 0.20 prose, from 50 tokens),
identical lines (limit 5) and copied data values (limit 6).

A fix entry (schema `unit-fixes`) names clean-side files and lines only. A
reference file over the read limit makes the result unverified. Exit 0 pass,
2, 3 fail, 13 unverified.

## Analysis commands

These commands read material on C and write 1 record on C, with its record
in A. No gate reads their records, and no record crosses the wall. The
brief of the analyst, the observer and the auditor names each record that
its work reads, read only (table below). The sanitizer, the writer and the
reviewer read none. The controller reads the stdout summary of each command.
Run each command when its condition holds. `recreate next --task C`
lists the offered commands in `analysis`: each entry is optional and never
blocks a step of `next`.

### Role read access

| Record | Analyst | Observer | Auditor |
| --- | --- | --- | --- |
| `unpack.json`, `quarantine/unpack/`, `apk.json`, `apple-bundle.json`, `electron.json`, `dotnet.json`, `binary.json` | yes | yes | yes |
| `flow.json`, `app-graph.json`, `routes.json`, `contracts.json`, `endpoints.json`, `unbundle/` | yes | yes | yes |
| `compare-bundle.json`, `compare-versions.json`, `runtime-reconcile.json`, `observe-compare/`, `scenario-compare/`, `standin/probe.json`, `unknowns.json` | yes | yes | yes |
| `trace.json` | yes | no | yes |
| `trace-edits.json`, `route-edits.json`, `contracts-edits.json` | yes | no | no |
| `evidence.json` | no | yes | yes |
| `obligations.json` | yes | yes | no |
| `runs/` | the folder | the folder | `listeners.json`, `web-record.json`, `capture.json`, `web-import.json`, `scenario.json`, `a11y/`, `run.json` of each run folder |
| `D/standin/bundle.json` | yes | no | no |

Each path is on C unless it names D. The auditor reads no run log and no
script body: they are not redacted. The controller applies an edits file
with `curate`; the analyst only reads it.

### Inputs

- `recreate unpack --task C [--extract]`: the inventory holds a nested
  package (zip, jar, wheel, tar, gzip, asar). It writes `C/unpack.json`, and
  with `--extract` the members under `C/quarantine/unpack/`. Exit 3 when a
  package is refused; the record is still written. `next` offers it with
  `--extract`. See [unpack](gap-unpack.md).
- `recreate apk --task C`: the inventory holds an `.apk` file. It writes
  `C/apk.json`. Exit 3 when a package is refused. `next` offers it. See
  [Android packages](gap-apk.md).
- `recreate apple-bundle --task C [--bundle PATH]...`: the inventory holds an
  `.app` folder or an `.ipa` file. It writes `C/apple-bundle.json`. `next`
  offers it. See [Apple bundle reader](gap-apple-bundle.md).
- `recreate electron --task C`: the inventory holds an `.asar` file or a
  `package.json` that names `electron`. It writes `C/electron.json`. Exit 3
  when it finds no Electron app. `next` offers it for an `.asar` file only,
  because `next` reads no quarantine bytes. See
  [Electron reader](gap-electron.md).
- `recreate dotnet --task C`: the inventory holds a `.dll`, `.exe`,
  `.winmd` or `.netmodule` file. It writes `C/dotnet.json`. `next` offers
  it. See [managed .NET assemblies](gap-dotnet.md).
- `recreate binary --task C`: the inventory holds an ELF, Mach-O or PE file.
  It writes `C/binary.json`. `next` does not offer it: the condition needs
  the first bytes of each file. See [native binaries](gap-binary.md).
- `recreate web-import --task C --format mitmproxy|saz|qlog --input FILE
  --allow-origin ORIGIN`: the operator holds a capture in another format. It
  writes a `capture.json` as `web har` does, and `web-import.json` beside it,
  in `C/runs/<capture-id>/`. The analyst and the auditor read both. Not offered: `next`
  cannot know the file. See [web-import](gap-web-import.md).

### Understanding the app

- `recreate flow --task C`: the inventory holds JavaScript. It writes
  `C/flow.json`: functions, calls, returns, closures and the dynamic forms
  it cannot follow. `next` offers it. See [flow](gap-flow.md).
- `recreate app-graph --task C`: the inventory holds JavaScript or
  TypeScript, or the task has a capture. It writes `C/app-graph.json`:
  modules, packages, entries, chunks, processes, IPC channels and native
  bindings. `next` offers it. See [app graph](gap-app-graph.md).
- `recreate trace --task C --kind module|channel|route|api|string --seed
  TEXT [--edits]`: to find the files of 1 capability from a literal seed,
  after `app-graph`. It writes `C/trace.json`, and `C/trace-edits.json` for
  `curate`. Not offered: the seed is a choice. See [trace](gap-trace.md).
- `recreate routes --task C`: after `capabilities`, before GATE 1. It writes
  `C/routes.json`, and `C/route-edits.json` for `curate`. It requests no
  route. `next` offers it. See [gap-routes](gap-routes.md).
- `recreate contracts --task C`: after `capabilities`, before GATE 1, when a
  source task holds OpenAPI JSON or GraphQL SDL files. It writes
  `C/contracts.json`, and `C/contracts-edits.json` for `curate`. `next`
  offers it. See [declared API contracts](gap-contracts.md).
- `recreate endpoints --task C [--capture FILE]...`: after `acquire` and after
  each capture. It writes `C/endpoints.json`: the HTTP call sites of the code,
  paired with the recorded requests. `next` offers it with each recorded
  capture, at most 16. See [gap endpoints](gap-endpoints.md).
- `recreate unbundle --task C --input REL`: a minified bundle with no source
  map. It writes `C/unbundle/<bundle-id>/` and adds each module range to
  `C/fingerprints.json`. Not offered: the controller picks the bundle. See
  [unbundle](gap-unbundle.md).
- `recreate compare-bundle --task C [--web-task W]`: a source task that also
  has a capture. It writes `C/compare-bundle.json`: which source files ship.
  `next` offers it with W equal to C. See
  [compare bundle](gap-compare-bundle.md).
- `recreate compare-versions --task NEW --old OLD`: 2 acquired revisions of
  the outside app. It writes `NEW/compare-versions.json`. Not offered: a task
  does not name its earlier revision. See
  [compare versions](gap-compare-versions.md).
- `recreate runtime-reconcile --task C`: after a capture or a run. It writes
  `C/runtime-reconcile.json` and marks dead-code candidates. `next` offers
  it. See [runtime reconcile](gap-runtime-reconcile.md).

### Recording and replay

- `recreate web scenario` steps `request`, `save` and `a11y`: to prove a
  write whose id the server assigns, create, read, change and delete the
  object in 1 scenario. See [scenario steps](gap-g13.md).
- `recreate web-record --task C --allow-origin ORIGIN --url URL --seconds N
  [--secrets-file FILE]` **(operator)**: a sign-in or a page that a scenario
  cannot script. A person works in 1 isolated Chrome tab. It writes a capture
  and `C/runs/<capture-id>/web-record.json`, which the analyst, the
  observer and the auditor read. Not offered. See [web record](gap-web-record.md).
- `recreate web-listeners --task C --allow-origin ORIGIN --url URL --selector
  SEL --click`: to map a visible control to its code. It writes
  `C/runs/<capture-id>/listeners.json`, which the analyst, the observer and
  the auditor read. Not offered: the selector is a choice. See
  [web listeners](gap-web-listeners.md).
- `recreate observe-compare --task C --left RUN --right RUN`: 2 runs of
  `observe-run`, which now records `effects` in `run.json`. It writes
  `C/observe-compare/<left>.<right>.json`. `next` offers it for the 2 newest
  runs with `effects`. See [run effects and observe-compare](gap-observe-compare.md).
- `recreate scenario-compare --task C --reference FILE --candidate FILE`: a
  run of 1 scenario on the outside app and 1 on the internal app. It writes
  `C/scenario-compare/<reference>_<candidate>.json`. `next` offers it for
  each outside run with a DOM assert step and no current record, with the
  newest internal run of the same `name`. GATE 2 reads the record (see
  Stand-in replay). See [scenario compare](gap-scenario-compare.md).
- `recreate standin-probe --task C (--probe-capture FILE | --probe-scenario
  FILE)... (--built-capture FILE | --built-scenario FILE)...`: after `standin
  publish`, with a recording of the live app that `standin build` did not
  read. It writes `C/standin/probe.json`. Not offered: no record names the
  inputs of the last build. GATE 2 reads it (see Stand-in replay). See
  [standin probe](gap-standin-probe.md).
- `standin build` lists each write that the stand-in does not model in
  `coverage.withheld`, with a reason and a hint. A write endpoint is
  `stateful` only when a later read confirms 1 of its writes and no later read
  contradicts 1. Record again as the `hint` says, then build again. See
  [withheld writes](gap-g15.md).

### Evidence and trust

- `recreate evidence --task C`: after each analyst draft, before `scan`.
  It checks the basis (observed, derived, inferred, unknown) and the evidence
  ids of each behavior, and writes `C/evidence.json`. Exit 1 on a problem.
  `next` offers it. See [behavior evidence](gap-evidence.md).
- `recreate obligations --task C`: after `capabilities`, each capture, run,
  handoff and `verify`. It writes `C/obligations.json`: the required claims
  and the unit that closes each. Exit 3 while an obligation is open. `next`
  offers it. See [obligations](gap-obligations.md).
- `recreate unknowns add|revise|resolve|list|audit --task C`: the ledger of
  residual unknowns in `C/unknowns.json`. Run `audit` after `curate`, each
  analyst result and each `handoff`. Record each `unrecorded` line with
  `add`. A `disappeared` record needs `resolve` with evidence or a `revise`.
  Not offered: `audit` has no record to compare. See
  [gap-unknowns](gap-unknowns.md).
- `triage` gives each finding a `path_class` (`product`, `test`, `fixture`,
  `tooling`, `docs`, `unknown`). A malicious finding in a test, fixture or
  tooling file does not abort: GATE 1 holds it, and the operator names its id
  in `acknowledged_findings`. See [triage path classes](gap-td01.md).
- `recreate readiness --journeys FILE [--base DIR] [--timeout S]`
  **(operator)**: before the first run on a new kind of repository. It runs
  the analysis steps 2 times on each journey and writes `C/readiness.json`
  of its own task. Exit 0 or 5 a journey failed. Not offered. See
  [readiness](gap-readiness.md).

## Other commands

`observe-run` and `redact`: see [threat model](threat-model.md). `browser`,
`web` and `standin`: see [web observation](web-observation.md). `export` and
`compare`: see [export and compare](export-and-compare.md).
