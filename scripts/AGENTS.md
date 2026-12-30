# scripts

## Purpose

The repository's scripts: the gate, the checks the gate runs, the live checks that run outside the gate, and the install and release scripts.

## Ownership

- `phase-gate.sh`: the gate, run by `just gate`. It prints 1 warning, and does not fail, when `rustc` is not the version in `rust-toolchain.toml`: a Homebrew `rustc` ignores that file
- `check-deps.sh`, `check-req-coverage.sh`, `check-changelog-fragments.sh`, `verify-telemetry-e2e.sh`: gate steps. `check-deps.sh` fails on a direct dependency that `nfr.rs` does not allow, and on a `Cargo.lock` package that no release target of `release.yml` builds. `check-changelog-fragments.sh` fails when `## Unreleased` in `CHANGELOG.md` is not empty or a `changelog.d/` fragment breaks the rules of `changelog.d/README.md`
- `script-tests.sh`: the runner of every test suite that is not Rust. The gate runs all of it. The CI job `scripts` runs its parts `other`, `skill-intake` and `app-recreate` in parallel
- `changelog/tests/`: the unit tests of `check-changelog-fragments.sh`, `release-prepare.sh`, `release-retry.sh` and the build steps of `release.yml`
- `comments/`: the comment lint, its baseline and its tests
- `deadcode/`: the dead-code check `dead_lint.py`, its reader of Rust items and uses `rust_uses.py`, its keep file `keep.json` and its tests
- `skill-evals/evals.py`: the check of the evaluation records in `eval-results/`, the path of the next record and the score trend. The gate and the CI job `scripts` run `check`. Its tests are in `tests/skills/skill-evals/`
- `godot/`: the checks of the `skills/godot-*` skills and their tests
- `skill-intake/tests/`: the tests of the `skill-intake` skill's tool
- `skill-intake/run_recreate_tests.py`: the parallel runner of every Python suite in `tests/skills/` and of `skill-intake/tests`, 1 process per test file. `script-tests.sh` calls it. Its tests are in `skill-intake/tests/`
- `skill-intake/.static-analysisrc.json`: an exact copy of `tests/skills/app-recreate/.static-analysisrc.json`. It relaxes only `scopeDepthRatio` for the runner. Change both copies together
- `live/`: 1 live check per family (`<family>.sh`)
- `live/workflows/`: the fixtures of the live workflow runs. `<name>/` is a seed project, the product that a workflow works on. `<name>.oracle/` is its checker: `seed.sh` prepares the project, `verify.sh` prints 1 `ORACLE <condition>: pass` or `ORACLE <condition>: fail <reason>` line per condition, and `selftest.sh` proves the checker with the seed, with `solution/` and with broken products. The parts that oracles share are in `green-web-app.oracle/lib/`
- `live/resume/`: `resume.py <run folder> --limit <minutes>` takes over a fire of `live/workflow.sh` whose `fire.py` got SIGKILL, for example to raise its limit. It rebuilds the memory of the script from `operator.jsonl`, the ledger and the transcript, and it types no text again. It refuses a run whose script lives and a run that has ended. `--limit` counts from the first start. When it fails, the fleet of the run still works, and a new start of `resume.py` goes on. It needs macOS: the birth time of `logs/herdr-server.log` is the start of the fire. `resume_test.py` needs the built `horch` and `fake-herdr`, and prints `SKIP` only in the CI job `scripts`. After a pass, a failed check or an exception it stops the processes whose `HOME` or `HORCH_STATE_DIR` is in the folder that it made, and removes the folder. Its tests are in `live/resume/tests/`
- `install.sh`, `install.ps1`, `release-prepare.sh`: install and release. `release-prepare.sh` validates the `changelog.d/` fragments, joins them under the new version in `CHANGELOG.md` and deletes them
- `release-retry.sh <run-id>`: re-runs the failed jobs of a `ci`, `auto-release` or `release` run while its only failure is a job that no runner took, up to 5 attempts. `release-retry.yml` runs it ([ADR 0267](../docs/adr/0267-a-release-waits-out-a-missing-macos-runner.md)). It needs `gh`
- `build-analyser.sh <out-dir>`: builds the complexity analyser of a release from the pinned commit of `MattMakes/skill-marketplace` and writes `complexity-sweep.tar.gz` and `complexity-sweep.zip`. `release.yml` runs it once and packs the result into every archive. It needs `git`, `node`, `npm` and `zip`
- `herdr-fleet`, `herdr-run`, `remove-zsh-fleet-function`: the launchers that `horch install` places, and the cleanup of the old zsh function
- `dev/overlap_check.py`: a developer tool

