# horch-core tests

## Purpose

The integration tests of `horch-core`: behavior tests per module, the scans that enforce architecture rules, and the frozen oracles, goldens and fixtures.

## Ownership

- `arch_scan.rs`, `architecture_doc.rs`, `command_templates.rs`, `skills_catalog.rs`, `w4_145_build_script_pins.rs`, `w5_status_words_scan.rs`: scans of the source tree and the build
- `skills_catalog/`: the tests of `skills_catalog.rs` by subject: `budget.rs`, `activation.rs`, `operator_skills.rs`, `books.rs`. `skills_catalog.rs` keeps the catalog tests and the shared helpers. `not_text_only/<id>.txt` lists the files of 1 skill that are not `.md` or `.txt`: 1 path per line, or `*` for every file. A new skill adds its own file there and edits no shared list. 3 parts must stay in `skills_catalog.rs` because Python reads that file: `REPO_ORIGINAL` (`skills/skill-intake/scripts/intakelib/repo_install.py` writes new ids into it, and nothing else adds one), the `MAX_SKILL_*` limits and the licence names in `skills_bundled_no_licence_files` (`scripts/skill-intake/tests/test_repo_rules.py`)
- `w3_finish_steps/`: the tests of `w3_finish_steps.rs` by finish step: `land.rs` (with cleanup), `complexity.rs`, `pr.rs`, `code_sweep.rs`, `worktrees.rs`, and `done_after_land.rs` (commits that `done` refuses). `w3_finish_steps.rs` keeps `World`, the shared helpers and the tests of step order and of `done`
- `oracles/`: behavior captured before the architecture refactor (launch, skills, routing, ledgers), read by `baseline_oracles.rs`
- `golden/`: rendered briefings and execpolicy files, read by `golden_prompts.rs`
- `skill_graph/`: the skill graph tests, 1 file per area. `mod.rs` holds the fixture and the shared helpers, `golden.rs` the loader of the golden query set
- `fixtures/`: inputs per area (`harness`, `telemetry`, `roster`, `usage`, and others). `skill_search/` holds the benchmark titles (`tickets.tsv`) and the start-together queries (`start_together.tsv`), each row marked as a tuning row or as `holdout` (a `holdout` row reports a number and never guides a change), the golden query set (`golden.tsv`) and the frozen top 5 of the old search for each golden query (`before.tsv`). `before.tsv` is for the before-and-after report only: no test compares the current ranking with it. `well_known_names.tsv` holds the usual names of subjects, each with its skill and the place it must reach. A row that the search cannot find keeps its reason in the column `open`, and a test fails when that row is found. `workflow_search/requests.tsv` holds plain requests of a person, each with its workflow, and marks its rows as tuning or `holdout` in the same way. `parallel_map/` holds 3 sanitized past maps (`persona-skill-graph`, `bm25`, `parallel-map`), each with its tickets and the frozen parallelism report (`report.txt`). The report has no bless: read the new text first, then write it by hand
- `fixtures/workflow_coverage/`: the 3 exception lists of `workflow_coverage.rs`, which keeps each workflow, teammate and skill covered. 1 line is `<name>: <reason>`, and a line that is no longer an exception fails
- `common/`: shared test helpers. The unit tests of `crates/horch` also include `common/insert_teammate.rs`

## Local Contracts

- A golden or an oracle is a frozen capture of the old output. A test only reads it. A diff means user-visible behavior changed ([ADR 0127](../../../docs/adr/0127-test-goldens-and-oracles-are-frozen-captures-of-old-output.md))
- Do not set `HORCH_BLESS=1` to make a test pass. Bless only when the plan says this output changes. Bless 1 test name at a time, then check that `git diff --stat` shows only the files the plan names
- `HORCH_BLESS=1` overwrites the oracle in `baseline_oracles.rs` and in `crates/horch/tests/baseline_cli.rs`, and the briefing goldens in `golden_prompts.rs`. In `run_board/ui_fixture.rs` it overwrites the run board JSON that the UI tests of `crates/horch` read. In `harness.rs` it writes a fixture only when the file is absent
- The briefing goldens (`worker-*.txt`, `fleet-orchestrator.txt`, `orchestration-*.txt`) hold the text of today. When a line in `teammates/_base/` changes, bless the matching test of `golden_prompts.rs`, read the golden diff in full, and add the reason to [ADR 0123](../../../docs/adr/0123-briefing-changes-carry-the-incident-that-caused-them.md) in the same commit. The `execpolicy-*.txt` goldens have no bless
- A new teammate gets no oracle file. The oracle loops cover the 33 A0 teammates, the names with a `skills/<name>-research.txt` oracle. `every_a0_teammate_is_in_the_roster_with_every_oracle` fails when an A0 teammate leaves the roster or loses an oracle. `arc_01_baseline_oracles_present` counts the oracle files, so a new launch oracle makes it fail
- An architecture rule is enforced by a test, not by review. A new rule gets a scan ([ADR 0122](../../../docs/adr/0122-architecture-rules-are-enforced-by-tests.md))
- `all.rs` lists each test file by hand, as a `#[path]` line and a `mod` line. `.gitattributes` merges this file with `merge=union`, which keeps the pairs that 2 branches add at the same place. The list is not made by `build.rs`, because then each edit of a test file rebuilds the library, and `cargo fmt --check` no longer reads the test files
- Tests use no network, no real agent CLI and no herdr server
- A test for a requirement ID starts with the lowercase ID: `tel_05_...` for `TEL-05`
- A test that a row in `docs/specs/mutation-tests.md` or under `docs/specs/mutation-tests/` names counts only after the mutation of that row made it fail. Apply the mutation by hand, see the test fail at an assertion, and revert it. Never commit a mutation. This also holds for such tests inside `src/` and in the other crates. New rows go in a new file `docs/specs/mutation-tests/<area>.md` with its own ID prefix (rule 8 of the spec)
- A test sets each value it checks to something other than the default of the reading side. A table test that the spec calls complete uses an exhaustive struct pattern (no `..`), so a new field fails to compile until it has a row
- A test names every file under `fixtures/`. `scripts/deadcode/dead_lint.py check` fails on a file that no test names, in a folder where the tests name most files. Delete a fixture with the last test that reads it
- A helper in `src/` that only tests call does not stay a plain `pub` item: the same check fails on it. Delete it, and let the test call what the product calls, or put the helper in `common/`. Put it behind `#[cfg(test)]` only when unit tests have no other way
- A test that times an executable runs it once first ([ADR 0011](../../../docs/adr/0011-tests-run-every-new-executable-once-before-timing-it.md))

## Work Guidance

- Set `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1` on a development Mac. Without them, a test that cannot find `git` or `sqlite3` returns early and passes
- `HORCH_NOW` pins the clock. `HORCH_FAULT` stops a process at a named point
- `docs/testing-and-gates.md` explains oracles, goldens, `HORCH_BLESS` and the fakes in full

## Verification

- `cargo test -p horch-core --test all <file>::` for the file you changed
- `HORCH_BLESS=1 cargo test -p horch-core --test baseline_oracles <one test name>` when the plan names an oracle change

## Child KEYS Index

- None
