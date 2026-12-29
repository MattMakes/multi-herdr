---
name: safe-swap
description: Use when you add behavior to legacy code, restructure a large class or a long method, or replace an implementation, and the tests that pin the present behavior must pass unchanged at the end. Covers sprout and wrap, safe extraction, branch by abstraction, differential runs and cleanup.
---

# Safe swap

This skill makes the change itself: add behavior, restructure, or replace an implementation, while the tests that pin the present behavior stay unchanged and green. It is the last of 4 skills: `change-impact-map` finds what the change affects, `characterization-tests` pins it, `seams-and-dependency-breaking` gets code into a harness, and this skill changes the code. Chapter references are to Working Effectively with Legacy Code (WELC).

Words used here:

- **Characterization test**: a test that records what the code does now, bugs included.
- **Structure commit**: changes structure only. **Behavior commit**: changes behavior only. A commit is never both.
- **Call site**: the line in old code that calls the new code.
- **Switch**: 1 run-time setting that selects the old or the new implementation.

## When to use

- A feature must go into code that has no tests, or that you cannot test now.
- A large class or a long method must be split before or during a change.
- An implementation must be replaced: a new algorithm, a new library, a new subsystem.

Do not use it:

- When no impact map exists. Run `change-impact-map` first.
- When the area has no characterization tests and you can write them. Run `characterization-tests` first.
- For new code with no legacy around it. Use `tdd`.

## Inputs

- `impact-map.md` from `change-impact-map`: change points, effects, test points.
- The characterization tests and their coverage table from `characterization-tests`.
- The seams from `seams-and-dependency-breaking`, for each test point that needed one.
- The task: what must change, and what must stay the same.

## Procedure

1. **Gate.** Confirm the 3 inputs exist: an impact map, characterization tests that passed the stop rule of `characterization-tests`, and a harness for each test point. Record the commit where the tests last passed: it is the start commit. Check: the tests pass at the start commit. If the area cannot go under test now, use sprout or wrap only (step 4), and record each call site as untested.

2. **Choose the mode.**

   | The change | Mode | Read |
   |---|---|---|
   | New behavior that can be fresh code at 1 place | a. add next to old code | `references/sprout-and-wrap.md` |
   | New behavior inside code that runs in a test | a. test in place | `references/tdd-on-legacy.md` |
   | Split or clean code, behavior the same | b. restructure in place | `references/long-method.md`, `references/large-class.md`, `references/duplication.md` |
   | New implementation for the same behavior | c. replace (Addition) | `references/replace-implementation.md` |

   A change often uses more than 1 mode: restructure first (b) so the change fits, then add (a). Check: each step of your plan names its mode.

3. **Work in steps.** Each step is 1 structure commit or 1 behavior commit. Before each commit, build, run the tests, then print the whole diff with `git diff` and read it: a `--stat` list does not show if it mixes 2 kinds. Commit the step alone, before you start the next one. Check: the diff of a structure commit moves or renames code and changes no output; the diff of a behavior commit adds or changes behavior and moves nothing. If a diff mixes both, split it before you commit.

4. **Mode a.** Choose with the table at the end of `references/sprout-and-wrap.md`:
   - Sprout method or class when the new work runs in the middle of the old logic.
   - Wrap method or class when it runs fully before or after.
   - A method-level form when the type compiles in a harness, a class-level form when it does not.
   Write the new code test first with `tdd`: `tdd` covers only the sprouted or wrapped unit, which runs in a harness on its own. It does not cover the call line in untested code. Then close the call-site gap: a test through the source function, a test of the wrapper order, or a differential run. Check: a deliberate break of the call line fails a test, or the call site is recorded as untested with the reason.

5. **Mode b.** Extract with a trusted tool first. Without a tool, use tests; without tests, use the no-test techniques of `references/long-method.md` (extract small, low-coupling pieces, sensing variables). Extract to the current type first and move later. Extract small pieces and be ready to redo one. Find responsibilities with the read-only heuristics of `references/large-class.md` before you extract a class. Check: after each extraction, the 3-error checklist of `references/long-method.md` passes and all tests pass.

6. **Mode c (Addition).** Do these in order, with the commits of step 3:
   1. Put an abstraction in place under the tests and move callers to it. For 1 function, its signature is the abstraction: go to 2.
   2. Write the test of the new implementation: the cases of the characterization tests, called on its new name. Run it and see it fail, because that code does not exist yet.
   3. Write the new implementation beside the old one until that test passes (`tdd`). Leave the old one in use.
   4. Compare old and new (step 7).
   5. Cut over with 1 switch, old by default, and keep the old path as the rollback. For 1 function with no deployment, the switch is the commit that makes the old name call the new code.
   6. Delete the old path (step 10).

   Check: each step builds and passes the tests, with the switch in both positions if there is one.

7. **Equivalence (Addition).** Before the switch goes on, run a differential run of old against new on recorded, test and generated inputs (`references/differential-runs.md`). Compare return values, errors, side effects and their order, and output that a user or a parser reads. Check speed, memory and resources when the swap can change them. Check: each difference is triaged as a new bug, an old bug a caller depends on, an old bug to decide, or noise.

