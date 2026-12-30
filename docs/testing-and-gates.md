# Testing and the gate

Every commit must pass the gate. This page tells you what the gate runs, how
to read a failure, and the rules for oracles, goldens and fakes.

## Run the gate

```bash
HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate
```

`just gate` runs `scripts/phase-gate.sh` (21 steps). It stops at the first failure and
prints `GATE GREEN` at the end. It runs the steps that your change can affect,
and prints `skipped:` for the others (see [What runs](#what-runs)).
`just gate --all` runs every step. On a quiet Mac that takes about 4 minutes, and
on a Mac with many workers it took 57.

The first line is a warning when the local `rustc` is not the version in
`rust-toolchain.toml`. CI uses that version, so a clippy result can differ. A
`rustc` from Homebrew ignores the file. The gate goes on. `rustup run` does not
help, because cargo then still starts the clippy of Homebrew. To run the clippy
of the pinned version, put its folder first on `PATH`:

```bash
PATH="$(dirname "$(rustup which rustc)"):$PATH" cargo clippy --workspace --all-targets -- -D warnings
```

Warning: never run the gate or a test under `git rebase -x`, or from a git
hook. Rebase first, then run the gate as its own command. On 2026-10-03 a gate
run under `git rebase -x` inherited `GIT_DIR`, and test fixtures that ran
`git init` and `git commit` wrote into the real repository. The gate script now
unsets every variable that aims git at a repository (`GIT_DIR`,
`GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_COMMON_DIR`, `GIT_OBJECT_DIRECTORY`,
`GIT_CONFIG*`, and the others in the list), including the numbered
`GIT_CONFIG_KEY_<n>` and `GIT_CONFIG_VALUE_<n>`. Each git child that horch
starts has the same variables removed (`REPO_ENV` in
`crates/horch-marketplace/src/git.rs`, 18 names plus the numbered pairs). That is a second line
of defence. Do not depend on it.

| # | step | a failure means | open first |
|---|---|---|---|
| 1 | `no_spec_todo` (`git grep` for an unresolved spec marker: the spec-todo token in any file, or a Markdown line that starts with a `PENDING:` placeholder) | a file holds an unresolved spec marker; the step prints each hit | the file and line in the output; close the marker |
| 2 | `comment_ban` (`scripts/comments/comment_lint.py check`) | a file holds more comment lines than `scripts/comments/baseline.json` allows; a file the baseline does not name may hold none ([ADR 0004](adr/0004-no-comments-in-code.md)) | the `file:line` list in the output; delete those comments. Never raise the baseline to pass |
| 3 | `dead_code` (`scripts/deadcode/dead_lint.py check`) | an item nothing uses, in a place the compiler does not judge: a `pub` item of a library crate, an item under `allow(dead_code)`, a script definition, a fixture, or a test file that no suite runs; or an entry of `scripts/deadcode/keep.json` that matches nothing ([ADR 0198](adr/0198-dead-code-the-compiler-cannot-see-fails-a-text-check.md)) | the `FAIL dead-lint:` lines; delete the item or give it a caller. Add it to `keep.json` only when it must stay unused, with the reason |
| 4 | `skill_evals` (`scripts/skill-evals/evals.py check`) | the content of a skill differs from `origin/main` and no evaluation record has its new digest; or a record breaks the format, leaves a gap in the numbers, or was edited or deleted (see [Evaluation records](#evaluation-records)) | the `FAIL skill-evals:` lines; evaluate the skill and write the record that the line names. A `pending:` line is not a failure |
| 5 | `scripts/check-changelog-fragments.sh` | `## Unreleased` in `CHANGELOG.md` is not empty, or a `changelog.d/` fragment breaks the format | the named file; rules in `changelog.d/README.md` |
| 6 | `cargo fmt --all --check` | the formatting differs | run `cargo fmt --all` |
| 7 | `cargo build --workspace --all-targets` | code or a test does not compile | the first `error[...]` in the output |
| 8 | `cargo build --workspace --bins` | a binary does not compile (the e2e tests need all of them) | the same |
| 9 | `cargo clippy --workspace --all-targets -- -D warnings` | a clippy warning; every warning is an error. CI runs this step in the job `test (ubuntu-latest, unit)` | the first `warning:` in the output |
| 10 | `cargo clippy --workspace --bins --release -- -D warnings` | a clippy warning in the release build only, for example in code that `cfg(debug_assertions)` hides from step 9; `just install` builds release | the first `warning:` in the output |
| 11 | `env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace` | a rustdoc warning, for example a public doc that links to a private or renamed item | the first `-->` location; make the link plain code or point it at the current item |
| 12 | `cargo test --workspace --no-fail-fast` | a test failed; every test runs, so read the summary at the end | the failing test file |
| 13 | `named_tests` (`cargo test` for each test that reads a changed file, when its crate does not run whole) | a test failed; the step runs every named test before it fails | the failing test file |
| 14 | `env HORCH_TEAMMATES_DIR=teammates cargo run --quiet --bin horch -- teammates --check` | a file in `teammates/` breaks a roster rule | the named teammate file; rules in `crates/horch-core/src/roster/validation.rs` |
| 15 | `scripts/check-req-coverage.sh` | a requirement ID has no test | the ID's requirement table in `docs/specs/` |
| 16 | `scripts/check-deps.sh` | a crate has a dependency that is not allowed, or `Cargo.lock` holds a package that no release target builds | the `Cargo.toml` you changed |
| 17 | `scripts/verify-telemetry-e2e.sh` | the hermetic telemetry story changed | `crates/horch-e2e/tests/scenario.rs` |
| 18 to 20 | `scripts/script-tests.sh other`, `skill-intake` and `app-recreate` (every suite that is not Rust: the Python tests of `scripts/` and of the skills that ship tests, and the `node --test` suite of the telemetry page; the Godot check tests also run the 4 GW9 gameplay scenarios headless when Godot is present) | a script test or a gameplay scenario failed. The slow suites run only when their files change (see [Slow script suites](#slow-script-suites)); if not, the step prints a `skipped:` line. When the hark engine tests run, `skills/hark/scripts/check_deps.py` checks the python of `HARK_PYTHON` (default the hark venv) for the base and `dev` packages of `skills/hark/engine/pyproject.toml`, before pytest starts. A gap prints 1 line `hark-deps-missing: <what> in <python>. Fix: <command>` and fails the step; with `CI` set, the same line is a `skipped:` line. The gate installs nothing. `scripts/script-tests.sh hark-deps` runs only this check; `crates/horch-core/tests/nfr.rs` (`script_tests_hark_step_*`) tests it | the failing suite in the output. A worker sends a `hark-deps-missing:` line to the orchestrator, which asks the operator before anyone runs the fix |
| 21 | `godot_skills` (the Python checks in `scripts/godot/`) | a Godot skill names an unknown engine API, a code block does not parse or compile, a cross-reference does not resolve, or a copied file has more failing blocks or deprecated names than `scripts/godot/copied-baseline.json` allows; the Godot and dotnet checks skip when those tools are absent | the first failing script in the output, then the named file in `skills/godot-*/` |

`HORCH_REQUIRE_GIT=1` and `HORCH_REQUIRE_SQLITE=1` turn a skip into a
failure. Without them, a test that cannot find `git` (for example in
`crates/horch-core/tests/vcs.rs`,
`crates/horch-marketplace/tests/marketplace.rs`, `crates/horch/tests/skills_cli.rs`,
`crates/horch-e2e/src/harness.rs`) or a working `sqlite3`
(`crates/horch-e2e/tests/fakes.rs`) returns early and passes. Always set
both on a development Mac.

## What runs

`scripts/affected.py` compares your change with a base and prints 1 line for
each suite: `run` or `skip`, the suite, its arguments and the reason. The gate
prints this table first. CI makes the same choice in the job `choose`
([ADR 0304](adr/0304-a-test-runs-only-when-something-that-it-checks-has-changed.md)).
To see the choice without the gate, run `python3 scripts/affected.py`.

| you change | what runs |
|---|---|
| Rust code of a crate | build, clippy, docs and all tests of that crate and of each crate that uses it, and the Windows build in CI. `horch-e2e` starts the built `horch`, so it follows each change of `horch` |
| a file in the `tests/` of a crate | that test file and clippy. A helper that other test files use runs the whole test target |
| `teammates/` | `horch-core` and each crate that uses it, with `horch-e2e` |
| `skills/`, `workflows/` | all of `horch-core` and `horch`, and the files of `horch-e2e` that name a skill or a workflow |
| `crates/horch/ui/`, `crates/horch/review-ui/` | all of `horch`, and the files of `horch-e2e` that name the page |
| another file that a test names, for example a doc or a script | the tests that name it |
| a script or its tests | the script suites that read it |
| any file | the text checks: steps 1 to 5 |
| `Cargo.lock`, the root `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, `ci.yml`, `phase-gate.sh`, `affected.py`, or a file that no rule knows | everything |

The base is the commit where your branch left the branch of its ledger run. The
script reads the name of that branch from yours, `<run branch>-T<n>-...`. For
another branch the base is the commit where it left `main`. `just gate <commit>`
names another base. Files that you did not commit count as changed.

A test must name the file that it reads as 1 string literal, for example
`"docs/architecture.md"`. The script does not find a path that the test builds
from parts.

A push to `main` runs everything. It runs nothing when the pull request ran
every suite on an equal tree and all of them passed: the job
`Every suite passed on the tree <tree>` of that pull request is the proof.

## Evaluation records

`eval-results/<skill>/ER-<nnn>.md` holds 1 evaluation of 1 skill.
[eval-results/README.md](../eval-results/README.md) has the format and says when
to run an evaluation. `scripts/skill-evals/evals.py check` compares the content of
each skill with the commit where the branch left `origin/main`. Name another
commit with `--base <ref>`. A change of `graph/` alone needs no record.

The check exits 2 when the checkout does not have the base, or has no common
commit with it: run `git fetch origin`. An old `origin/main` makes the check
compare too much, and a fetch corrects that too. The CI job `scripts` uses the
base `HEAD^1`. A manual run of the workflow has no such base:
it checks out the full history and compares with `origin/main`.

The digest is the `content_digest` of `crates/horch-core/src/skills/catalog.rs`,
written again in Python because the CI job `scripts` builds no Rust.
`tests/skills/skill-evals/` compares it with a value that horch printed, and with
the built `target/debug/horch` when that file exists, as it does in the gate. A
change of the Rust rule changes both.

## Slow script suites

`scripts/script-tests.sh` runs a slow suite only when a file that the suite
reads differs from the base ([ADR 0244](adr/0244-a-slow-script-suite-runs-only-when-its-files-change.md)).
The suites are `skill-intake`, `app-recreate`, `godot`, `resume`, `ddd` and the
hark engine. The file list of each suite is in the script. When a suite starts to
read a new file, add the file to its list.

The script finds each folder under `tests/skills/` that holds a `test_*.py`
file, and runs it as 1 suite. A new suite needs no line in the script. The
suite `tests/skills/<id>/` runs only when `skills/<id>/`, `tests/skills/<id>/`
or the runner differs from the base. When it reads another file, write the path
in `tests/skills/<id>/reads.txt`, 1 path on each line. A suite with no folder
`skills/<id>/` always runs. A file in a `fixtures/` folder is not a suite.
`scripts/deadcode/dead_lint.py check` fails on a test file that no suite runs,
for example `tests/skills/<id>/tool_test.py`.

The base is `SCRIPT_TESTS_BASE`, else the merge base with `main`. The gate and CI
set it to the base of `affected.py`. A base that git cannot read runs every suite. A change to `scripts/script-tests.sh` runs
every suite except the hark engine.
To run every suite in CI, start the `ci` workflow by hand.

CI runs the script as at most 3 parallel jobs: `scripts/script-tests.sh skill-intake`,
`app-recreate` and `other`. The choice leaves out a job whose files did not change. With no argument the script runs all 3 parts.

## Dependency scan in CI

The CI job `deny` runs `cargo deny check advisories sources` with the rules in
`deny.toml`. It fails when a crate in `Cargo.lock` has a RustSec advisory, or
comes from a source other than crates.io. The gate does not run it. In a pull
request it runs when `deny.toml` changes, or when everything runs.

Update the crate with `cargo update -p <crate>`. When no fixed version exists,
add 1 `ignore` entry with its reason to `deny.toml`. A new advisory can turn
the job red with no change in the repository, and no release starts while CI on
`main` is red ([ADR 0254](adr/0254-a-release-starts-only-after-ci-passes-on-the-tip-of-main.md)).

## Rust version

`rust-toolchain.toml` names the Rust version, and each `toolchain:` line in
`.github/workflows/` repeats it. A step of the CI job `scripts` fails when they
differ. Dependabot changes only the file: change the workflows on its branch.

## Optimisation level in CI

The CI `test` job has 2 parts for each OS. `integration` runs the `tests/`
targets with `CARGO_PROFILE_DEV_OPT_LEVEL=1`. Those tests start the debug
`horch` binary many times and wait for the CPU: on 2026-12-21 the
`run_board_api` tests used 192 s of CPU at level 0 and 51 s at level 1. `unit`
runs the unit and doc tests at level 0, because they gain less than the
optimised compile costs. Debug assertions and overflow checks stay on in both.

Each part runs the tests of the chosen crates with `--no-fail-fast`, and a red step does not skip
the doc tests or clippy, so 1 CI round shows every failure. The job `named-tests`
runs the tests that read a changed file on Linux, when their crate does not run
whole.

Only a push to `main` saves the build cache. Every pull request restores it. A
push that runs no suite saves none.

## Test threads in CI

The CI `test` job sets `RUST_TEST_THREADS=16`. Most tests wait on child
processes and timers, not on the CPU: with the libtest default of 1 thread
per core, a 4-core Linux runner was about 72 % idle during the test run. With
16 threads the same run takes about 25 % less time. 24 threads gave no
further gain. `just test-linux` uses the same value in a 4-CPU container (see
[live-checks/linux.md](live-checks/linux.md)).

The macOS integration tests use 4 threads. That number fits the size of the
runner, which has 3 cores and 7 GB of memory, and hides no bad test: every test
still runs. On 2026-12-29, 3 of 3 macOS runners that took the integration job of
1 pull request stopped answering at 16 threads. `main` passed at 16 threads on
the same day, so the thread count is the suspected cause, not a proven one.
While these tests run, the job uploads the artifacts
`macos-integration-trace-<n>` with the test log, the load and the memory of the
machine. They stay when the runner is lost.

A test that needs a quiet machine to pass is a bug in the test. Do not lower
the thread count to hide it.

## The app-recreate suite

`scripts/script-tests.sh` runs `tests/skills/app-recreate` with
`python3 -B scripts/skill-intake/run_recreate_tests.py --start tests/skills/app-recreate --jobs <n>`.
`--start` defaults to that folder. The runner finds the
same `test_*.py` files as `python3 -m unittest discover`, and runs each file
in its own `python3 -B -m unittest` process with its own `TMPDIR`. `--jobs`
sets the pool size (default 1 process per core) and `--timeout <s>`
sets the limit for 1 file (default 900 s, at most 86400 s; a value that is
not finite is refused). On SIGTERM the runner ends the process group of each
test file and removes its temporary folders.

`scripts/script-tests.sh` sets `--jobs` to a fifth of the CPUs, and to 4 at
least. `SCRIPT_TESTS_JOBS` sets another number. More processes do not make the
suite faster on macOS: on 32 cores the 29 `test_gap_*` files took 84 s with 6
processes and 113 s with 32, and the system time went from 145 s to 844 s.

The runner fails when a file fails, has an import error, runs 0 tests, ends by
a signal, or passes its time limit. It prints the full output of each failed
file, the 15 slowest files and the line `RESULT: PASS|FAIL <files> files,
<tests> tests, <s> s, jobs <n>`. A file that passes in the serial command but
fails in the runner depends on state from an earlier file, for example an
import order that hides an import cycle. Correct the cause in the module, not
in the test.

## Run the gate when many gates run

Ten full gates at once (load 40 on 18 cores) made each gate slow and flaky.
While you work, run only the tests you touch:

```bash
cargo test -p <crate> --test all <file>::
cargo clippy -p <crate>
rustfmt --check <files>
```

Each of `horch`, `horch-core` and `horch-e2e` builds its integration tests as
1 target, `all`. To run 1 file, use `cargo test -p <crate> --test all <file>::`.
A new `tests/*.rs` file needs a `mod` line in `tests/all.rs`. Without it, the
guard test `every_test_file_is_built` fails. In `horch-e2e`, the tests of
`horch ledger` are the folder `tests/taskledger/`, 1 file per subject. A new
file there needs a `mod` line in its `mod.rs`, and the same guard checks it.
`taskledger::<file>::` runs 1 file of the folder. A file with its own `[[test]]`
entry in `Cargo.toml`, such as `baseline_oracles` in `horch-core`, keeps
`--test <file>`.

In a ledger run (see [fleet-workflow.md](fleet-workflow.md)), a worker runs
only the tests it touches while it works. The `check` and `recheck` steps of
`horch ledger finish` run the task's gate. In shared-checkout mode, the
worker takes no gate slot.

The rest of this section applies to parallel worktree runs. Run `just gate`
once, just before you report ready. The slot wrapper `.worktrees/gate-slot.sh`
is an optional, operator-local script. It is git-ignored and absent from a
fresh clone. When it exists, it lets 3 gates run at a time (set
`GATE_SLOTS` to change the number). A slot is a directory in
`/tmp/horch-gate-slots` that holds the pid of its holder. A slot whose holder
is dead is reclaimed.

```bash
HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 .worktrees/gate-slot.sh just gate   # only if the script exists
```

`just verify` is an older, shorter check from the telemetry design (build,
test, coverage, telemetry e2e, deps, `rustfmt` on changed files, `teammates
--check`). Use `just gate` for a commit.

## Requirement coverage

`scripts/check-req-coverage.sh` reads every spec in `docs/specs/*.md`. A
row `| TEL-05 | ...` in a table whose second header cell is `Requirement` or
`Check` defines the ID `TEL-05`. Each defined ID needs at least 1 test whose
name starts with the lowercase ID: `tel_05_...`.

With no arguments the script checks every ID in every spec. The script fails
when `docs/specs/` has no spec or the specs define no ID. To check one ID, run
`scripts/check-req-coverage.sh TEL-05`.

When you add a requirement table to a spec, add the tests in the same
commit, or the gate fails.

## Dependencies

`scripts/check-deps.sh` holds the allowed direct dependencies of
`horch-core`, `horch` and `horch-marketplace`. Do not add a crate. No crate
speaks HTTP: a fetch runs the system `curl`, and the telemetry web server has
its own parser. No async runtime. If you think you need one, ask first
([ADR 0293](adr/0293-a-small-need-is-built-here-and-the-lockfile-holds-only-crates-that-a-release-builds.md)).

It also fails when `Cargo.lock` holds a package that no release target of
`release.yml` builds. Find the parent with `cargo tree -i <package>`.

## Oracles, goldens and fixtures

Oracles freeze the behavior that existed before the architecture refactor
(phase A0). Goldens freeze a rendered output. A diff in either means
user-visible behavior changed.

| location | what | test |
|---|---|---|
| `crates/horch-core/tests/oracles/launch/` | 1 launch argv/env/settings file per A0 teammate | `crates/horch-core/tests/baseline_oracles.rs` |
| `crates/horch-core/tests/oracles/skills/` | skill briefings per teammate and phase | `baseline_oracles.rs`, `skills_catalog/activation.rs` |
| `crates/horch-core/tests/oracles/routing/` | routing decisions per quota fixture | `baseline_oracles.rs` |
| `crates/horch-core/tests/oracles/ledgers/` | ledger reads | `baseline_oracles.rs` |
| `crates/horch/tests/oracles/` | `horch skills` and `horch sessions` output | `crates/horch/tests/baseline_cli.rs` |
| `crates/horch-core/tests/golden/` | rendered briefings and execpolicy files | `golden_prompts.rs` |
| `crates/horch-core/tests/fixtures/harness/` | launch snapshots from before the harness move | `crates/horch-core/tests/harness.rs` |

`arc_01_baseline_oracles_present` in `baseline_oracles.rs` counts the oracle
files. It holds the expected count of each folder, from `TEAMMATES_AT_A0` and
the other constants of that file.

## HORCH_BLESS

`HORCH_BLESS=1` makes a comparison test write its expected file instead of
comparing. The 5 files that read it behave in 2 ways:

| file | behavior under `HORCH_BLESS=1` |
|---|---|
| `crates/horch-core/tests/baseline_oracles.rs` | overwrites the oracle |
| `crates/horch/tests/baseline_cli.rs` | overwrites the oracle |
| `crates/horch-core/tests/run_board/ui_fixture.rs` | overwrites the run board JSON that the UI tests of `crates/horch` read |
| `crates/horch-core/tests/golden_prompts.rs` | overwrites the briefing goldens, not `execpolicy-*.txt` |
| `crates/horch-core/tests/harness.rs` | writes the fixture only when it is absent |

The rules:

- Do not bless to make a test pass. Bless only when your plan says that this
  output changes.
- Run 1 test name at a time: `HORCH_BLESS=1 cargo test -p horch-core --test baseline_oracles oracle_skills_match`.
  `cargo test` takes only 1 name filter.
- After you bless, run `git status` and `git diff --stat`. Only the files your
  plan names may change. Put the diff summary in your report.
- A new teammate gets no oracle file. A new launch oracle file makes
  `arc_01_baseline_oracles_present` fail, because it counts the files.
- The briefing goldens (`worker-*.txt`, `fleet-orchestrator.txt`,
  `orchestration-*.txt` in `crates/horch-core/tests/golden/`) hold the text
  of today. When you change a line in `teammates/_base/`, bless the matching
  test, for example `HORCH_BLESS=1 cargo test -p horch-core --test all every_worker_briefing_matches_its_golden`.
  Read the golden diff: it must show only your change. Add the reason to
  [ADR 0123](adr/0123-briefing-changes-carry-the-incident-that-caused-them.md)
  in the same commit. `{host}`, `{roster}` and `{idea_writers}` in a golden
  are values that the test fills in.
- The `execpolicy-*.txt` goldens have no bless. A new rule gets its own check
  in `execpolicy_blocks_are_unchanged`.

## Hermetic tests and fakes

Tests use no network, no real agent CLI and no herdr server. The fakes are
binaries in `crates/horch-e2e/src/bin/`:

| fake | stands in for |
|---|---|
| `fake-claude.rs` | `claude` |
| `fake-codex.rs` | `codex` |
| `fake-opencode.rs` | `opencode` |
| `fake-pi.rs` | `pi` |
| `fake-prime.rs` | `prime-agent` |
| `fake-antigravity.rs` | `agy` |
| `fake-herdr.rs` | `herdr` (panes, workspaces, state in a file) |
| `fake-hc.rs` | `hc` (`herdr-core` terminals, status, screen, shared `<state>/fake-hc.json`) |
| `fake-herdr-app.rs` | `herdr-app` (spaces, tabs, splits, window-closed state, shared `<state>/fake-hc.json`) |
| `fake-ollama.rs` | `ollama` |

`FAKES` in `crates/horch-e2e/src/harness.rs` maps each command name to its
fake. `Harness::new` links them into a temp `bin/` first on `PATH`. On unix
the link is a symlink to the built file in `target/`. A hard link made macOS
`syspolicyd` kill a fake with SIGKILL under load ("Malware rejection" in the
unified log), which showed as a flaky e2e test.
`HORCH_NOW` pins the clock (`crates/horch-core/src/clock.rs`). `HORCH_FAULT`
stops a process at a named point (`crates/horch-core/src/runtime/fault.rs`);
the e2e tests use it to test crash and resume.

`fake-hc` and `fake-herdr-app` share `<state>/fake-hc.json` under a directory
lock (`<state>/fake-hc.lock/`) and append calls to `<state>/fake-hc.log`.
`crates/horch-e2e/tests/pane_host_contract.rs` runs one `PaneHost` contract
suite against both `fake-herdr` and `fake-hc` + `fake-herdr-app` in the gate.
To verify the same windowless contract scenarios against a real isolated
`herdr-core` session (`HC_SESSION=horch-contract-<pid>` with scratch XDG
folders, stopped at the end without touching the operator's core), run
`HORCH_LIVE_HC=1 cargo test -p horch-e2e --test all pane_host_contract:: -- --ignored`.

## e2e gotchas

- Run `cargo build --workspace --bins` before `cargo test -p horch-e2e`. The
  e2e tests run the built `horch`; they do not rebuild it, so they can test a
  stale binary.
- Never write into a harness `bin/` entry. It can be a link to
  `target/debug/fake-*`, and a write changes the built fake. Use
  `Harness::write_bin`. `check_built_fakes` fails the test when a built fake
  changed. After a mistake, delete the damaged `target/debug/fake-*` and
  rebuild.
- `HORCH_E2E_KEEP=1` keeps a test's temp dir.
- macOS kills a copied system binary (exit 137). Symlink it instead.
- `sqlite3` reads an argument that starts with `-` as an option. Feed SQL on
  stdin.
- Use your own `CARGO_TARGET_DIR` per worktree or checkout (the default
  `target/` inside it is fine). Never share a target dir between checkouts.
  Warning: a shared target dir can embed the other checkout's `teammates/`
  and `skills/` without an error. Cargo gives `horch-core` the same build
  directory in every checkout, and it reruns `crates/horch-core/build.rs`
  only when a path that the last run named changes. Those paths are in the
  checkout that ran it last. `rerun-if-env-changed=CARGO_MANIFEST_DIR` does
  not help: cargo reads that variable from its own environment, where it is
  not set (reproduced with cargo 1.96 on 2026-10-06). After a build that used
  another checkout's target dir, run `touch crates/horch-core/build.rs` and
  build again.

## Run your own build on a copy of the ledger

Do this to look at real runs with a horch that you built, for example the Run
Board of `horch telemetry`.

1. Copy only the ledger, with `sqlite3 ~/.horch/ledger.sqlite3 ".backup
   <scratch>/ledger.sqlite3"`. Never copy the state folder: its pane registries
   make the copy look like a real install.
2. Set both `HORCH_LEDGER_DB` and `HORCH_STATE_DIR` to scratch paths on every
   command. A build in development can migrate the ledger that it opens.
3. Run only commands that read. `horch telemetry` starts no watchdog. Never run
   `horch ledger watch` on a copy: it can stop workers that the ledger names.
4. After the run, list the processes of your binary path with `ps`. Remove the
   scratch ledger, then stop each process by PID. Never use `pkill`.

A write on a copy starts no watchdog and prints the reason. The rule and its
limits are in
[ADR 0236](adr/0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md).

## Live checks (not in the gate)

A live check proves a claim against a real tool on the operator's Mac
(Unreal, Blender, Xcode, the harness CLIs, real telemetry, Linux). Each family has a script `scripts/live/<family>.sh` and a
tracked result file. [live-checks/README.md](live-checks/README.md) is the
index: how to run a check, the families, and the result-file format.

The checks below also run outside the gate:

| command | needs | checks |
|---|---|---|
| `horch smoke messaging` | a herdr server | the messaging primitives, 2 panes, no agents |
| `horch smoke fleet` | a herdr server | spawn, ledger, report, pane self-close with a fake agent |
| `horch smoke tile` | a herdr server | the tiler across 2 tabs |
| `just verify-perf` | time | the collector budgets over a 1 GB corpus (`nfr_02`) |
| `scripts/live/context.sh` | a Claude and a Codex login; part B a herdr server and the installed horch | windows, readers, canary, survival, round trips |

Run the smoke checks after a herdr upgrade. They spend no tokens.

## Read next

- [architecture.md](architecture.md) for the arch-scan rules.
- The recipes in [README.md](README.md#recipes): each one lists its tests.
