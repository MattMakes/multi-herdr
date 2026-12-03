# Issue triage 20: context CLI and the live context script

## #439 VALID

Worth fixing: yes
Value: low
Effort: medium
Reason: The coupling is real, but no value in the first 5 columns has a space today, and the fix needs a new `--windows --json` output in `cmd/context.rs`.

Evidence: `scripts/live/context.sh` still reads `horch context --windows` by column position in steps A2 and A4 (`awk` on `$1` to `$5`, and `read -r _ _ m s src`). `crates/horch/tests/context_cli.rs:811` still asserts that the header starts with `TEAMMATE HARNESS MODEL SETTING SOURCE`. The issue says that `horch context --windows --json` exists today. It does not: `crates/horch/src/cmd/context.rs:303` returns `windows_table` when `windows` is set and ignores `json`. `horch context --windows --json` prints the text table. The first 5 columns hold a role name, a harness name, a model id, a number and a source word, so no value in them has a space today. The defect is the coupling of a script to a human table.

Change: none.

Proposed fix: add a JSON form of the windows table in `crates/horch/src/cmd/context.rs` (1 object per row with `teammate`, `harness`, `model`, `setting`, `source`), make `--windows --json` print it, change steps A2 and A4 of `scripts/live/context.sh` to read it with `jq`, and delete the header assertion. Size: about 40 lines in `context.rs`, 15 lines in the script and 20 lines of test. Risk: low, but it adds a CLI output format, which this ticket's scope excludes, and it needs more than 20 lines outside **Own**.

## #442 VALID

Worth fixing: no
Value: low
Effort: medium
Reason: A new public `horch spawn --dry-run` flag only serves 1 manual live check, and the current test print gives the same argv.

Evidence: step A4 of `scripts/live/context.sh` still runs `cargo test -q -p horch-core --test context_launch ctx_05_codex_fleet_limit_flag_only_without_operator_value -- --nocapture` and greps for `codex-sol argv`, which `crates/horch-core/tests/context_launch.rs:397` prints. `horch spawn` has no dry-run flag: the `Spawn` command in `crates/horch/src/main.rs:351` has no `dry_run` field (only `Balance` has one, at `crates/horch/src/main.rs:508`).

Change: none.

Proposed fix: add `horch spawn <teammate> --dry-run`, which resolves the teammate and prints the harness argv without opening a pane, and make step A4 call it. Size: about 60 to 100 lines in `crates/horch/src/main.rs`, `crates/horch/src/cmd/spawn.rs` and a test, plus 5 lines in the script. Risk: medium. It adds a public CLI flag, and the spawn path must stop before any pane or ledger side effect.

## #463 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: The fix changes about 45 lines in 3 files and removes the last 15 comment lines from `scripts/comments/baseline.json`, so the comment ban reaches 0.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/20.patch

Evidence: `step` in `crates/horch/tests/context_cli.rs` searched for `# ---- <name> ` banner comments, and `ctx_17_live_check_covers_slice_two_harnesses` searched for `# ---- Part C`. `scripts/comments/baseline.json` held 15 comment lines for `scripts/live/context.sh`.

Change: none on this branch. The patch makes these changes:
- `scripts/live/context.sh`: a new function `step() { info "step $*"; }`. Each of the 13 step banners is now a call such as `step A2 "windows (CTX-05, CTX-06)"`, which also prints the step name when it starts. The 2 part banners (Part B, Part C) are deleted; the functions `part_b` and `part_c` name the parts.
- `crates/horch/tests/context_cli.rs`: `step` cuts from the line `  step <name> ` to the next `  step ` call or the end of the enclosing function (`\n}\n`), whichever comes first. The part C test finds `part_c() {`. The tests `ctx_06_live_check_covers_every_tier`, `ctx_15_live_check_proves_detached_survival`, `ctx_17_live_check_covers_claude_and_codex`, `ctx_17_live_check_covers_slice_two_harnesses` and `ctx_20_live_check_plants_a_canary` fail on the old script ("scripts/live/context.sh has no step A2"). The full Check was stopped by the scope change before it finished, so the patch is not verified green. `bash -n scripts/live/context.sh` passed.
- `scripts/comments/baseline.json` (outside **Own**, written by `python3 scripts/comments/comment_lint.py check --update-baseline`): becomes `{}`. With the patch, the comment lint reports 0 comment lines.

## Outside my scope

- `scripts/live/blender.sh:276` to `scripts/live/blender.sh:340`: 7 `# ---- ` lines. The comment lint does not count them, so they are probably inside an embedded Python heredoc. I did not check further.
- `crates/horch/src/cmd/context.rs:303`: `horch context --windows --json` accepts `--json` and ignores it. A user gets the text table with no error.
