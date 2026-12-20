# Readiness

`recreate readiness` proves the analysis steps of `recreate` on source trees
that look like real repositories. It runs each journey 2 times, compares the
records of the 2 runs, and checks that a changed or stale record is refused.

## Design

Input: a journeys file (`--journeys FILE`), a JSON object with
`schema_version` 1 and `journeys`. Each journey has:

| Key | Rule |
| --- | --- |
| `name` | 1 to 40 of `a-z`, `0-9`, `-`; starts with a letter or a digit; unique |
| `source` | an absolute path to a local folder or archive that exists |
| `expect` | optional: `{"<stage>": <exit code>}`; a stage that it does not name expects 0 |

The stages, in order: `acquire`, `capabilities`, `graph`, `triage`,
`status`, `next`. A journey ends after the first stage that exits with a code
other than 0. An expected code after an expected non-zero code is refused.

Each run is 1 new task in the state base (`--base`, not in fleet mode). Each
stage runs as `python3 -I -B recreate.py <stage> ...` in a child process.
Run 1 only runs the stages. Run 2 also runs the probes. Each probe changes 1
record of run 2 before a stage, runs the stage, and puts the bytes back:

| Probe | Record | Stage | Bytes |
| --- | --- | --- | --- |
| `tamper` | `C/inventory.json` | `capabilities` | the record with 1 more space |
| `tamper` | `C/capabilities.json` | `graph` | the same |
| `tamper` | `C/graph.json` | `triage` | the same |
| `stale` | `C/capabilities.json` | `triage` | the bytes that `capabilities` recorded |
| `stale` | `C/task.json` | `triage` | the bytes that `acquire` recorded |

A probe passes when the stage exits 2 and its message names the record and
says that it changed after the step that recorded it. A probe whose stage
is not reached is `not-run`. A stale probe whose earlier bytes equal the
current bytes is `unknown`.

Determinism: after both runs, readiness reads each record that A lists for
the task (`authority.check`) and normalizes its bytes. It replaces the
SHA-256 of each record of the same run with the record name, the state base
path with `<base>`, the task id with `<task>`, and each ISO time with
`<time>`. The 2 runs pass when they have the same records with equal
normalized bytes. So a refused probe stage that changes a record fails too.

Record: `C/readiness.json` (schema `readiness`) of a new readiness task, with
its record in A. It holds each journey: the source, the 2 task ids, each
stage with its expected and real exit code, the normalized SHA-256 of each
record, the records that differ, and each probe. A result that readiness
cannot determine is `unknown` with a reason.

Output: 1 line on stderr for each journey. stdout is a JSON summary.
Exit 0 every journey passed, 5 a journey failed, 2 a caller mistake, 1 an
internal error.

Limits: the journeys file is at most 64 KiB, at most 16 journeys, and passes
`app_scan.require_shallow`. Each stage has `--timeout` seconds, 1 to 3600,
default 900. The detail of a failed stage is its last stderr line, escaped
and cut.

Not in this design: the web commands, `observe-run`, and every step after
GATE 1. Readiness writes nothing to D, K or O, and it keeps each journey
task for inspection.

## Use

`recreate readiness --journeys FILE [--base DIR] [--timeout S]`

The operator runs it after a change to `recreate`, and before the first run on
a new kind of repository. A journey source is a local tree that the operator
trusts as a test input, or a copy of a real repository. Readiness only reads
it, through `acquire`, like a normal run.

Example journeys file:

```json
{"schema_version": 1, "journeys": [
  {"name": "ts-cli", "source": "/work/fixtures/ts-cli"},
  {"name": "decode-run", "source": "/work/fixtures/decode-run", "expect": {"triage": 4}}
]}
```

Output on stderr:

```
recreate readiness: ts-cli pass: stages 12/12, determinism pass, probes 5/5
recreate readiness: decode-run pass: stages 8/8, determinism pass, probes 5/5
```

A journey passes when each stage that ran has its expected exit code in both
runs, the determinism result is `pass`, and each probe is `pass` or
`not-run`. A probe that is `unknown` or `fail` fails the journey. For a
failed journey, read `C/readiness.json`: the `detail` of a stage or probe is
its last stderr line, and `determinism.differences` names each record that
differs. Then open the 2 journey tasks by their `task_id`.

## Limits

- `status` and `next` read their records without a refusal: a changed
  `C/gate1-packet.json` makes `next` list `triage` again. So no probe runs
  before `status` or `next`.
- The normalization hides each ISO time in a record. A record that changes
  only in a time value is equal for this check.
- A determinism failure can come from run 2 alone, because its probes run
  there. The 2 task ids let the operator compare the records by hand.
- Each journey adds 2 tasks to the state base. Readiness deletes nothing.

## Not done

- Journeys that use a git URL or a web origin: readiness promises no network.
  A local clone is a folder source.
- Probes after `triage` (`gate1`, roles, `handoff`, `verify`): they need an
  operator decision in O, and readiness never writes O.
- A probe of an interrupted record (an A entry with `previous`): readiness
  never writes A. The authority tests cover it.
- A conformance fixture set that ships with the skill: the fixtures are in
  `tests/skills/app-recreate/test_gap_readiness.py`, and a file in the skill
  folder changes the skill digest. The integration task decides.
- An entry in `recreate next`: readiness is an operator check, not a step of
  a task. See the requests file of G-22.
