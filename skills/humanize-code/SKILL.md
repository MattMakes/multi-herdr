---
name: humanize-code
description: Use when 1 Rust source file must become easier for a human to read - deepen its module (lane A), merge true duplicates and split functions with 2 jobs (lane S), simplify complex functions (lane C) - with deterministic measurements before any judgement, and to write general lessons for AGENTS.md.
---

# humanize-code

This skill makes 1 source file easier to read. Scripts measure the file and its history. You judge each candidate, edit, and verify. The scripts never edit source.

`code-standard` holds the code rules. Apply it to every edit. `complexity-sweep` holds the Rust shapes for complexity fixes. This skill adds the method: measure, judge, edit, verify, teach.

## When to use

- A ticket or the operator names 1 Rust file to make easier to read.
- A ticket asks for a refactoring with evidence, not by taste.
- Do not use it for a bug fix, a feature, or an edit to more than 1 file.

## Lanes

| lane | question | command | candidate types |
|---|---|---|---|
| A depth | Is the module deep? Is its interface small for what it hides? | `LA analyze` | `shallow`, `unused-surface`, `bouncing`, `cluster` |
| S shape | Are 2 functions 1 function? Does 1 function have 2 jobs? | `HC sweep1`, `HC sweep2` | `unify`, `split`, `flag`, `entangled`, `pass_through`, `per-type-copy`, `hidden_partner` |
| C complexity | Is each function simple to follow? | `LC analyze` | `complex` |

Lane detail: `references/lane-depth.md`, `references/lane-shape.md`, `references/lane-complexity.md`.

## Choose lanes

Run all 3 lanes unless the ticket names a subset. The order is always A, then S, then C: structure first, then the shape of functions, then the inside of each function. In a combined run, analyse every lane before the first edit. After an edit for 1 lane, analyse the next lane again before you judge it.

## Rules

- Similar text is a question, never an answer. History, effects and callers decide what a candidate means.
- "Leave as it is and record why" is a good outcome. "Flag for the human" is a good outcome. Do not edit to make a candidate go away.
- A threshold is not a target. Never extract a helper only to bring a number under its threshold: mechanical splitting is the expected way to game a complexity metric. A lane C `error` opens a cycle that ends with a fix or with a "leave" row that states a fact of the code.
- Name the refactoring before the edit, for example "Extract Function", "Inline Function", "Split Phase", "Replace Flag Argument with Explicit Functions" or "Remove Middle Man".
- Never edit or delete a test to make it pass. A failing test means that the edit changed behavior. Undo the edit or flag it.
- There is no single score. Each finding has 1 candidate at 1 place. Do not add numbers together.
- A worse guard row is a question, not a tool failure. Keep the change and write why in the decision log, or undo it.
- Edit only the target file, unless a lane A outcome needs more. More than 5 files is a proposal, not an edit.

## Limits

- Lanes A and S read Rust only. Lane C reads the languages of its analyser.
- Calls are resolved without types. `self.f()`, `Type::f()`, `module::f()` and `f()` reach a function. `x.f()` reaches none, and the caller count of each method `f` is then `unknown`. `unknown` is not 0: search for the name.
- Direct effects only. A call to a function with an effect does not add that effect.
- No code execution. The scripts mark pure pairs but run no test of them.

## Setup

1. Run `horch skills path humanize-code`. Set `SK` to the absolute path of the printed folder. In a Codex pane, run it as its own command first. When the installed `horch` has no copy of the skill, use `<checkout>/skills/humanize-code`.
2. Define these shell functions after `SK`. They work in bash and zsh. When your shell keeps no state between commands, define `SK`, `WORK` and the functions again in each command.

```
HC() { python3 -I "$SK/scripts/humanize_code.py" "$@"; }
LA() { python3 -I "$SK/lanes/depth/depth_lane.py" "$@"; }
LC() { python3 -I "$SK/lanes/complexity/complexity_lane.py" "$@"; }
LL() { python3 -I "$SK/lanes/lessons/lessons.py" "$@"; }
```

3. Choose a work folder `$WORK` that git does not track, outside the scope folders. Example: `target/humanize-code/` in a Cargo project.
4. For lane C, run `LC doctor`.

Check: `HC --help` lists `scan`, `sweep1`, `sweep2`, `report`, `guard` and `verify_tests_unchanged`. `LC doctor` prints `ok:`. Python 3 with the standard library is the only other requirement.

## Steps

### 1. Scope

Name 1 target file and the comparison scope: 1 or more folders, usually the `src/` folder of the crate. When no target is given, rank the files with `HC scan --scope <dir>...` and take the first. Then:

```
git rev-parse HEAD > $WORK/base.txt
cp <target> $WORK/before.rs
```

The copy must end in `.rs`.

Check: `$WORK/before.rs` equals the target file, and `$WORK/base.txt` holds 1 commit.

### 2. Analyse

Run the analyser of each chosen lane, in the order A, S, C. Run from the git root.

```
LA analyze --file <target> --scope <dir>... --repo . --out $WORK/a.json
HC sweep1 --file <target> --scope <dir>... --out $WORK/sweep1.json
HC sweep2 --sweep1 $WORK/sweep1.json --repo . --out $WORK/sweep2.json
LC analyze --file <target> --out $WORK/c.json
HC report --input $WORK/a.json $WORK/sweep2.json $WORK/c.json --out $WORK/report.md
```

