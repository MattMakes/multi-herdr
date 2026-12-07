# Process and CLI reference

`recreate` is `python3 -I <skill folder>/scripts/recreate.py`. Every command
prints JSON on stdout and lines for humans on stderr. `--task` takes the
contaminated folder `C` that `acquire` prints as `task_dir`.

## The 6 stages

1. Acquire and inventory: `acquire`, `capabilities`, `graph`.
2. GATE 1: `triage`, then the operator's decision with `gate1`.
3. Cross the wall: analyst, `scan`, sanitizer, `handoff`.
4. Build: the shared contract (`contract`), then writers and reviewers in
   dependency wave order.
5. GATE 2, per unit: `copied-check` is the part that exists now.
6. Export and evolve: `compare`.

## Commands

### acquire

`recreate acquire <source> [--ref R] [--base DIR] [--max-total-bytes N]
[--max-files N] [--max-file-bytes N] [--max-depth N] [--max-read-bytes N]`

Exit 0 done, 1 internal error, 2 caller mistake, 3 refused (`ACQ-01` unsafe
archive entry, `ACQ-04` cap).

### capabilities

`recreate capabilities --task C [--max-read-bytes N]` writes
`C/capabilities.json` (schema `capability-list`). Exit 0, 1 or 2.

### graph

`recreate graph --task C` writes `C/graph.json` (schema `import-graph`) and
sets `depends_on` and `wave` of each capability. It reports dependency
cycles. Run it before `triage`. Exit 0, 1 or 2.

### triage

`recreate triage --task C` runs the application security sweep and writes
`C/gate1-packet.json` and `C/sweep/app-triage.json`. Exit 0 means GATE 1
waits for the operator. Exit 4 is an abort: a malicious finding, or a
quarantine that changed after acquire. Exit 2 is a caller mistake. A task
with a GATE 1 decision is not triaged again.

### gate1

`recreate gate1 --task C --decision FILE` records the operator's decision in
`C/gate1-decision.json`. `recreate gate1 --task C --check` exits 0 only when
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

With `proceed` false, only `proceed` is needed. GATE 1 stays closed after a
stop.

### scan

`recreate scan --task C <file>...` runs the leakage scan on files in `D` or
`K`. Exit 0 clean, 1 a leak, 2 caller mistake.

### handoff

`recreate handoff --task C <draft>...` moves sanitizer-approved specs from
`D/drafts/<unit>/` to `K/handoff/<unit>/spec.json` without `provenance` and
`review`. It writes `K/handoff/package.json` (with SHA-256 digests),
`K/context.json` and `C/asset-slots.json`. It needs an approved GATE 1.
A draft that leaks is copied to `D/quarantine-cr/` with an incident record.
Exit 0, 1 when a draft is rejected, 2 caller mistake.

### contract

`recreate contract --task C` checks `K/contract.json` against the schema, the
handed-off units, the asset slots and the leakage scan. On success it writes
`K/contract-record.json`. Exit 0, 1 invalid, 2 caller mistake.

### copied-check

`recreate copied-check --task C --unit U [--config FILE]
[--code-similarity F] [--prose-similarity F] [--min-tokens N] [--line-run N]
[--data-run N]` compares `K/units/<U>/out/` with `C/quarantine/src`.

The 4 checks:

- n-gram overlap (6 words of prose, 8 words, 12 code tokens);
- identifier-normalized similarity (limits 0.30 code and 0.20 prose, for
  files of 50 tokens or more);
- runs of identical lines (limit 5);
- runs of copied data values (limit 6).

A fail writes `K/units/<U>/fixes.json` (schema `unit-fixes`), with clean-side
files and lines only. A pass removes that file. Exit 0 pass, 3 fail, 2
caller mistake.

### observe-run, redact, browser

See [threat model](threat-model.md) and
[web observation](web-observation.md).

### compare

See [export and compare](export-and-compare.md).

## Not available yet

`recreate` has no command that spawns a role or writes a brief, reports
status or the next action, runs the full GATE 2, or exports the internal app.
Do not invent one. Tell the operator when a run reaches such a step.
