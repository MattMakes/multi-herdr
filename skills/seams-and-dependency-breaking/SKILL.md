---
name: seams-and-dependency-breaking
description: Use when a class, method or function cannot be built or run in a test harness, when a test cannot see an effect, or when a dependency blocks a test - a constructor, a parameter, a global, a static, a library, the clock, the file system, the network or a database.
---

# Seams and dependency breaking

This skill gets code into a test harness with no change to its behavior. It finds a seam, makes the smallest structure-only edit to open it, and records the debt that edit leaves. It is skill 3 of 4 in the safe-refactoring family: `change-impact-map`, `characterization-tests`, `seams-and-dependency-breaking`, `safe-swap`. It runs from inside `characterization-tests`, when a test cannot be written. Source: Working Effectively with Legacy Code (WELC), ch 4, 9, 10, 14, 15, 19, 23 and 25.

Words used here:

- **Test point**: a place where a test can detect an effect of the change.
- **Seam**: a place where behavior can change without an edit at that place. **Enabling point**: the place where you select the behavior.
- **Separation**: the code runs in the harness at all. **Sensing**: the test can see an effect.
- **Structure commit**: a commit that changes structure only. A commit never changes structure and behavior together.

## When to use it, and when not

Use it when:

- The test does not compile or link: a constructor or a parameter needs something you cannot build.
- The test runs but does harm or is slow: it sends mail, writes a real database, calls the network, or waits on the clock.
- The test runs but cannot see the effect: the method returns nothing and writes to another object.
- A global, a singleton, a static call or a library class blocks a fake.

Do not use it when:

- The code already runs in a harness and the test can see the effect. Go to `characterization-tests`.
- The task is a behavior change (use `safe-swap` or `tdd`) or a better design. These techniques make code testable, and some make it uglier for a while.

## Inputs

- A test point that does not run in a harness, from the impact map of `change-impact-map` or from `characterization-tests`.
- The build and test commands of the project, and the existing tests (even if they are few).
- The language and its test runner, including whether the runner runs tests in parallel.

## Procedure

1. **Try it.** Search the tests for a helper or fixture that already builds the inputs. Write the smallest test that builds the thing and calls it, with no assertion. Run it. Check: you have the first error message, or the test runs.
2. **Name the need.** Separation, sensing, or both. Check: 1 word, and 1 sentence about what the test must see.
3. **Diagnose the blocker.** Match the error to a row of the table below. Check: 1 row. If 2 rows match, fix the first error first.
4. **Choose the seam and the technique.** List the seams at the problem call: object, link or preprocessing, and the modern forms (trait or interface, generic, function value, module mock, `cfg`). First look for a seam that exists already: a parameter, a path or a program name the caller passes, a test hook on a global. If one fits, use it, skip steps 5 and 7, and still do step 6. Else take the first technique of the row. If it does not fit, follow [references/decision-tree.md](references/decision-tree.md). Prefer, in this order: no production edit; a new parameter with the real default; an override of 1 point; a structure move; test-only state (a setter, shared global); a build-level seam; Primitivize Parameter last. Check: you can name the technique, its enabling point, and 1 reason.
5. **Edit with the disciplines.** Follow the technique's procedure step by step, from the catalog file. Copy signatures and bodies, never retype them. Lean on the compiler to find every use. Do 1 break per structure commit, with no behavior change and no cleanup in it. Write down any second thing you notice and do not do it. Check: each changed line belongs to a step of the technique.
6. **Verify the break.** Build every configuration (test, release, each feature set). Run the existing tests. Read the full diff: it is mechanical. Run the new test from step 1: it now runs. Then make the fake return a wrong value and see the new test fail, and revert. Check: green build, same test count as before, a diff with no behavior edit, and 1 deliberate failure seen.
7. **Record the debt.** Add a row to the debt list: commit, technique, where, debt, exit move, guard. Check: the row exists, and the guard stops production from using a test-only setter or constructor.
8. **Return.** Go back to `characterization-tests` with the test point now open. After the tests exist and pass, pay the debt with the exit checklist of [references/debt-and-exit.md](references/debt-and-exit.md), 1 structure commit for each row. Check: each remaining row has a reason to stay.

### Blocker table

The last column names the reference file. "Catalog 1" and "Catalog 2" are the 2 `catalog-object-techniques` files.

