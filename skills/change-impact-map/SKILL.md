---
name: change-impact-map
description: Use before a refactor or a risky change to code with weak tests, when you must know every use case and every effect of an area and where tests must go. Symptoms - "what can this break", unknown callers, global state, no tests near the change.
---

# Change impact map

This skill writes `impact-map.md` before any edit: the change points, every use case that reaches them, every effect of the change, and the places where tests can detect those effects. It is skill 1 of a family of 4 for safe refactoring. It also holds the entry procedure for the family. Sources: Working Effectively with Legacy Code (WELC), chapters 1 to 3, 11, 12, 16 and 17.

Words used here:

- **Change point**: a place in the code that the change edits.
- **Use case**: 1 path from an entry point (command, route, job, event, public function) to the area.
- **Effect**: a value or an action outside the change point that the change can alter.
- **Test point**: a place where a test can detect an effect (WELC: interception point).
- **Pinch point**: a test point where a few tests detect the effects of many change points.
- **Sensing**: the test can see an effect. **Separation**: the code runs in a test harness at all.

## When to use it, and when not

Use it:

- before a refactor, a bug fix or a feature in code with weak tests or none;
- when you cannot say what else the change can break;
- when the area has callers you have not seen, global state, or output that other programs read.

Do not use it:

- for new code that nothing calls yet: it adds no behavior to old code;
- when strong tests already cover the area and a mutation run shows that they fail on faults (see `mutation-testing`).

## Inputs

- The planned change, in words, or the area of code to change.
- Read access to the whole code base, with a text search and, if it exists, a language server or a compiler.
- Any docs that describe outside readers of the program's output.

## The procedure

### Step 0. The family procedure

Every change to code without good tests follows these 5 steps (WELC ch 2):

1. Find the change points and the test points. This skill.
2. Break the dependencies that stop a test at a test point. `seams-and-dependency-breaking`.
3. Write tests that pin the present behavior at the test points. `characterization-tests`.
4. Make the change and refactor under those tests. `safe-swap`.
5. Leave the tests in place with the change.

Do the steps in this order. Step 2 is the only step that edits code with no tests, so it uses small, mechanical edits only.

### Steps of this skill

1. **State the change.** Write it in 1 sentence. Name the kind: feature, bug fix, refactoring or optimization. For structure, behavior and resource use, write "moves" or "stays". Answer the 3 risk questions: which changes, how I know they are correct, how I know nothing else broke. Check: the sections Change and Invariant of the map are filled. Detail: `references/foundations.md`.
2. **List the change points.** Write each function, type, constant or file that the change edits, with an id (C1, C2). Include the place you remove behavior from and the place you add it to. Check: each change point names a file and a function. If you cannot name them, read `references/understanding-code.md` first.
3. **Find the use cases, backward.** For each change point, find its callers with find-references and call hierarchy, a compile probe, and a text search for the name in strings. Repeat for each caller until you reach entry points. Search the hidden callers: reflection, macros, code generation, string dispatch, dependency-injection containers, plugin registries, callbacks, serialized formats that another process or an older version reads. Hand off 1 deep path to `trace` when you need it. Check: each search is in "Searches run" with its count of hits. Detail: `references/use-case-inventory.md`. Addition (not in the book).
4. **Find the effects, forward.** From each change point, follow what it changes to each reader. Use the 3 channels of the book: return values, parameters mutated (or callbacks called), global and static data (WELC ch 11). Then check the added channels: files, databases, network, environment, stdout and stderr, exit codes, logs and telemetry, errors and panics, time, randomness, order of side effects, concurrency and timing, performance, serialized formats. Stop a chain at a language firewall only after you check its escape hatches. Check: each channel has an entry or "none" with a reason. Detail: `references/effect-analysis.md`.
5. **Write the effect sketch.** Write 1 line per arrow: `source -> target  [channel]`. End each chain at an exit or a test point. Check: each change point is the source of a line, and each chain ends. Format: `references/effect-analysis.md`, section 4.
6. **Choose the test points.** Mark each place on the sketch that a test can read. Drop the ones that see only new structure. Prefer the point with the fewest arrows from the change. Look for a pinch point that covers many change points. If there is no pinch point, take fewer change points at a time. Check: each use case has a test point. Detail: `references/pinch-points.md`.
7. **Write the need of each test point.** Try to run the code there in a scratch test. Write separation if it does not run, sensing if the test cannot see the effect, both, or none. Name the blocking line. Delete the scratch test. Check: each test point has 1 of the 4 words and a line.
8. **Rank the effects.** Rate the likelihood that the change alters each effect, and the cost if it breaks. Rank by both. Plan tests from the top. Check: each effect has a rank. Addition (not in the book).
9. **Plan the break checks.** For each change point, write a deliberate break (invert a condition, change a constant, return a default) and the test point that must fail for it. If tests exist, apply the break, run the test, confirm an assertion fails, and revert. If tests do not exist, leave the rows for `characterization-tests`. Check: each change point has a row, and the production diff is empty.
10. **Apply the stop rule** (below).
11. **Write the map.** Read `references/impact-map-template.md`, copy its template to `impact-map.md`, and fill each section. A short map keeps all 12 sections with fewer rows. Check: no section is missing, and each "none" has its reason after it.