Leave out the commands of a lane that you did not choose, and its file in `--input`. Read the whole report. `references/measurements.md` tells what each lane S id measures. Before you write a new helper, read the M3 signature buckets in `sweep1.json`: an existing function can already do the job.

Check: each command exits 0. The report has 1 `## Lane` section for each chosen lane. Write down when the lane S header says that `--max-commits` cut the history or that the history evidence is weak.

### 3. Judge

Take the candidates in report order. For each candidate, choose exactly 1 outcome: extract fully, extract the core, split, deepen, simplify, leave as it is and record why, or flag for the human.

- The proposed outcome is a default, not an order. Read the code of each function before you decide.
- Read each number beside the size of the function and its rank in the file. Never use an absolute threshold as a verdict.
- `young-twin` is the most common `unify` reading. Its low priority is normal.
- An M4 `split` without history is a nomination. Static split detectors reach 19% to 28% precision.
- Co-change finds hidden coupling. It does not draw module boundaries. Do not move code between files only because of H6.
- A run of similar sibling functions or match arms is regular structure. "Leave" is a good outcome when a merge needs a flag or a callback.
- Do not cite language-level defect studies as a reason to refactor. The evidence is contested.
- Lane detail for each reading is in the lane references.

Write the name of the refactoring for each edit before you make it. The rerun in step 5 must show its effect.

Check: each candidate has 1 outcome, and each edit outcome has a refactoring name.

### 4. Edit

Make the smallest change that fits the outcome now. Do not prepare for a future change. Follow `references/functional-rules.md` for the shape of the new code. For a lane C fix, use the strategy of the metric in `references/complexity-metrics.md`.

Check: the diff touches only the target file, or only the files of a lane A outcome.

### 5. Verify

1. Build and type-check the project, for example `cargo check` and `cargo clippy`.
2. Run the tests of the project that cover the file.
3. Run `HC verify_tests_unchanged --repo . --base $(cat $WORK/base.txt)`. It exits 1 and names each test that changed. Undo that change, or flag it for the human.
4. Run the analyser of each chosen lane again, to new files (`a-after.json`, `sweep1-after.json`, `c-after.json`). Each edited candidate is gone, or its reading changed as the named refactoring said. Match candidates by type, function and item, not by id: ids renumber after an edit. A history reading (H2, H3, H6) stays until a commit holds the edit, so judge that edit by its shape evidence.
5. Lane S or lane C: `HC guard --before $WORK/before.rs --after <target> --scope <dir>... --out $WORK/guard.json`, after each edit. Lane A: the `pub` item count and each A5 count do not go up. Lane C: in at most 3 cycles, each `error` finding has a fix or a "leave" row that states a fact of the code.

Check: the build, the tests and `verify_tests_unchanged` pass, and each worse row has a decision.

### 6. Report

Write the decision log with the template in `references/decision-log.md`: 1 row for each candidate of each lane, with its lane, id, outcome, refactoring name, reason and evidence ids. Then run `HC report` again with the after files to `$WORK/report-after.md`. Name each chosen lane that did not run and why. For lane C, quote the 1 line that `LC doctor` printed when it exited 3. When `python3` is absent, no lane runs: send `BLOCKED:` to the orchestrator.

Check: the log has 1 row for each candidate, each reason cites at least 1 evidence id, and the report names each lane that did not run.

### 7. Teach

Write at most 5 general lessons to `$WORK/lessons.json` with `references/lessons.md`. Then:

```
LL check --lessons $WORK/lessons.json
LL render --lessons $WORK/lessons.json > $WORK/lessons-preview.md
horch rules import-lessons --lessons $WORK/lessons.json --candidates <file>
```

Give `--candidates` 1 time for the candidate file of each lane that ran: `$WORK/a.json`, `$WORK/sweep2.json`, `$WORK/c.json`. Add `--run <slug>` when the work is a ledger task. A proposal waits for the operator, so name its ids to the operator or the orchestrator in your report (`references/lessons.md`, "The rule store").

Each lesson names in `check` the lint, guard row or `horch rules` check that enforces it, or `none`. Merge with `LL merge` into an `AGENTS.md` only when the operator or the ticket says so. By default `LL merge` takes only lessons with `seen` 2 or more; the operator flag `--include-seen-once` overrides it (a design choice, not a research result).

Check: `LL check` exits 0, each lesson names no file, function or type of the project, and `import-lessons` prints 1 line `proposed <id>` or `skipped <id>: <reason>` for each lesson.

## References

- `references/lane-depth.md`, `references/lane-shape.md`, `references/lane-complexity.md`: commands, candidates, judgement and limits of each lane.
- `references/measurements.md`: the lane S ids M1 to M8 and H1 to H7, the readings, and the limits of the evidence.
- `references/functional-rules.md`: rules for the shape of edited Rust code, each with its evidence label.
- `references/complexity-metrics.md`: the 14 metrics of lane C and their strategies.
- `references/depth-categories.md`, `references/depth-rfc-template.md`: the dependency categories and the proposal template of lane A.
- `references/decision-log.md`, `references/lessons.md`: the log template and the lesson rules.
- `references/sources.md`: the source of each research delta and each number, marked read, cited from memory, not verified, findings only or unsourced.