| Blocker | First technique to try | File |
|---|---|---|
| Constructor creates an object the test cannot allow | Parameterize Constructor | Catalog 1 |
| Constructor creates many objects or a chain | Extract and Override Factory Method. C++: Supersede Instance Variable. No inheritance: Parameterize Constructor | Catalog 1 |
| Parameter hard to build, not used on the path | Pass Null (or a fake that fails on use) | Catalog 1 |
| Parameter hard to build and used | Extract Interface on the direct type. Cannot edit it: Adapt Parameter | Catalog 1 |
| 1 call to a global or static function | Extract and Override Call, or a function field | Catalog 2 |
| Many uses of 1 global, or a singleton | Replace Global Reference with Getter. Singleton: Introduce Static Setter | Catalog 2 |
| Static utility methods | Introduce Instance Delegator | Catalog 2 |
| Hidden effect: returns nothing, writes elsewhere | Extract command and query methods, then fake them | Catalog 2 |
| Private method | Test through a public method | decision-tree |
| Class too hard to build, method does not need it | Expose Static Method, else Break Out Method Object | Catalog 2 |
| Build, include or link problem. Procedural code | Link Substitution, function pointer, preprocessing seam | catalog-build-and-procedural |
| Library or API you cannot edit | Thin wrapper, Skin and Wrap, Responsibility-Based Extraction | libraries |
| Hidden input: time, randomness, environment, files, process, network, database | A parameter with the real source as default. A program path the caller passes is a seam already | hidden-inputs |

Rust has no inheritance and TypeScript has structural types and module mocks. Before step 5 in those languages, read [references/rust.md](references/rust.md) or [references/typescript.md](references/typescript.md).

## Output

1. 1 structure commit for each break. The message names the technique and the enabling point, for example "Parameterize Constructor: Checker takes its receiver".
2. The new test from step 1, committed with the first characterization test that uses it, not in the structure commit.
3. The debt list, in the pull request or the task notes, with the columns of step 7. Example row: `a1b2c3d` | Parameterize Constructor | `Checker::with_receiver` | second constructor | callers pass the receiver | none.
4. The evidence of step 6 for each break: the commands, the test counts before and after, and the deliberate failure.

## Stop rule

Stop breaking dependencies when the test point runs in the harness and the test can see the effect it needs. Do not break more than that test point needs. Stop and report to the person who gave the task, with the blocker and the options you tried, when:

- The only technique that fits changes behavior (Extract and Override Getter moves a side effect in time, Adapt Parameter changes a type) and you cannot show that the change is safe.
- The break needs a structure commit wider than about 1 class or 1 module, with no test to protect it.
- A global seam is the only option, tests run in parallel, and you cannot make the seam local to 1 test or run those tests serially.

## Hand-offs

- `change-impact-map` gives the test points. When the break shows an effect the map does not have, report it back to the map.
- `characterization-tests` writes the tests once the test point is open. This skill returns there at step 8.
- `safe-swap` makes the behavior change after the tests exist. It must not start while a break is uncommitted.
- `mutation-testing` proves the new tests can fail. `test-oracle-audit` reviews a fake or a test for an assertion that cannot fail.
- `trace` follows a call path when you cannot find where a dependency is created.
- `tdd` writes new code test-first, for example a new function that holds logic pulled out of a dependency.

## Common failures

- Editing the problem line to make the test pass. The code under test must be the same text in production and in the test.
- A structure commit that also fixes a bug or tidies code. Split it.
- Trusting a clean build: inheritance, a trait method in scope, `any`, casts, reflection and an inactive `#[cfg]` hide uses.
- A fake for an "ask" call that returns a default value and sends the code down a different path.
- An override that removes the behavior the test meant to check.
- An overridable method called from a constructor: in C++ the override does not run, in Java-like languages and TypeScript it runs before the subclass fields are set.
- A static setter or a module-level override that leaks between parallel tests.
- Test-only setters that production starts to call, or debt that stays, because nobody recorded it with a guard.

## References

- [references/seam-model.md](references/seam-model.md): read when you must find the seams at a call, name the enabling point, or choose between seam types.
- [references/decision-tree.md](references/decision-tree.md): read when the first technique of the blocker table does not fit, or when 2 blockers interact.
- [references/catalog-object-techniques-1.md](references/catalog-object-techniques-1.md): read when the blocker is a constructor or a parameter. Full procedures, safety, limits and debt.
- [references/catalog-object-techniques-2.md](references/catalog-object-techniques-2.md): read when the blocker is a global, a static, a singleton, a hidden effect or a class too hard to build.
- [references/catalog-build-and-procedural.md](references/catalog-build-and-procedural.md): read when the code is procedural, or the fix is in the build, the linker, the preprocessor or the run time.
- [references/rust.md](references/rust.md): read before any break in Rust. Compiled examples for each technique family.
- [references/typescript.md](references/typescript.md): read before any break in TypeScript. Structural fakes, default parameters, module mocks, `this`.
- [references/hidden-inputs.md](references/hidden-inputs.md): read when the blocker is time, randomness, environment, files, a subprocess, the network, a database, async code, or a global seam under parallel tests.
- [references/libraries.md](references/libraries.md): read when the dependency is a library or an API you cannot edit, or when a fake needs a contract test.
- [references/safe-edit-disciplines.md](references/safe-edit-disciplines.md): read before your first break, and when you use a refactoring tool.
- [references/debt-and-exit.md](references/debt-and-exit.md): read when you record debt at step 7, and when the tests exist and you pay the debt at step 8.
