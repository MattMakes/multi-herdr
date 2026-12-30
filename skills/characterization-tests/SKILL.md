---
name: characterization-tests
description: Use when code must be pinned by tests before a refactor or a rewrite, when nobody knows what the code is supposed to do, or when existing tests do not cover the lines a change will touch. Records present behavior, bugs included, and proves each change point is caught.
---

# Characterization tests

A characterization test records what the code does now, bugs included, and fails when a later edit changes it. This skill writes those tests for 1 planned change and proves they catch its mistakes. It is skill 2 of 4 in the safe-refactoring family: `change-impact-map` gives the test points, this skill pins them, `seams-and-dependency-breaking` gets stuck code into a harness, and `safe-swap` makes the change under these tests. Source: Working Effectively with Legacy Code, chapter 13 (WELC ch 13), plus marked additions.

Words used here:

- **change point**: a place that the change edits. **effect**: a value or an action outside the change point that the change can alter.
- **test point**: a place where a test can detect an effect. **pinch point**: a test point that detects the effects of many change points.
- **structure commit**: changes structure only. **behavior commit**: changes behavior only. A commit is never both.

## When to use it, and when not

Use it:

- before a refactor, a move or a rewrite of code with few or no tests.
- when nobody can say what the code should do, and users depend on what it does.
- when tests exist but do not run the lines the change will touch.
- before new code calls an existing function that has no tests.

Do not use it:

- for new behavior. Use `tdd`: there the expected value comes from the requirement.
- to judge tests that exist already. Use `test-oracle-audit`.
- to hunt for bugs. A characterization test pins a bug; it does not fix it.

## Inputs

- `impact-map.md` from `change-impact-map`: change points, use cases, ranked effects, test points, pinch points. With no map, run `change-impact-map` first.
- The planned change, as a list of edits.
- The test command of the project, and its rules on dependencies, comments and dead code. Obey them and `code-standard` in all test code.

## Procedure

1. **Take the test points and effects from `impact-map.md`.** Check: you can list each test point and the effects it must detect.
2. **Choose the level for each test point.** A unit test of 1 function, or a golden master (a recorded whole output) at a pinch point. Addition (not in the book). Check: each test point has a level and a reason. Golden master: [references/golden-master.md](references/golden-master.md).
3. **Get the code into a harness.** Call it from a test with the simplest setup. Reuse the fixture helpers of the existing tests. A private function: test it from a test module in the same file (Rust `#[cfg(test)] mod tests`), or through its nearest public caller; do not make it public for the test. If it does not compile, construct or run there, use `seams-and-dependency-breaking`, then come back. Check: 1 test calls the code and runs in under 10 seconds.
4. **Make the output deterministic first.** Inject or scrub time, random values, ids, map order, paths and thread order. Addition (not in the book). Check: 2 runs give identical output. Detail: [references/nondeterminism.md](references/nondeterminism.md).
5. **Run the record loop.** For each case:
   1. Write an assertion with a value you know is wrong, such as `"zzz"`.
   2. Run it. It must fail at that assertion.
   3. Copy the actual value from the failure into the test.
   4. Run it. It passes.
   5. Name the test for the fact it records, for example `zero_quantity_renders_empty_string`.
   Never write the value you believe is right. Check: each expected value came from a failure message or a recorded file. Detail: [references/record-loop.md](references/record-loop.md).
6. **Widen the cases.** Read the code; this is not black-box testing.
   - Method Use Rule: before new code calls an untested function, pin it.
   - Heuristics for a type: its simplest use, tangled logic, what can go wrong, extreme inputs, invariants.
   - Each comparison with a constant or a threshold: the value at the boundary and 1 step past it on each side. Each fallback (`unwrap_or`, `??`, a default arm): an input that reaches it.
   - Each branch the change touches must run in a test. Prove it with a coverage tool or a temporary `panic!` or `throw` in the branch.
   - Each conversion on the changed path (float to integer, narrowing, sign) gets an input that the conversion alters.
   - Where you cannot see inside, add a sensing variable (a test-only probe).
   Check: each changed line runs in a test.
