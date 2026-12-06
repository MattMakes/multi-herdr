# cargo-mutants reference

Checked against version 27.1.0 (released 2026-06-02), from the tool's command-line source, config source and book. Where the book and the help text disagree, the help text is right. Three places where the book was behind at that version: mutants run in a fixed order by default (`--shuffle` randomizes), list values from the command line are combined with the config's lists, and nextest is supported.

## Choosing what to mutate

| Flag | Meaning |
|---|---|
| `-f`, `--file GLOB` | only files that match. With `/` the glob matches from the tree root. It must match the `.rs` name. |
| `-e`, `--exclude GLOB` | leave these files out |
| `-F`, `--re REGEX` | only mutants whose name, as `--list` prints it, matches |
| `-E`, `--exclude-re REGEX` | leave these mutants out; applied after `--re` |
| `-p`, `--package NAME` | only this package |
| `--workspace` | every package |
| `-D`, `--in-diff FILE` | only mutants in lines that a diff file changes |
| `--iterate` | skip mutants that the last run caught or found unviable |
| `--error EXPR` | add `Err(EXPR)` mutants for functions that return `Result` |
| `--skip-calls NAMES` | do not mutate the arguments of these calls; `with_capacity` is skipped by default |

## Choosing which tests run

| Flag | Meaning |
|---|---|
| (default) | the tests of the mutated package only |
| `--test-workspace=true` | every test in the workspace |
| `--test-package NAME` | the tests of the named package |
| `--test-tool nextest` | run through nextest. It does not run doc tests, so a mutant that only a doc test catches shows as missed. |
| `-- <args>` | passed to `cargo test`; after a second `--`, to the test binary. `-- --all-targets` skips doc tests. |

## Running

| Flag | Meaning |
|---|---|
| `-j`, `--jobs N` | parallel jobs. Start at 2 or 3. Each has its own build directory. |
| `--shard K/N` | run one part of N; K counts from 0. Every shard must use the same arguments. |
| `--baseline run` or `skip` | run the unmutated tests first, or not |
| `-t`, `--timeout SECS` | test timeout per mutant |
| `--timeout-multiplier X` | timeout as a multiple of the baseline time |
| `--minimum-test-timeout SECS` | lower bound for the computed timeout |
| `--build-timeout SECS` | build timeout; none by default |
| `--in-place` | mutate the tree itself, not a copy. Not with `--jobs`. |
| `--profile NAME` | the cargo profile to build with |
| `--cap-lints=true` | stop `deny(warnings)` from making mutants unviable |
| `--list`, `--diff`, `--json` | print the mutants and do not run them |
| `--check` | build each mutant and do not test it |
| `--caught`, `--unviable` | also print these outcomes; by default only missed and timeout are printed |

The default test timeout is 5 times the baseline test time, with a floor of 20 seconds. With `--baseline=skip` or `--in-place` it is 300 seconds.

## Config keys in `.cargo/mutants.toml`

`additional_cargo_args`, `additional_cargo_test_args`, `all_features`, `build_timeout_multiplier`, `cap_lints`, `copy_target`, `copy_vcs`, `emit_diffs`, `error_values`, `examine_globs`, `examine_re`, `exclude_globs`, `exclude_re`, `features`, `gitignore`, `minimum_test_timeout`, `no_default_features`, `output`, `profile`, `sharding`, `skip_calls`, `skip_calls_defaults`, `test_package`, `test_tool`, `test_workspace`, `timeout_multiplier`.

There is no key for the timeout in seconds, the job count, the baseline or the diff. A scalar on the command line wins over the config; lists are combined. `--no-config` ignores the file, which is useful when you want one exact file and the config has `examine_globs`.

## Outcomes and exit codes

| Outcome | Meaning |
|---|---|
| caught | a test failed on the mutant |
| missed | no test failed |
| unviable | the mutant did not build |
| timeout | the tests were stopped |

| Exit code | Meaning |
|---|---|
| 0 | every viable mutant was caught |
| 1 | usage error |
| 2 | some mutants were missed |
| 3 | some tests timed out |
| 4 | the baseline tests failed |
| 5, 6 | the diff does not match the tree, or is not a valid diff |
| 70 | internal error |

## Output directory

`mutants.out/` holds `mutants.json` (every mutant, with its diff), `outcomes.json`, `caught.txt`, `missed.txt`, `timeout.txt`, `unviable.txt`, `diff/`, `logs/` (one log per mutant, and the baseline), `lock.json`, and `previously_caught.txt` after `--iterate`. The previous run moves to `mutants.out.old/`. The files are written as the run goes, so you can read `missed.txt` early.

## Skipping

- `#[mutants::skip]` on a function, an `impl`, a `trait` or a `mod`; `#![mutants::skip]` for a file. It needs the `mutants` crate as a normal dependency, not a dev-dependency.
- `#[cfg_attr(test, mutants::skip)]` also works: the tool does not evaluate the condition.
- The narrower `#[mutants::exclude_re("...")]` attribute was not yet released at 27.1.0. Check before you use it.

## Speed

- The cost is one incremental build and one test run per viable mutant. Anything that shortens the test run pays back once per mutant.
- Keep the default of testing only the mutated package when that is where the tests are.
- Skip doc tests with `-- --all-targets` when no doc test checks behaviour.
- Build with a profile without debug info.
- A faster linker helps, because every mutant links again.
- Do not pass `--no-fail-fast`: the first failing test is enough.
- Budget before you start. With a 5-minute test run, 1,000 mutants are about 83 hours on one job.

## In continuous integration

- A change: `git diff origin/<base>.. > change.diff`, then `cargo mutants --in-diff change.diff`.
- Everything, sharded: `cargo mutants --shard K/8 --baseline=skip --timeout 300 --in-place`, after a normal test job has passed, in a fresh checkout per shard. Aim for at least 10 mutants per shard.
- Keep `mutants.out/` as a build artefact.
- A missed mutant on a change is a review comment, not a failed build, until the team has decided otherwise.

## Other Rust tools

- `mutest-rs` works inside the compiler on a pinned nightly. It builds once for all mutants, runs only the tests that reach each one, and has operators that cargo-mutants lacks: deleting a call, replacing an argument or a call's value with a default, swapping `break` and `continue`, swapping `..` and `..=`.
- `universalmutator` rewrites source by regular expression and supports Rust. It is slow and not type-aware, but can produce statement deletions.
- `mutagen` has not been maintained since 2023.
