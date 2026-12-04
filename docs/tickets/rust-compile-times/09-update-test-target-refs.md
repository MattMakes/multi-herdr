# 09: Update every command that names a merged test target

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet`, fallback `rust-developer` · **Parallel:** yes
**Kind:** docs
**Review:** none
**Check:** `cargo build --workspace --bins --locked && ./scripts/verify-telemetry-e2e.sh && cargo test -p horch-core --locked --test all skills_catalog:: && ! grep -rnE -- '--test (nfr|scenario|context_launch|skills_catalog|pane_host_contract|lifecycle|fleet18_brief_worktree)\b' justfile scripts docs/*.md docs/recipes docs/live-checks skills`
**Own:** `justfile`, `scripts/verify-telemetry-e2e.sh`, `scripts/live/context.sh`, `docs/testing-and-gates.md`, `docs/skills-and-teams.md`, `docs/recipes/add-harness.md`, `docs/recipes/add-teammate.md`, `docs/recipes/add-skill.md`, `docs/live-checks/telemetry.md`, `skills/skill-intake/references/install.md`
**Do not touch:** `crates/`, `Cargo.toml`, `Cargo.lock`, `ai_docs/`, `docs/research/`, `docs/tickets/`

## Goal

Every live command in the repo that runs a test target still works after tasks T-4 and T-5. These tasks merged the integration tests of `horch`, `horch-core` and `horch-e2e` into 1 test target per crate, named `all`. A command such as `cargo test -p horch-core --test nfr` now fails with "no test target named nfr".

## Facts you start with

- In each merged crate, `tests/all.rs` has 1 `#[path = "<file>.rs"] mod <file>;` line per test file. Test names in the `all` binary have the prefix `<file>::`.
- The new form of `cargo test -p <crate> --test <file> <filter>` is `cargo test -p <crate> --test all <file>::<filter>`. With no filter, use `<file>::`.
- Some files keep their own target. Read the `[[test]]` entries in `crates/horch-core/Cargo.toml`, `crates/horch/Cargo.toml` and `crates/horch-e2e/Cargo.toml`. A command that names a file with its own `[[test]]` entry stays as it is. At the time of writing, `horch-core` keeps `arch_scan`, `baseline_oracles` and `r_runtime_skills_host_name`.
- Known references, found on 2026-12-04:
  - `justfile` line 102: `--test nfr` (recipe `verify-perf`);
  - `scripts/verify-telemetry-e2e.sh` line 5: `-p horch-e2e --test scenario` with `--test-threads=1`;
  - `scripts/live/context.sh` line 186: `-p horch-core --test context_launch`;
  - `docs/testing-and-gates.md` line 193: `-p horch-e2e --test pane_host_contract`;
  - `docs/skills-and-teams.md` line 101, `docs/recipes/add-skill.md` line 81, `docs/recipes/add-teammate.md` line 72: `--test skills_catalog`;
  - `docs/recipes/add-teammate.md` line 74: `--test fleet18_brief_worktree`;
  - `docs/recipes/add-harness.md` line 71: `--test lifecycle`;
  - `docs/live-checks/telemetry.md` line 169: `--test nfr`;
  - `skills/skill-intake/references/install.md` line 101: `--test skills_catalog`.

## Steps

1. Run `grep -rnE -- '--test[ =][a-z]' justfile scripts docs skills teammates`. Ignore `docs/research/` and `docs/tickets/`. Compare the result with the list above. Add each new hit to your work. If a hit is outside your Own paths, name it in the DONE message.
2. Rewrite each command to the `--test all <file>::` form, unless the file has its own `[[test]]` target. Keep every other flag, for example `--release`, `--ignored`, `--nocapture`, `--test-threads=1`.
3. In `docs/testing-and-gates.md`, add 1 short paragraph. It says that each of `horch`, `horch-core` and `horch-e2e` builds its integration tests as 1 target, `all`. It says how to run 1 file: `cargo test -p <crate> --test all <file>::`. It says that a new `tests/*.rs` file needs a `mod` line in `tests/all.rs`, and that the guard test `every_test_file_is_built` fails without it.
4. Run each rewritten command that is fast, and confirm it runs more than 0 tests. Skip the commands that need `--ignored` live services or `--release` load runs. For those, run the same command with `-- --list` instead and confirm the list is not empty.
5. Warning: the machine is shared. Run only 1 cargo test process at a time.

## Done when

The Check passes. Every command in your Own paths names a test target that exists. The DONE message lists each changed line and how you proved it.