7. **Pin the whole behavior surface.** Return values, mutated inputs and state, files, database rows, network requests, logs that a consumer reads, error types and messages, panics and exceptions, exit codes, and limits on time and resources. Addition (not in the book). Check: each item is pinned, not observable, or listed with a reason. Detail: [references/behavior-surface.md](references/behavior-surface.md).
8. **Handle bugs found.** Keep the test with the actual value. Prefix its name with `suspicious_`. Do not skip it. Report it with the input and the output. Never fix it in a structure commit. In code that never ran in production, fix it later in its own behavior commit. In deployed code, the owner decides first, because callers can depend on the bug. Check: a search for `suspicious` lists each report.
9. **Apply the stop rule.** Stop when each changed line runs in a test, and a deliberate break of each change point fails a test at an assertion. A crash or a timeout does not count. If you cannot reach this, make the planned change smaller. Check: a break log per change point. Detail: [references/stop-rule-and-coverage.md](references/stop-rule-and-coverage.md).
10. **Write the coverage table.** Use the 7 columns of the table under Output. Write 1 row per use case and per ranked effect of the map, with the exact name of the test that pins it and its level. A row with no test gives the reason in Status. Put the table in your final message or in the pull request. Check: no row of the map is missing, and no cell is empty.
11. **Review the diff.** Stage the files of the commit, print the whole staged change with `git diff --cached`, and read it. A `--stat` list does not show a fault that stayed in a file. Remove every temporary fault. Check: you read each hunk, after the last deliberate break.
12. **Commit.** A characterization commit holds test code and test data only: test files, golden files, and test modules inside source files. Production edits for seams or probes go in their own structure commits. Check: the diff of production files is empty, or holds only the reviewed structure change.
13. **After the change, run the life cycle.** Start when the done rule of `safe-swap` passed. If your task ends at step 12, name step 13 as open in your report, for the worker who makes the change. Sort each test: keep as specification, rewrite at a better level, or delete with evidence. A changed snapshot is a behavior change that needs a decision, never a blind update. Detail: [references/life-cycle.md](references/life-cycle.md).

You work alone, so a check replaces a second reviewer: run the tests after each step, make a deliberate break before you trust a test, and read the diff before each commit.

## Output

1. Characterization tests in the project's test layout, named for the facts they record. Layout and fakes: [references/test-code.md](references/test-code.md).
2. Golden files, if any, next to their tests, with scrubbed unstable parts.
3. A coverage table in the report or the pull request:

```markdown
| Map id | Use case or effect | Rank | Test | Level | Break check | Status |
|---|---|---|---|---|---|---|
| E3 | total is truncated, not rounded | high | `seven_items_at_ten_percent_truncates_to_12593` | unit | `trunc` to `round`: test failed | pinned |
| E5 | log line `exported N rows` | low | none | none | none | not pinned: no consumer reads it |
```

Below it: the commands you ran and their results, the coverage evidence, each suspicious behavior and who got the report, each nondeterminism source and how you handled it, and what you did not check.

## Stop rule

Stop when all 3 are true:

1. Each line that the planned change edits runs in at least 1 test.
2. A deliberate break of each change point fails a test at an assertion about that behavior.
3. The coverage table has a row for each use case and each ranked effect of the map.

If a change point stays undetected after 3 honest attempts, do not make the change as planned. Make it smaller, or change the code in a different way, and report the gap. When the plan changes, run the stop rule again.

## Hand-offs

- `change-impact-map`: no map, or you found an effect the map lacks. Add it to the map.
- `seams-and-dependency-breaking`: the code does not run in a harness, or a value cannot be sensed. It also holds the edit disciplines for edits made before tests exist, and the checks for automated refactoring tools.
- `safe-swap`: the tests are complete. It makes the change and keeps these tests green and unchanged.
- `mutation-testing`: proof of each test with more mutations than the stop rule's breaks.
- `test-oracle-audit`: find characterization tests whose assertions are too weak to fail.
- `tdd`: new behavior after the refactor.

## Common failures

- Expected values typed from belief, not copied from a failure. The test then specifies intent and is no record.
- A test that passes when its branch does not run. Prove each branch with a coverage tool or a temporary fault.
- An input that hides a conversion: a whole number through a float-to-integer cast. A change from truncation to rounding then passes.
- A bug "fixed" during characterization or during the refactor. A deployed caller can depend on it.
- A suspicious test skipped or ignored. It no longer protects the behavior.
- A snapshot updated blindly after a refactor. The update erases the protection.
- Mocks that pin internal calls. The refactor fails them while the outcome stays the same.
- Output with a clock, an id or hash order recorded as is. The test is flaky.
- No stop rule, so the work never ends; or a stop by feeling, so a change point stays unpinned.
- A sensing variable or a temporary fault left in production code.

## References

- [references/record-loop.md](references/record-loop.md): read when you write the first tests, choose cases, prove a branch runs, choose inputs for a conversion, add a sensing variable or find a bug.
- [references/golden-master.md](references/golden-master.md): read when you pin a large output at a pinch point, need a golden file with no snapshot library, scrub output, take inputs from production data, or compare old and new code with generated inputs.
- [references/nondeterminism.md](references/nondeterminism.md): read when output changes between runs, the code uses time, randomness, ids, threads or async work, or a test is flaky.
- [references/behavior-surface.md](references/behavior-surface.md): read when the code has side effects, errors, panics, exit codes, or limits on time or resources.
- [references/stop-rule-and-coverage.md](references/stop-rule-and-coverage.md): read when you decide whether to stop, plan the deliberate breaks, or write the coverage table.
- [references/test-code.md](references/test-code.md): read when you set up the harness, write a fake, name or place tests, or the test run is too slow.
- [references/life-cycle.md](references/life-cycle.md): read after the change, to keep, rewrite or delete each test, resolve a suspicious test, or update a snapshot.