## Local Contracts

- `phase-gate.sh` unsets every `GIT_*` variable that can aim a git call at a repository. Keep that list equal to `REPO_ENV` in `crates/horch-marketplace/src/git.rs` ([ADR 0183](../docs/adr/0183-repository-scripts-pin-the-environment-that-git-and-horch-read.md))
- A script runs unchanged on macOS and on GNU hosts. macOS has no `timeout(1)`: bound a command with `perl -e 'alarm shift; exec @ARGV'` ([ADR 0184](../docs/adr/0184-scripts-run-unchanged-on-macos-and-gnu-hosts.md))
- Never raise `comments/baseline.json` or `godot/copied-baseline.json` to pass a check. Fix the file the check names
- Never add an entry to `deadcode/keep.json` to pass the check. Delete the item or give it a caller. An entry is for an item that must stay unused, and it states the reason. Remove an entry that `dead_lint.py` reports as matching nothing ([ADR 0198](../docs/adr/0198-dead-code-the-compiler-cannot-see-fails-a-text-check.md))
- Never edit or delete a record in `eval-results/` to pass `skill-evals/evals.py check`. Evaluate the skill and write the next record. `content_digest` in `evals.py` repeats `content_digest_dir` of `crates/horch-core/src/skills/catalog.rs`: change both together
- A test file that is not Rust (`test_*.py`, `*_test.py`, `*.test.mjs`) belongs to a suite that `script-tests.sh` lists. `dead_lint.py` fails on one that no suite runs
- `step_if_changed` in `script-tests.sh` names every file that a slow suite reads. Add a file to the list when the suite starts to read it ([ADR 0244](../docs/adr/0244-a-slow-script-suite-runs-only-when-its-files-change.md))
- `script-tests.sh` finds each folder under `tests/skills/` with a `test_*.py` file and runs it as a suite. A new skill suite adds no line to the script. It runs only when `skills/<id>/`, `tests/skills/<id>/` or a path in `tests/skills/<id>/reads.txt` changes, and always when no `skills/<id>/` exists. `dead_lint.py` reads the `find` pattern of the script: keep the form `find <folder> -name '<pattern>'`
- `script-tests.sh` runs the found suites, `skill-intake`, `app-recreate` and `ddd` with a fifth of the CPUs as parallel test files, and 4 at least. On macOS, more files at once multiply the system time of the file system calls, and `app-recreate` takes longer. `SCRIPT_TESTS_JOBS` sets another number. `HARK_TEST_JOBS` sets the number of the hark step
- A step of `script-tests.sh` writes no file under `skills/`: the build bundles every file there. A suite that starts child processes runs from a temporary copy, as the hark step does
- A release archive stays flat: the analyser goes in as the 1 file `complexity-sweep.tar.gz` (`.zip` on Windows), never as a folder ([ADR 0219](../docs/adr/0219-a-release-archive-carries-the-complexity-analyser-as-1-nested-archive.md)). To ship a newer analyser, change `COMMIT` in `build-analyser.sh`
- The gate never runs a live check. A live check prints `PASS`, `FAIL` or `SKIP` per step, and a missing tool is `SKIP`
- A live check writes only under `.worktrees/_scratch/live-<family>/`, never `/tmp`. A check that runs `horch` with its own `HORCH_STATE_DIR` sets `HORCH_DATA_DIR` too, or `horch` writes into the operator's data root
- A fire of `live/workflow.sh` writes in 2 more places. The horch state of the fire goes to `~/.local/state/hwf/`. The dated result goes to `docs/live-checks/workflows/`: `<id>.md`, or `trial.md` with `--trial`. The result holds the home folder as `~`, because the repository is public, and `--verify` and `--score` read both forms. Its run folders and locks are `_scratch/live-workflow-<id>/` and `_scratch/live-workflow-slots/`
- A fire of `live/workflow.sh` builds `horch`, and `ui-prop-tester` when a phase uses it, in the checkout before it looks for a program of the toolchain. It copies both into the `bin/` of the run. 1 lock in `target/` covers each build and its copy, because cargo can remove and write a binary again on a build that changes nothing. It looks on the `PATH` of the fire, and sets `ZDOTDIR` so that a login shell of the fire finds that `bin/` first. A fire with a stub builds no `horch`
- A fire judges the runs that hold a task with a workflow phase, and before the first such task the oldest run of the ledger. `Ledger` in `ledger.py` reads tasks, work, quota holds and the board of these runs only, so a run that `horch` adds, such as the one of the worktree steward after a restart, does not hold the fire open. Its tests are in `live/workflow/tests/`
- A fire that INT, TERM or HUP ends after it started its session appends a section with `Reason: stopped by hand` and `Verdict: fail`
- `live/workflow.sh --score <run folder>` judges an ended run again from its `fire.json`, ledger and logs. It starts nothing. A fault of the scoring is corrected this way, with no new paid fire. Keep the run folder and its state until the task of the fire has landed. It keeps each earlier section of the record, and the new section names the old verdict and each pass rule whose result changed, at the commit that it was scored with
- A new rule of a fire reads what the workflow names, not a list of workflow names: the accepting word of the final review comes from its `done_when`
- Rule 2 of a fire takes the primary and the fallback of a phase, and each member of `fan_out.team` of a fan-out phase. A kept run whose `fire.json` has no team takes it from the workflow of the checkout
- Rule 2 fails on each `horch ledger set-check`, on a waived Critical finding, on a waiver with no reason and on more than 1 waived finding in 1 task. 1 waived Important or Minor finding with a reason is no changed check. The severity comes from the sweep report of the task. The result lists each waiver with its text
- Rule 1 reads the heading of a reason without regard to letter case
- Rule 5 fails when a gate was released and the script sent no answer for its question or its demo. 1 answer covers each copy of a gate from a `fan_out` map. A gate of the first phase also takes an answer that says `From the request:` or `in the request` before its first quoted part, when the request or a file that it names holds each quoted part
- While the run of a fire has no task, an orchestrator whose turn ended and that stays idle for 30 s gets `fire.answers`, whatever the turn says, at most 2 times. The result lists each such turn as `intake question` with the input names of the workflow that it holds. After the first task, an unnamed question is a fault of rule 5
- The orchestrator can ask a gate question after the ledger holds the task and before the `[horch]` line reaches it. Such a question is no fault of rule 5 when the turn that answers the line asks the same text again
- A question of the orchestrator ends with `?`, or with `?` and then `I recommend ...`. A list item of a report is no question when prose follows the list, and neither that prose nor the line above the list asks for an answer
- When an active phase has the rule to ask before it lowers security or changes what the operator approved, a question about such a change gets the fixed answer to keep it. The result names the phases that permit the question, and it is no fault of rule 5
- A phase declares a choice in its `rule` as `QUESTION with the line "<first>, <second> or <last>?"`. While a task of that phase that is not finished has a worker question, a question of the orchestrator that names every option gets the first option. The result says that the script chose it against the others, and it is no fault of rule 5
- The pace limit of a fire is 1000, above any pace that a week can show, so no task of a fire waits for the pace. A Claude pool that is used up still holds a fire
- A fire whose Codex login does not work at the start turns the Codex pool off in its own state, so horch starts the Claude fallback of each Codex teammate, also while the Claude pool is tight. A Codex teammate with no fallback of its own is refused, and horch asks the orchestrator to move the task to the fallback of the phase
- The script answers a Codex sign-in question with "Switch them to Claude.", whatever else the question asks. Rule 5 does not count a line that names Codex and a sign-in or login, so a second question on the same line is not counted either
- A fire forgets the question that it waits on when work starts after the question, or starts again after it stopped
- A fire of `live/workflow.sh` ends after 600 minutes unless `--limit` names another time, and its last line shows the limit that it had
- A fire of `live/workflow.sh` never waits for hours. It ends `not started` (exit 6) when the orchestrator writes no transcript in 3 minutes or its pane is `blocked` at the start. The result holds no text of the screen, which can name the account: it gives the path of the raw log with the screen and the name of the question that the screen matched. It ends as stuck only when for 20 minutes no ledger event comes, the player types nothing and no session transcript of the fire grows (orchestrator, workers, subagents), and names the last question. A fire with an open operator hold names the newest one with its cause and time in place of a question. A question that the script cannot answer, with no worker at work, ends it after 5 minutes of the same quiet. A worker with an open question or BLOCKED is not at work. Each limit is 60 minutes while a command runs: of a live worker whose newest progress starts with `waiting:` and that has no open question, or of the orchestrator while the run is open. A command is a process under the agent that leads its own session, so a permanent helper of an agent does not count. `npm exec` never counts. The result names each command that was waited for. The player never answers a trust or permission question. `Codex: not available` in a result says that the Codex login did not work at the start of the fire
- `live/workflow.sh` has 20 slots. A 21st fire ends at once (exit 4) and names the 20 holders, and 1 fire of each engine runs at a time: `xcode`, `godot`, `blender` and `unreal` each have their own lock. A fire gets `PORT` 41001 to 41020 by its slot. Where a fixture or a variant of its oracle names the default port 8080, the fire seeds from a copy that names the slot port instead, so the program default, the README, the settings and `PORT` agree. A fixture names no other default port (`check_named_ports` in the self-test). While the 1-minute load average is above 4 for each core it starts no session: it holds its slot, says that it waits, has no time limit and reads the quota after the wait. 2 fires never write 1 result file: the second is refused, so 1 `--trial` fire runs at a time
- An oracle ends, prints a line for every condition and leaves no process, also when the product never answers, does not start or has a syntax error. Run a product through `bounded` (`common.sh`), `runBounded` (`bounded.mjs`) or `run_bounded` (`checks.py`): at the limit they stop the whole process tree. Give each HTTP request a limit. Turn each error into a `fail` line
- An oracle passes a condition only on proof. A failed command, an absent `seed` tag or an error with no text is a `fail`
- The seed project of an oracle holds no part of `solution/`, in its files or in its git history. The clone of `tiny-skill-import` also holds no file of the outside skill that the run imports
- `dead_lint.py` reads the oracles and skips the seed projects: a seed project is a product with its own tests and unused code, and no suite of this repository runs them
- A harness live check sends only dummy prompts on the operator's logins ([ADR 0177](../docs/adr/0177-harness-live-checks-send-only-dummy-prompts-on-the-operators-logins.md)). It never uses `ANTHROPIC_API_KEY`
- `skill-intake/tests/fixtures.f_repo` copies the repository files from `HEAD`, never from the working tree: commit a change of one of them first, then run the suite

## Work Guidance

- After a live check, append the dated result table to `docs/live-checks/<family>.md` and commit it. Keep the old tables
- The "Scripts and bundled skills" section of `docs/adr/README.md` lists the decisions for these scripts (0169 to 0194)

## Verification

- `scripts/check-changelog-fragments.sh`
- `scripts/live/workflows/<name>.oracle/selftest.sh` for a change to that oracle, and every self-test for a change to `green-web-app.oracle/lib/`. A missing program is `SKIP`
- `python3 scripts/comments/comment_lint.py check`, `python3 scripts/deadcode/dead_lint.py check` and `python3 scripts/skill-evals/evals.py check`
- `scripts/script-tests.sh` runs every suite, and a slow one only when its files change: `changelog/tests`, `comments/tests`, `deadcode/tests`, `godot/tests`, `skill-intake/tests`, the skill script tests, the `ddd` CLI tests (`tests/skills/ddd/`, `node --test`), the telemetry page tests, `live/workflow/tests/`, `live/resume/tests/` and the self-test of `live/hooks-codex/approve.py`. For 1 suite, run its line from that file
- `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate` for a change to `phase-gate.sh`

## Child KEYS Index

- None
