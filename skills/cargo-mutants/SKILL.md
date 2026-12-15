---
name: cargo-mutants
description: Use when running cargo-mutants on a Rust crate or workspace - choosing files or a diff, reading caught, missed, unviable and timeout results, setting up .cargo/mutants.toml, keeping a run short, and knowing which mutations the tool cannot generate and must be written by hand.
---

# cargo-mutants

`cargo-mutants` changes the source one mutation at a time, rebuilds, and runs the tests. It tells you which mutations no test noticed. It is a way to find weak tests, not a score to report.

The facts here were checked against version 27.1 (June 2026). Flags and defaults change between versions, and parts of the tool's own book lag behind it. Run `cargo mutants --version` and `cargo mutants --help` first, and trust the help text over this page. If the tool is not installed, say so and ask before you install anything.

For the method (the claim, the proof of a kill, triage), use `mutation-testing`. This skill is only the tool.

## When to use

- You have Rust code in scope and want the generic mutations done by machine.
- Someone asks what `missed`, `unviable` or `timeout` means for a run.
- A run is too slow, or reports survivors that look wrong.

## What the tool generates

- **A function body replaced by a value of its return type**: unit, 0, 1, -1, true, false, an empty or one-item collection, `None` and `Some(..)`, `Ok(..)`, `Default::default()`.
- **Binary operators swapped**: `==` and `!=`, `&&` and `||`, `<` `>` `<=` `>=` among themselves, arithmetic and bit operators.
- **Unary `-` and `!` deleted.**
- **A match arm deleted**, only when the match has a wildcard arm.
- **A match guard replaced** with true or false.
- **A struct literal field deleted**, only when the literal has a base such as `..Default::default()`.

## What it does not generate

Write these by hand when the design makes them likely (see `mutation-testing`, "Mutations to write by hand"):

- an `Err` result, unless `error_values` is configured (see below). By default a function that returns `Result` gets only `Ok` mutants.
- a deleted statement or a deleted call inside a body
- a removed `?`, or a swallowed error
- a changed literal or constant
- a forced `if` or `while` condition
- `..` swapped with `..=`, or `break` with `continue`
- a field left out of a struct literal that names every field
- an arm deleted from a match with no wildcard
- 2 arguments swapped
- anything inside a macro call, a `macro_rules!` body, generated code, a test, or an `unsafe fn`

Two more limits that cause false results:

- It does not evaluate `cfg`. Code for another platform is mutated anyway and shows as missed.
- It is not type-aware. Some mutants do not compile; they are reported as unviable and say nothing about the tests.

## Workflow

1. **List before you run.** `cargo mutants --list -f <file>` shows the mutants; add `--diff` to see each change. Check: the count is one you can afford. Each mutant costs an incremental build plus a test run.

2. **Scope the run.** Never start with a whole large workspace.
   - One file: `cargo mutants -f crates/core/src/store.rs`
   - Some functions: add `-F '<regex>'`, matched against the names that `--list` prints.
   - One crate: `cargo mutants -p <crate>`
   - A change: `git diff origin/main.. > change.diff`, then `cargo mutants --in-diff change.diff`. A diff that touches only tests gives no mutants.
   A glob with `/` in it matches from the root of the tree and must include `.rs`.

3. **Know which tests run.** By default only the tests of the mutated package run. If the tests that check a crate live in another crate, add `--test-workspace=true` or `--test-package <name>`, or the survivors are false.

4. **Run with few jobs, in a safe place.** The tests run mutated code (see Cautions). Before the run, check that the tests in scope write only under their own temp directories, and that `env | cut -d= -f1 | grep -iE 'token|secret|password|credential|api_key'` lists no real credential. Then run with `-j 2` or `-j 3` to start. Each job has its own build directory of several GB, and too many jobs cause false timeouts. On a shared machine, ask what the limit is. Check: no test in scope writes outside a temp directory, and no real credential is in the environment.

5. **Read the results.** They are in `mutants.out/`: `missed.txt`, `caught.txt`, `timeout.txt`, `unviable.txt`, a log per mutant in `logs/`, and `outcomes.json`.
   - **caught**: a test failed. Open the log for any kill you rely on: a kill by panic is not a check (see `test-oracle-audit`).
   - **missed**: no test failed. A missing test, an equivalent mutant, or an unproductive one. Triage each.
   - **unviable**: did not compile. Ignore, unless most mutants of a function are unviable.
   - **timeout**: the run was stopped. Usually a loop that no longer ends. Not a kill.
   Read `missed.txt` by function, strongest mutation first: a missed "replace the body with a default" matters more than a missed operator swap.

6. **Iterate, then confirm.** While you add tests, `--iterate` skips mutants that were caught before. Finish with one run without it. Check: the final numbers come from a full run of the scope.
   An `--in-diff` run is enough to review 1 change. Run the whole file, crate or workspace scope, not a diff, when you report how strong the tests of that scope are, and after a change to shared test helpers or fixtures, because that can weaken tests far from the diff.

7. **Report** the command, the tool version, and the counts of caught, missed, unviable and timeout, then one line per missed mutant with its class. Do not report a percentage alone.

## Configuration

Shared settings go in `.cargo/mutants.toml`:

```toml
error_values = ["::anyhow::anyhow!(\"mutated\")"]
exclude_globs = ["crates/*/src/generated/**/*.rs"]
exclude_re = ["impl Debug"]
profile = "mutants"
```

- `error_values` turns on `Err` mutants. Give the expression without `Err(...)`, and use the error type of the crate. Without it, error paths are not mutated at all.
- A `[profile.mutants]` in `Cargo.toml` that inherits `test` with `debug = "none"` shortens every build.
- `--timeout`, `--jobs`, `--baseline` and `--in-diff` have no config key; pass them on the command line.

To exclude one function, put `#[mutants::skip]` on it. That needs the `mutants` crate as a normal dependency, so check that the project accepts the dependency before you add it. Exclude a whole class with `exclude_re` in the config. Every exclusion carries its reason and is reviewed like code. "The test was hard to write" is not a reason.

More flags, the exit codes and the speed advice are in [references/cargo-mutants-reference.md](references/cargo-mutants-reference.md).

## Cautions

- **The tests run mutated code.** A mutant in a function that deletes or overwrites files can hit the wrong path. Run where that is safe, with tests that use their own temp directories, and never with real credentials in the environment.
- **A failing baseline stops everything** (exit code 4). Make the unmutated tests pass and stop flaking first. Flaky tests make the results meaningless.
- **Do not raise a timeout to hide a slow or flaky test.**
- **A diff run does not replace a full run.** A change in one place can weaken tests somewhere else.
- **`--in-place` mutates your working tree.** Do not use it in a checkout that holds uncommitted work, and it does not work with `--jobs`.
- **Add `mutants.out*/` to `.gitignore`**; never commit the output.