## The output: `impact-map.md`

Write it beside the task's notes or in the location the task names. It has these sections, in this order:

1. Change
2. Invariant
3. Change points
4. Use cases
5. Effects by channel
6. Effect sketch
7. Test points and pinch points
8. Sensing and separation needs
9. Risk rank
10. Break checks for characterization-tests
11. Open risks
12. Searches run

Each section has content or "none" with a reason.

## The stop rule

Addition (not in the book). The map is complete when all of these are true:

- each change point has its callers listed, with the search that found them;
- each channel has an entry or "none" with a reason;
- each use case has a test point;
- each change point has a break check row;
- each unknown is in "Open risks": a search you could not run, a reader outside the code base, an effect with no test point.

Do not stop because the map feels long. Do not continue past this rule to polish it. If the map grows past what 1 set of tests can cover, split the change into smaller changes and map each one.

## Hand-offs

- `trace`: document 1 deep path from an entry point to a change point. Copy its result into "Use cases".
- `seams-and-dependency-breaking`: each test point with a need of sensing, separation or both.
- `characterization-tests`: the test points, the risk rank and the break check rows.
- `safe-swap`: the change itself, after the tests are green. Also the design notes and the debts in "Open risks".
- `mutation-testing`: to run many break checks, or to measure how well the tests sense the effects.
- `test-oracle-audit`: when tests exist near the area and you must judge whether they can fail.

This skill does not edit production code. A probe (a rename, a privacy change, a deliberate break) is reverted at once.

## Common failures

- Calling the change a bug fix and missing that it changes old behavior that other code reads.
- Checking return values only and missing mutated parameters and global data.
- Missing a caller: a subclass, another trait impl, a string lookup, a registry, a script.
- Trusting a firewall keyword (`&self`, `readonly`, `const`) without a check of its escape hatches.
- Choosing a test point that sees only the new structure, so a change to the old result passes.
- Choosing a far test point only because it is easy to reach. The chain of arrows becomes a long, unchecked claim.
- Looking for 1 pinch point for too many change points at once.
- Testing at 1 caller of a shared function when the callers use it in different ways.
- Leaving a channel empty instead of writing "none" with a reason. A reviewer cannot tell "checked" from "forgot".
- Leaving a probe in the code. Check the diff before you write the map.

## References

- `references/foundations.md`: read when you must classify the change, answer the 3 risk questions, or judge whether a test is fast enough.
- `references/use-case-inventory.md`: read at step 3, for the search commands in Rust and TypeScript, the hidden callers, and contracts across processes.
- `references/effect-analysis.md`: read at steps 4 and 5, for the channels, the firewalls of Rust and TypeScript, and the effect sketch format.
- `references/pinch-points.md`: read at steps 6 to 9, for test points, pinch points, sensing and separation, ranking and the break check.
- `references/understanding-code.md`: read when you cannot name the change points or the code makes no sense to you.
- `references/impact-map-template.md`: read when you write `impact-map.md`, for the template and a worked example.