8. **Done rule.** Run the characterization tests. Run `git diff <start commit> -- '<characterization test file>'...`. If the tests sit in the same file as the code (a Rust `#[cfg(test)]` module), confirm that no hunk of `git diff <start commit> -- '<file>'` falls inside the test module. Check: the tests pass and the test diff is empty. A test edit that only follows a rename or a new signature, with each assertion and expected value the same, is allowed: list it in the swap log. A changed assertion or expected value means the behavior changed: stop, revert that change, and ask for a decision.

9. **Stored data and public API (Addition).** If the swap changes a stored format or a wire format, use expand, migrate, contract. If external callers depend on the API, add the new form, deprecate the old one, and remove it only in a major version. See `references/replace-implementation.md`.

10. **Remove code.** Before you delete, search the whole tree, with tests and config, for each name that will go, and keep the output as the no-caller proof (`references/cutover-and-cleanup.md`). Then delete the old path, the switch, sensing variables, prefixed names and temporary tests, or the dead code that the task names. Code with a caller outside the repository is not dead. In 2 cases, decide yourself and do not leave the item for somebody else:
   - **Only tests call it.** It is dead. Delete it together with each test that tests nothing else, and list those tests in the swap log: this is not a changed assertion of step 8. Keep it only when the project documents it as a test seam, or it is in the public interface of a library.
   - **A suppression hides it** (`allow(dead_code)`, an ignore entry of a linter). Delete the suppression together with the dead code. This applies the lint policy and does not change it. An item that only some builds use (a platform, a feature) gets its real condition instead. An item with a user that the tool cannot see keeps a suppression on that item only, with the reason.

   Check: each deleted item has its no-caller proof, and the build and all remaining tests pass. If you still doubt that an item is dead, keep it and name it in the swap log with the reason.

11. **Write `swap-log.md`** from the template below, next to `impact-map.md` or in the pull request description. A small swap gets the same log with fewer rows. Check: it names the start commit, and each commit since then has a row.

## Output

The swap log:

```text
# Swap log: <change>
Start commit: <sha>   Mode: a | b | c
## Steps
| # | Commit | Kind (structure/behavior) | What | Check run | Result |
## Call sites
| File:line | New code called | Covered by | Untested reason |
## Differences (mode c)
| Input | Old | New | Class | Decision |
## Temporary items
| Item | Removed in | No-caller proof |
## Debt left
- <item>: <why it stays>
## Characterization tests
Command: <cmd>   Result: <pass count>   Diff since start: empty
```

## Stop rule

Stop when all hold:

1. The characterization tests pass, and no assertion or expected value in them changed since the start commit.
2. Each new call site is covered by a test, or recorded as untested with a reason.
3. In mode c, the differential run has 0 unexplained differences, and the cutover is complete.
4. Each temporary item is deleted with a no-caller proof, or listed as debt with a reason.
5. Each commit is structure only or behavior only.

If a characterization test must change, stop at once. That is a behavior change, and it needs a decision.

## Hand-offs

- `change-impact-map`: before this skill, and again when the change grows past the map.
- `characterization-tests`: when the gate fails, or a new effect appears with no test.
- `seams-and-dependency-breaking`: when a type or function will not run in a harness.
- `tdd`: for every piece of new code.
- `mutation-testing`: to prove the characterization tests can fail on the lines you change. Use it before mode b or c on critical code.
- `test-oracle-audit`: when tests pass but you doubt they check anything (weak assertions, no assertion on the output).
- `trace`: when you need every caller and effect of a function before you delete or replace it.

## Common failures

- Add code now and plan the tests for later. The tests do not come.
- Sprout or wrap, then call the feature tested. The call site is not.
- A commit that moves code and changes behavior. Neither part can be reviewed.
- Reordering statements or renaming by hand during a tool-only pass. No tool checks it.
- An extracted chunk that reads a field with the same name as a local it should take as a parameter.
- A decorator that does not forward a default trait method or an inherited method. The inner behavior is skipped.
- Change an expected value in a characterization test to make it pass. That hides a behavior change.
- A switch read in many places, or a switch that is never removed.
- Delete an old function after a build passes, with callers by string, reflection or config still present.
- Fix an old bug inside a swap. Callers that depend on it break, and the swap is no longer a swap.

## References

- `references/sprout-and-wrap.md`: read when you add new code next to untested code, choose between sprout and wrap, or must close an untested call site. Also async and lock hazards.
- `references/tdd-on-legacy.md`: read when the type runs in a test and you add behavior in place, or add a variant (programming by difference, the substitution check, normalized hierarchies).
- `references/large-class.md`: read when a type has too many jobs: the responsibility heuristics, client-specific interfaces, extract class with and without tests.
- `references/long-method.md`: read when you split a long function: tool trust, manual extraction, the 3 errors a compiler misses, sensing variables, method objects, and the strategy rules.
- `references/duplication.md`: read when the same change must go into several copies, or after sprout and wrap leave copies.
- `references/replace-implementation.md`: read when you replace an implementation: branch by abstraction, strangler, the switch, stored data and wire formats, public API.
- `references/differential-runs.md`: read before a switch goes on, or to cover an untested call site: the compare harness, input sources, what counts as a difference, non-functional checks, shadow runs, triage.
- `references/cutover-and-cleanup.md`: read when you roll out, roll back, delete the old path, prove no caller is left, or measure progress on a large class or long method.
