# Issue triage 31: pw-bench

## #452 VALID-DEFERRED

Evidence:

- The tables are still on the run branch: `skills/incremental-game-design/scripts/pw_bench.py:2028` (`LEGACY_ROLES`), `:2031` (`LEGACY_PHASE`). `legacy_controls` (`:2163`) builds controls from them, and `untouched` (`:2085`) uses them for a control with no `by` key.
- No release of `pw_bench.py` wrote unmarked controls. Commit `08a5b836` added the file, `marked` and the 2 tables together, and `git tag --contains 08a5b836` starts at `v0.5.1`. Version 1 of the skill (`08a5b836^`) has no bench.
- The released sample game still ships unmarked controls. Each of these files has 30 controls with no `by` key:
  - `skills/incremental-game-design/assets/godot/sample_game/bench/bench.json`
  - `skills/incremental-game-design/assets/godot/sample_game/bench/bench.dead-number.json`
  - `skills/incremental-game-design/assets/godot/sample_game/bench/bench.legacy.json`
- With the code of the run branch, 20 of the 30 controls in each file are equal to a legacy control, so `init --refresh-controls` writes them again: `all_cost`, `all_cost_growth`, `all_effect`, `all_effect_growth`, `all_base_income`, `all_active_power`, `all_wall`, `all_unlock`, `all_reset_need`, `all_reset_gain`, `all_reset_bonus`, `all_auto`, `all_offline`, `all_reward`, `p1_cost`, `p2_cost`, `p3_cost`, `player_decision`, `player_active_share`, `player_reset_gain`. Without the tables, the refresh keeps all 20 as person-edited controls.
- The tables therefore support data that releases `v0.5.1` and later ship. No removal condition is stated in the issue or in the code. A copy of the sample game in a user project is not migrated by a change to this repository.

Change: none. I made and tested the deletion, then reverted it when I found the sample files.

Proposed fix: 2 steps.

1. Add the `by` mark (`pw_bench.marked`) to each of the 20 sample controls in the 3 sample bench files that equal a legacy control. Size: about 60 changed JSON lines.
2. In a later release, after a stated end date for unmarked bench files, delete `LEGACY_ROLES`, `LEGACY_PHASE` and `legacy_controls`. Remove the `legacy` parameter of `untouched` and `refresh_controls`. Add a test that an unmarked control stays as a person left it on refresh. Size: about 20 changed lines in `pw_bench.py` and 10 test lines.

Risk: low for step 1. Step 2 changes `init --refresh-controls` for an unmarked bench file in a user project: those controls stay as they are and do not follow ledger changes. Nothing is lost.

## #453 VALID-FIXED

Evidence:

- `skills/incremental-game-design/scripts/pw_bench.py:2052`: `PLAYER_FIELDS = tuple(p[2] for p in PLAYER) + ("stuck_s", "away_every_min", "away_min")`.
- `skills/incremental-game-design/assets/godot/tuning_bench/bench_knobs.gd:10`: `const PLAYER_FIELDS: Array[String] = ["decision_s", "active_share", "reset_gain", "stuck_s", "away_every_min", "away_min"]`. `bench_knobs.gd:334` rejects a control whose field is not in this list.
- The 2 lists are equal today. Nothing checked that they stay equal.

Change: new file `skills/incremental-game-design/scripts/tests/test_pw_bench.py` (outside Own, approved by the orchestrator). Test `PlayerFieldsTest.test_script_and_addon_list_the_same_player_fields` parses the `PLAYER_FIELDS` line of `bench_knobs.gd` and compares it with `pw_bench.PLAYER_FIELDS`. I chose the test over a shared JSON file: a shared file changes the addon, which a user installs into a Godot project, and the test is the smaller change. `pw_bench.py` is unchanged.

Test commands and results:

- Before: `python3 -m unittest discover -s skills/incremental-game-design/scripts/tests`. No test of `pw_bench.py` existed.
- After, on the real code: the same command gives `Ran 1 test`, `OK`.
- With drift: `PYTHONPATH=..` and `pw_bench.PLAYER_FIELDS` extended by `"new_field"` before the test module runs gives `FAILED (failures=1)`.

## Outside my scope

- No CI job runs `skills/incremental-game-design/scripts/tests`. `.github/workflows/ci.yml:30` runs only `scripts/comments/tests`. The new test runs only by hand until a job runs it.
- `skills/incremental-game-design/scripts/pw_bench.py` has no other unit test.
