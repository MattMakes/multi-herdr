---
name: humanize-code
description: Use when 1 Rust source file must become easier for a human to read by functional decomposition - merge true duplicates, split functions with 2 jobs, remove flags and forwarders - with deterministic shape and git-history measurements before any judgement.
---

# humanize-code

This skill makes 1 source file easier to read. Scripts measure the file and its history. You judge each candidate, edit, and verify. The scripts never edit source.

`code-standard` holds the code rules. Apply it to every edit. This skill adds only the method: measure, judge, edit, verify.

## Rules

- Similar text is a question, never an answer. History and effects decide what a candidate means.
- "Leave as it is and record why" is a good outcome. "Flag for the human" is a good outcome. Do not edit to make a candidate go away.
- Name the refactoring before the edit. Examples: "Extract Function", "Inline Function", "Split Phase", "Replace Flag Argument with Explicit Functions", "Remove Middle Man".
- Never edit a test to make it pass. A failing test means the edit changed behavior. Undo the edit or flag it.
- A worse guard row is a question, not a tool failure. Keep the change and write why in the decision log, or undo the change.
- Edit only the target file. Other files are the comparison population.

## Limits of version 1

- Rust only. The scripts read `.rs` files and no other language.
- Name-only resolution. A call counts for every function in scope with that name. Fan-in and callers can be too high.
- Direct effects only. A call to a function that has an effect does not add that effect to the caller.
- No code execution. The scripts mark pure pairs (H7) but run no differential test.
- 1 target file in each run. No baseline file, no CI gate, no hook.
- No measure of module depth, pattern conformance or the cost of the next addition.

## Setup

1. Resolve the script folder: run `horch skills path humanize-code`. In this file, `HC` means `python3 -I <that folder>/scripts/humanize_code.py`. In a Codex pane, run `horch skills path` as its own command first.
2. Choose a work folder `$WORK` that git does not track and that is outside the scope folders. Example: `target/humanize-code/` in a Cargo project.
3. Check: `HC --help` lists `scan`, `sweep1`, `sweep2`, `report` and `guard`.

Python 3 with the standard library is the only requirement. Every command exits 0 when it ran and 2 on a usage or input error, with 1 line on stderr. Output paths are relative to the git root.

## Procedure

### 1. Scope

Name 1 target file and the comparison scope: 1 or more folders, usually the crate's `src/`. When no target is given, rank the files of the scope:

```
HC scan --scope <dir>... [--top N] [--json]
```

`scan` counts `unify` pairs inside each file only. Then copy the target to `$WORK/before.rs`. The copy must end in `.rs`, because the scripts choose the language by the suffix.

Check: `$WORK/before.rs` exists and equals the target file.

### 2. First sweep: shape

```
HC sweep1 --file <target> --scope <dir>... --out $WORK/sweep1.json
```

Sweep 1 reads the working tree only. It measures M1 to M8 and writes candidates of 5 types: `unify`, `split`, `flag`, `entangled` and `pass_through`. Shape proposes. It does not decide.

Check: the command exits 0 and `$WORK/sweep1.json` has a `candidates` list.

### 3. Second sweep: evidence

Run sweep 2 before you edit. It reads the working tree, and it stops when a function of `sweep1.json` is gone.

```
HC sweep2 --sweep1 $WORK/sweep1.json --repo <git root> --out $WORK/sweep2.json [--max-commits N]
HC report --sweep2 $WORK/sweep2.json --out $WORK/report.md
```

`--max-commits` is 400 by default. Sweep 2 adds git history (H1 to H3, H6), effect relations (H4, H5) and a purity note (H7) to each candidate. It adds `hidden_partner` candidates, and it gives each candidate 1 reading from a fixed rule table. Read the whole report. `references/measurements.md` tells what each id measures and how to read a section.

Check: the report header states the commits read and if `--max-commits` cut a history. When it cut the target file, say so in the decision log.

### 4. Judge

Take the candidates in report order. Families of similar functions come first, then the numbered sections. For each candidate, choose exactly 1 outcome:

- extract fully;
- extract the common core and leave the differing effect at the edge;
- split;
- leave as it is and record why;
- flag for the human.

The proposed outcome of the reading is a default, not an order. Read the code of each function before you decide. A `battery-duck` pair looks the same and changes for different reasons: keep it apart, or extract only the pure core. A `young-twin` has no history evidence: judge it by M2 only, and prefer to leave it. A `two-shapes` split is weak: split only when you can name each part at once. Write the refactoring name for each edit before you make it.

Check: each candidate has 1 outcome, and each edit outcome has a refactoring name.

### 5. Edit

Make the smallest change that fits the outcome now. Do not prepare for a future change. Follow `references/functional-rules.md` for the shape of the new code: a pure core and an effectful edge, failures in the type, names on the page.

Check: the diff touches only the target file.

### 6. Verify

1. Build and type-check the project, for example `cargo check` and `cargo clippy`.
2. Run the tests of the project that cover the file. Never edit a test to make it pass.
3. Run `sweep1` again to a new output file. Each candidate that you edited is gone, or its reading changed when you run `sweep2` and `report` again.
4. Run the guard:

```
HC guard --before $WORK/before.rs --after <target> --scope <dir>... --out $WORK/guard.json
```

`guard` exits 1 when a row got worse, and prints 1 `worse:` line for each such row. For each worse row, keep the change and write why, or undo it and run step 6 again.

Check: the build and the tests pass, and each worse row has a decision.

### 7. Report

Write the decision log with the template in `references/decision-log.md`: 1 row for each candidate, with its id, type, reading, outcome, refactoring name, reason and evidence ids. Give the path of `before.rs`, the target file, the guard rows that are not `same`, and the 2 reports.

Check: the log has 1 row for each candidate of `sweep2.json`, and each reason cites at least 1 evidence id.

## References

- `references/measurements.md`: M1 to M8, H1 to H7, the readings, the guard rows, and how to read a report section.
- `references/functional-rules.md`: rules for the shape of the edited Rust code.
- `references/decision-log.md`: the template of the decision log.
