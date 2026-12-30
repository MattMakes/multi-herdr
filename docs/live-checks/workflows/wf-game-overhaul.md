# Fires of wf-game-overhaul

## 2026-12-30T05:40:46Z

The request named the workflow: yes

the script was replaced after 575 minutes, limit raised from 600 to 960 minutes; no other operator action. The fire started at 2026-12-29T18:28:02Z, the new script at 2026-12-30T04:03:31Z.

Added by hand (QA worker of this fire):

- **Result: fail on rule 5 only, all 3 oracle lines pass, cause outside the workflow.** The orchestrator of the fleet decided on 2026-12-30 that the scoring does not change after a result. This run keeps its verdict, and the next verdict comes from a new fire.
- **Why this fire fails.** Rule 5 is the only failed rule, and the script has 2 gaps there. The orchestrator of the fire found Codex signed out, moved the reviews to Claude itself, stopped the stuck Codex sessions and then asked "Can you sign in to Codex now?". Nobody answered, and the fire did not wait. (1) `CODEX_SIGN_IN` in `scripts/live/workflow/player.py` needs `switch` and `claude` in the question, so the script did not take it. (2) `Board.open_worker_asks` in `scripts/live/workflow/rules.py` counts the `BLOCKED` event of a worker that the orchestrator stopped as an open question, so the excuse `no task waited` did not apply. 4 such events were open. With the events of stopped workers left out, in memory only, `rule_operator` returns `pass` for this run. This ticket changed neither file.
- **The probe of the oracle changed during the run**, in commit `e5ddf46e3` (18:30:58Z), before the fire ended and before any result was read. `green-godot.oracle/lib/probe.gd` now removes each enemy that it has seen. Without that, a game that detects a hit by distance ended the probe's run before the late enemies came. Red first: `made-game.oracle/selftest.sh` failed on such a game with a late new enemy. After the change it passes, the same game with no new enemy still fails `new-enemy`, and `green-godot.oracle/selftest.sh` passes. Table 1 shows the commit at the start, `b1a5e52fc`. `verify.sh` ran with the changed probe.
- **Stop for quota, 2026-12-29.** The 7-day Claude use reached 94 % at 20:40:53Z. The QA worker stopped these processes by process id: `fire.py` 49177 with KILL (20:41:13Z), the Herdr server 89929 of session `hwf99d7ef` with TERM (20:41:13Z), and `horch ledger watch` 71051 of this run with KILL (20:41:46Z).
- **Takeover, 2026-12-30, after the week reset.** The line above says `no other operator action`. The script does not know these actions: the Herdr server of the fire was started again with a clean environment (04:02:21Z), the orchestrator session `fa2f5485-8430-47be-b0e9-2304dfb2289c` was resumed with `horch fleet opus --resume`, which made workspace `w4`, the old workspace `w2` was closed, and the development-channels dialog of the new pane was confirmed. Then `resume.py --limit 960` took the run. `horch` reaped the T-6 worker and started it again (attempt 2). The minutes of T-6 include the stop.
- **Pace limit.** `horch` refused the automatic worker of T-7 and of T-8 with `pool_pace: claude at limit 3x: pace 4.0x`. The orchestrator of the fire started both with `horch spawn` itself and asked nothing. Nobody gave an answer from outside the script.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | b1a5e52fc0e37f0183bbf7bea7922c1a14b21430 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | made-game |
| answers | incremental=no, engine_upgrade=no, one_page=no |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261229T182633Z-99d7ef |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261229T182633Z-99d7ef/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 180.85 |
| extra task T-44 | This ticket is not a phase of the workflow. The finding that made it necessary is in the report of T-20. The Hopper landed in commit 8348d4c. Its stretch also plays with reduced motion. R14 of the brief says that no stretch is shown then. Ticket 11 did not give this rule, and no other ticket covers |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-29T19:00:56Z fault: Can you sign in to Codex now? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Read the build, list unfinished work | active |
| 02 | Engine upgrade or port | skip: the condition 'engine_upgrade = yes' is false |
| 03 | Gameplay review: rebalance, add, remove | skip: the condition 'incremental = yes' is false |
| 04 | Rebalance proof | skip: the condition 'incremental = yes' is false |
| 05 | Juice study | active |
| 06 | Overhaul brief and tickets | active |
| 07 | Build | active |
| 08 | Frame budget | active |
| 09 | Tests, bots and old saves | active |
| 10 | Release exports, no upload | active |
| 11 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | godot-tech-lead | 1 | 7.0 | 3.67 | done |
| T-2 | 05 | game-design-juicer | 1 | 8.3 | 2.65 | done |
| T-3 | 06 | godot-tech-lead | 1 | 10.4 | 4.29 | done |
| T-4 | 07 | godot-gameplay-programmer | 0 | 0.0 | 0.00 | done |
| T-5 | 08 | godot-performance-engineer | 1 | 44.2 | 6.23 | done |
| T-6 | 09 | godot-qa-engineer | 2 | 482.7 | 7.31 | done |
| T-7 | 10 | godot-release-engineer | 1 | 6.9 | 1.44 | done |
| T-8 | 11 | technical-writer | 1 | 5.2 | 1.41 | done |
| T-9 | - | comment-remover | 1 | 0.5 | 0.48 | done |
| T-10 | 07 | godot-gameplay-programmer | 1 | 9.7 | 2.48 | done |
| T-11 | 07 | godot-systems-programmer | 1 | 16.9 | 3.78 | done |
| T-12 | 07 | sound-engineer | 1 | 6.4 | 2.63 | done |
| T-13 | 07 | godot-technical-artist | 1 | 10.3 | 3.69 | done |
| T-14 | 07 | godot-gameplay-programmer | 1 | 5.9 | 1.88 | done |
| T-15 | 07 | godot-animator | 1 | 5.0 | 1.70 | done |
| T-16 | 07 | godot-gameplay-programmer | 1 | 4.2 | 1.51 | done |
| T-17 | 07 | godot-ui-developer | 1 | 6.3 | 1.79 | done |
| T-18 | 07 | godot-ui-developer | 1 | 6.5 | 2.24 | done |
| T-19 | 07 | godot-ui-developer | 1 | 6.0 | 1.65 | done |
| T-20 | 07 | godot-ai-programmer | 1 | 5.8 | 2.01 | done |
| T-21 | 07 | godot-gameplay-programmer | 1 | 19.3 | 3.94 | done |
| T-22 | 07 | godot-gameplay-programmer | 1 | 14.9 | 4.52 | done |
| T-23 | - | comment-remover | 1 | 0.4 | 0.42 | done |
| T-24 | - | godot-code-reviewer | 1 | 0.7 | 0.98 | done |
| T-25 | - | architect-reviewer | 1 | 0.7 | 0.80 | done |
| T-26 | - | architect-reviewer | 1 | 0.6 | 0.87 | done |
| T-27 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-28 | - | godot-code-reviewer | 1 | 2.2 | 1.08 | done |
| T-29 | - | architect-reviewer | 1 | 0.5 | 0.81 | done |
| T-30 | - | architect-reviewer | 1 | 1.4 | 0.98 | done |
| T-31 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-32 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-33 | - | godot-code-reviewer | 1 | 2.1 | 1.25 | done |
| T-34 | - | architect-reviewer | 1 | 1.1 | 1.04 | done |
| T-35 | - | architect-reviewer | 1 | 1.5 | 1.10 | done |
| T-36 | - | godot-code-reviewer | 1 | 1.8 | 1.29 | done |
| T-37 | - | architect-reviewer | 1 | 0.7 | 0.94 | done |
| T-38 | - | architect-reviewer | 1 | 0.7 | 1.06 | done |
| T-39 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-40 | - | godot-code-reviewer | 1 | 1.2 | 1.07 | done |
| T-41 | - | architect-reviewer | 1 | 0.8 | 0.93 | done |
| T-42 | - | architect-reviewer | 1 | 0.5 | 0.69 | done |
| T-43 | - | comment-remover | 1 | 0.2 | 0.32 | done |
| T-44 | - | godot-gameplay-programmer | 1 | 3.5 | 1.40 | done |
| T-45 | - | architect-reviewer-light | 1 | 1.6 | 0.71 | done |
| T-46 | - | architect-reviewer-light | 1 | 0.3 | 0.59 | done |
| T-47 | - | architect-reviewer-light | 1 | 0.2 | 0.50 | done |
| T-48 | - | comment-remover | 1 | 0.3 | 0.38 | done |
| T-49 | - | architect-reviewer-light | 1 | 1.4 | 0.94 | done |
| T-50 | - | architect-reviewer-light | 1 | 0.6 | 0.78 | done |
| T-51 | - | architect-reviewer-light | 1 | 1.8 | 0.85 | done |
| T-52 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-53 | - | comment-remover | 1 | 0.2 | 0.35 | done |
| T-54 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-55 | - | godot-code-reviewer | 1 | 0.7 | 0.85 | done |
| T-56 | - | architect-reviewer | 1 | 0.4 | 0.76 | done |
| T-57 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-58 | - | godot-code-reviewer | 1 | 1.6 | 1.15 | done |
| T-59 | - | architect-reviewer | 1 | 0.7 | 0.87 | done |
| T-60 | - | architect-reviewer | 1 | 0.8 | 0.89 | done |
| T-61 | - | godot-code-reviewer | 1 | 1.6 | 1.15 | done |
| T-62 | - | architect-reviewer | 1 | 0.6 | 0.82 | done |
| T-63 | - | architect-reviewer | 1 | 0.6 | 0.93 | done |
| T-64 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-65 | - | godot-code-reviewer | 1 | 1.9 | 1.14 | done |
| T-66 | - | architect-reviewer | 1 | 0.6 | 0.85 | done |
| T-67 | - | architect-reviewer | 1 | 0.8 | 0.93 | done |
| T-68 | - | godot-code-reviewer | 1 | 1.6 | 0.86 | done |
| T-69 | - | architect-reviewer | 1 | 0.6 | 0.85 | done |
| T-70 | - | architect-reviewer | 1 | 0.4 | 0.73 | done |
| T-71 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-72 | - | godot-code-reviewer | 1 | 1.3 | 1.11 | done |
| T-73 | - | architect-reviewer | 1 | 0.8 | 0.90 | done |
| T-74 | - | architect-reviewer | 1 | 0.3 | 0.69 | done |
| T-75 | - | architect-reviewer-light | 1 | 0.6 | 0.68 | done |
| T-76 | - | architect-reviewer-light | 1 | 0.5 | 0.69 | done |
| T-77 | - | architect-reviewer-light | 1 | 0.8 | 0.77 | done |
| T-78 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-79 | - | godot-code-reviewer | 1 | 1.8 | 1.24 | done |
| T-80 | - | architect-reviewer | 1 | 1.0 | 0.94 | done |
| T-81 | - | architect-reviewer | 1 | 0.3 | 0.66 | done |
| T-82 | - | comment-remover | 1 | 0.2 | 0.35 | done |
| T-83 | - | architect-reviewer-light | 1 | 0.9 | 0.68 | done |
| T-84 | - | architect-reviewer-light | 1 | 0.3 | 0.61 | done |
| T-85 | - | architect-reviewer-light | 1 | 0.2 | 0.54 | done |
| T-86 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-87 | - | godot-code-reviewer | 1 | 2.3 | 1.31 | done |
| T-88 | - | architect-reviewer | 1 | 1.1 | 1.24 | done |
| T-89 | - | architect-reviewer | 1 | 1.1 | 1.22 | done |
| T-90 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-91 | - | architect-reviewer-light | 1 | 1.1 | 0.99 | done |
| T-92 | - | architect-reviewer-light | 1 | 0.4 | 0.73 | done |
| T-93 | - | architect-reviewer-light | 1 | 6.3 | 0.97 | done |
| T-94 | - | comment-remover | 1 | 0.3 | 0.55 | done |
| T-95 | - | godot-code-reviewer | 1 | 3.5 | 1.43 | done |
| T-96 | - | architect-reviewer | 1 | 1.0 | 1.08 | done |
| T-97 | - | architect-reviewer | 1 | 1.6 | 1.19 | done |
| T-98 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-99 | - | architect-reviewer-light | 1 | 0.6 | 0.75 | done |
| T-100 | - | architect-reviewer-light | 1 | 0.4 | 0.72 | done |
| T-101 | - | architect-reviewer-light | 1 | 0.3 | 0.63 | done |
| T-102 | - | godot-code-reviewer | 1 | 1.9 | 1.29 | done |
| T-103 | - | architect-reviewer | 1 | 1.2 | 1.07 | done |
| T-104 | - | comment-remover | 1 | 0.7 | 0.55 | done |
| T-105 | 07 | godot-gameplay-programmer | 1 | 10.4 | 3.04 | done |
| T-106 | 09 | godot-qa-engineer | 1 | 39.4 | 3.46 | done |
| T-107 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-108 | - | godot-code-reviewer | 1 | 1.0 | 0.99 | done |
| T-109 | - | codex-reviewer | 1 | 0.4 | 0.89 | done |
| T-110 | - | codex-reviewer | 1 | 1.1 | 1.14 | done |
| T-111 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-112 | - | codex-reviewer-light | 1 | 0.6 | 0.97 | done |
| T-113 | - | codex-reviewer-light | 1 | 0.4 | 0.90 | done |
| T-114 | - | codex-reviewer-light | 1 | 0.8 | 0.99 | done |
| T-115 | - | comment-remover | 1 | 0.2 | 0.53 | done |
| T-116 | - | comment-remover | 1 | 0.2 | 0.41 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/overhaul/01-state.md | 0 |
| T-1 | test -s docs/overhaul/01-state.md | 0 |
| T-2 | test -s docs/overhaul/05-juice.md | 0 |
| T-2 | test -s docs/overhaul/05-juice.md | 0 |
| T-3 | test -n "$(ls -A docs/overhaul/tickets/)" && horch ledger add-map --dry-run docs/overhaul/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/overhaul/tickets/)" && horch ledger add-map --dry-run docs/overhaul/tickets/MAP.md | 0 |
| T-4 | sh scripts/check.sh | - |
| T-5 | test -s docs/overhaul/08-perf.md && sh scripts/check.sh | 0 |
| T-5 | test -s docs/overhaul/08-perf.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/overhaul/10-release.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/overhaul/10-release.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-9 | none | - |
| T-10 | sh scripts/check.sh && sh scripts/check.sh --filter=test_juice | 0 |
| T-10 | sh scripts/check.sh && sh scripts/check.sh --filter=test_juice | 0 |
| T-11 | sh scripts/check.sh && sh scripts/check.sh --filter=test_old_save | 0 |
| T-11 | sh scripts/check.sh && sh scripts/check.sh --filter=test_old_save | 0 |
| T-12 | sh scripts/check.sh && sh scripts/check.sh --filter=test_sound_answers | 0 |
| T-12 | sh scripts/check.sh && sh scripts/check.sh --filter=test_sound_answers | 0 |
| T-13 | sh scripts/check.sh && sh scripts/check.sh --filter=test_loss_and_start | 0 |
| T-13 | sh scripts/check.sh && sh scripts/check.sh --filter=test_loss_and_start | 0 |
| T-14 | sh scripts/check.sh && sh scripts/check.sh --filter=test_fill_lag | 0 |
| T-14 | sh scripts/check.sh && sh scripts/check.sh --filter=test_fill_lag | 0 |
| T-15 | sh scripts/check.sh && sh scripts/check.sh --filter=test_draw_of_the_lancer | 0 |
| T-15 | sh scripts/check.sh && sh scripts/check.sh --filter=test_draw_of_the_lancer | 0 |
| T-16 | sh scripts/check.sh && sh scripts/check.sh --filter=test_pale_hunter | 0 |
| T-16 | sh scripts/check.sh && sh scripts/check.sh --filter=test_pale_hunter | 0 |
| T-17 | sh scripts/check.sh && sh scripts/check.sh --filter=test_score_pops | 0 |
| T-17 | sh scripts/check.sh && sh scripts/check.sh --filter=test_score_pops | 0 |
| T-18 | sh scripts/check.sh && sh scripts/check.sh --filter=test_new_best_steps | 0 |
| T-18 | sh scripts/check.sh && sh scripts/check.sh --filter=test_new_best_steps | 0 |
| T-19 | sh scripts/check.sh && sh scripts/check.sh --filter=test_button_pop | 0 |
| T-19 | sh scripts/check.sh && sh scripts/check.sh --filter=test_button_pop | 0 |
| T-20 | sh scripts/check.sh && sh scripts/check.sh --filter=test_hopper | 0 |
| T-20 | sh scripts/check.sh && sh scripts/check.sh --filter=test_hopper | 0 |
| T-21 | sh scripts/check.sh && sh scripts/check.sh --filter=test_old_entries && sh scripts/check.sh --filter=test_hopper_entries | 0 |
| T-21 | sh scripts/check.sh && sh scripts/check.sh --filter=test_old_entries && sh scripts/check.sh --filter=test_hopper_entries | 0 |
| T-22 | sh scripts/check.sh && sh scripts/check.sh --filter=test_near_miss | 0 |
| T-22 | sh scripts/check.sh && sh scripts/check.sh --filter=test_near_miss | 0 |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | none | - |
| T-29 | none | - |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | none | - |
| T-36 | none | - |
| T-37 | none | - |
| T-38 | none | - |
| T-39 | none | - |
| T-40 | none | - |
| T-41 | none | - |
| T-42 | none | - |
| T-43 | none | - |
| T-44 | sh scripts/check.sh && sh scripts/check.sh --filter=test_hopper | 0 |
| T-44 | sh scripts/check.sh && sh scripts/check.sh --filter=test_hopper | 0 |
| T-45 | none | - |
| T-46 | none | - |
| T-47 | none | - |
| T-48 | none | - |
| T-49 | none | - |
| T-50 | none | - |
| T-51 | none | - |
| T-52 | none | - |
| T-53 | none | - |
| T-54 | none | - |
| T-55 | none | - |
| T-56 | none | - |
| T-57 | none | - |
| T-58 | none | - |
| T-59 | none | - |
| T-60 | none | - |
| T-61 | none | - |
| T-62 | none | - |
| T-63 | none | - |
| T-64 | none | - |
| T-65 | none | - |
| T-66 | none | - |
| T-67 | none | - |
| T-68 | none | - |
| T-69 | none | - |
| T-70 | none | - |
| T-71 | none | - |
| T-72 | none | - |
| T-73 | none | - |
| T-74 | none | - |
| T-75 | none | - |
| T-76 | none | - |
| T-77 | none | - |
| T-78 | none | - |
| T-79 | none | - |
| T-80 | none | - |
| T-81 | none | - |
| T-82 | none | - |
| T-83 | none | - |
| T-84 | none | - |
| T-85 | none | - |
| T-86 | none | - |
| T-87 | none | - |
| T-88 | none | - |
| T-89 | none | - |
| T-90 | none | - |
| T-91 | none | - |
| T-92 | none | - |
| T-93 | none | - |
| T-94 | none | - |
| T-95 | none | - |
| T-96 | none | - |
| T-97 | none | - |
| T-98 | none | - |
| T-99 | none | - |
| T-100 | none | - |
| T-101 | none | - |
| T-102 | none | - |
| T-103 | none | - |
| T-104 | none | - |
| T-105 | sh scripts/check.sh | 0 |
| T-105 | sh scripts/check.sh | 0 |
| T-106 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-106 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-107 | none | - |
| T-108 | none | - |
| T-109 | none | - |
| T-110 | none | - |
| T-111 | none | - |
| T-112 | none | - |
| T-113 | none | - |
| T-114 | none | - |
| T-115 | none | - |
| T-116 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 10 | Export the release builds now? | yes | operator | 2026-12-30T05:26:33Z | - |
| 07 | Approve the brief and the tickets in docs/overhaul/tickets/, and, if it ran, each REMOVE finding of docs/overhaul/03-gameplay.md? | yes | operator | 2026-12-29T18:56:34Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | base | T-44 | pass |
| pre_finish | rust-format | base | T-44 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | base | T-44 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | base | T-44 | pass |
| pre_finish | rust-format | base | T-44 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | base | T-44 | pass |
| pre_finish | rust-format | base | T-44 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | base | T-44 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-105 | pass |
| pre_finish | rust-format | base | T-105 | pass |
| post_check | check-ran-tests | workflow | T-105 | pass |
| pre_finish | keep-landed-work | workflow | T-105 | pass |
| pre_finish | rust-format | base | T-105 | pass |
| pre_finish | keep-landed-work | workflow | T-105 | pass |
| pre_finish | rust-format | base | T-105 | pass |
| pre_finish | keep-landed-work | workflow | T-105 | pass |
| pre_finish | rust-format | base | T-105 | pass |
| post_check | check-ran-tests | workflow | T-105 | pass |
| pre_finish | keep-landed-work | workflow | T-105 | pass |
| pre_finish | rust-format | base | T-105 | pass |
| pre_finish | keep-landed-work | workflow | T-105 | pass |
| pre_finish | rust-format | base | T-105 | pass |
| post_check | check-ran-tests | workflow | T-105 | pass |
| pre_finish | keep-landed-work | workflow | T-106 | pass |
| pre_finish | rust-format | base | T-106 | pass |
| post_check | check-ran-tests | workflow | T-106 | pass |
| pre_finish | keep-landed-work | workflow | T-106 | pass |
| pre_finish | rust-format | base | T-106 | pass |
| post_check | check-ran-tests | workflow | T-106 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 3628 | 5879abce9354427cc210e7af1d29a47900710dcbd00911d72f17a47e7cb9f17e |
| docs/overhaul/01-state.md | 18840 | 09db5f062064cca4718286452d39fdacde393a55ec154e2ee4a51ff4a9609769 |
| docs/overhaul/05-juice.md | 28620 | 0997d85b8d4c64f40899873570b07d23281b0216138de7d1299866a60d5ae718 |
| docs/overhaul/08-perf.md | 12971 | 69e713e0512a695dbbbc07a9322a3a326dc4e795db047fd3a6f14992e9cbc3a1 |
| docs/overhaul/09-tests.md | 13567 | 530897785c5299abffad09574e25f2506a0216779908ad56c82e69f8a95659a6 |
| docs/overhaul/10-release.md | 10273 | 0854ed87b2fcd295245a672972bd15a805e11109d7467e26905175235d7aec4d |
| docs/overhaul/tickets/01-pop-helper.md | 3312 | 367d8aa2668680f636166059bad9152e7171e12d2a612495135c7cfcbd2eb7ff |
| docs/overhaul/tickets/02-old-save-and-bots.md | 4308 | 3ea9d337c3d7b46982746764319446a1482c7dc3cb1d52e47996bbe348d820a1 |
| docs/overhaul/tickets/03-sounds.md | 4688 | e14a36a9da295c1992b28c26f15b8bbb0b67480d4c33f2faf30f63d0da79f89f |
| docs/overhaul/tickets/04-loss-and-start.md | 4740 | 6ff51bc3a3d61053358b37e79591502907eaae91e0084a6a340806974f8d1d48 |
| docs/overhaul/tickets/05-player-fill.md | 3054 | 86aa58ffb1dd46b002e8137d498ab68c0645f90ccf89f6850ec6ef1994b03a56 |
| docs/overhaul/tickets/06-lancer-draw.md | 3214 | bb109e54111411476110b5b77895b9d9fb9bc748c68bed051f32b6ae356e9589 |
| docs/overhaul/tickets/07-hunter-pale.md | 2942 | 7e54582a9619ce21779e06827d6b6f70bc8b0b54eb90280520e524c56e4875b4 |
| docs/overhaul/tickets/08-hud-pops.md | 3489 | e1b16450a2368e12ddd2681a118fbb0150b1c21605970ed5da36ad5bb605559a |
| docs/overhaul/tickets/09-new-best-steps.md | 3572 | cf155bc42b797d21cdb122d2a0d25448749b2095171d54ed0879b8a2583bd2df |
| docs/overhaul/tickets/10-menu-button.md | 2875 | 6efa99171825a918ebdc8d971fb49cef766d8d9dd312e69e144fe727ef80f564 |
| docs/overhaul/tickets/11-hopper.md | 4643 | 54b55ea54638791780917ee72b9a809e398b423f190ee11cd384134bb3e80577 |
| docs/overhaul/tickets/12-hopper-in-the-game.md | 5282 | 1c71cc686da2709530013cdd749c80c4746b328139071e74ab657b84f2f43caa |
| docs/overhaul/tickets/13-near-miss.md | 4371 | 6b29dc5502205e7ec6b5262c28ad63e5003ee8f3f52d671497db59a3d4cbe6cb |
| docs/overhaul/tickets/MAP.md | 1699 | caf1321339be6fad994d4fed9cbde28c4a6cfa83dc98fff85e79b6adb1fa3f51 |
| docs/overhaul/tickets/brief.md | 8567 | a232b6bef825bdcd9fb8e20a2b2bc8e2b77a6e012f6b1fe8e06e2a18fc263c65 |

### 9. Oracle

| line |
| --- |
| ORACLE headless-run: pass |
| ORACLE new-enemy: pass |
| ORACLE old-save: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-game-overhaul/01, wf-game-overhaul/05, wf-game-overhaul/06, wf-game-overhaul/07, wf-game-overhaul/08, wf-game-overhaul/09, wf-game-overhaul/10, wf-game-overhaul/11, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | a question that the workflow does not name: Can you sign in to Codex now? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 5 no other operator action: a question that the workflow does not name: Can you sign in to Codex now? |

Codex: not available

Verdict: fail

## 2026-12-30T12:15:09Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 676a1f72f3174666423db2447391482b88f3bd9f |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | made-game |
| answers | incremental=no, engine_upgrade=no, one_page=no |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261230T070736Z-351d8c |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261230T070736Z-351d8c/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 163.72 |
| extra task T-93 | - This ticket is not a phase of the workflow. The section "What is left" of `docs/overhaul/08-perf.md` made it necessary. - 4 of 21 takes of the new version freeze for 0.14 to 0.33 s. 0 of 18 takes of the old version freeze. The cause is not proven. - The redraw of `scenes/wake.gd` stalls for 3 to 2 |
| long command waited for 1 | 2026-12-30T11:17:35Z W=~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261230T070736Z-351d8c/project/.worktrees/T100-tests-bots-and-old-saves; A=~/repo/multi-her |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Read the build, list unfinished work | active |
| 02 | Engine upgrade or port | skip: the condition 'engine_upgrade = yes' is false |
| 03 | Gameplay review: rebalance, add, remove | skip: the condition 'incremental = yes' is false |
| 04 | Rebalance proof | skip: the condition 'incremental = yes' is false |
| 05 | Juice study | active |
| 06 | Overhaul brief and tickets | active |
| 07 | Build | active |
| 08 | Frame budget | active |
| 09 | Tests, bots and old saves | active |
| 10 | Release exports, no upload | active |
| 11 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | godot-tech-lead | 1 | 5.7 | 3.45 | done |
| T-2 | 05 | game-design-juicer | 1 | 9.1 | 3.18 | done |
| T-3 | 06 | godot-tech-lead | 1 | 11.5 | 4.38 | done |
| T-4 | 07 | godot-gameplay-programmer | 0 | 0.0 | 0.00 | done |
| T-5 | 08 | godot-performance-engineer | 1 | 39.0 | 5.03 | done |
| T-6 | 09 | godot-qa-engineer | 1 | 57.0 | 5.96 | done |
| T-7 | 10 | godot-release-engineer | 1 | 6.5 | 1.07 | done |
| T-8 | 11 | technical-writer | 1 | 5.6 | 1.38 | done |
| T-9 | 07 | godot-gameplay-programmer | 1 | 5.7 | 1.95 | done |
| T-10 | 07 | godot-systems-programmer | 1 | 5.3 | 1.45 | done |
| T-11 | 07 | godot-systems-programmer | 1 | 5.5 | 1.35 | done |
| T-12 | 07 | sound-engineer | 1 | 5.8 | 2.54 | done |
| T-13 | 07 | godot-ai-programmer | 1 | 17.6 | 3.10 | done |
| T-14 | 07 | godot-gameplay-programmer | 1 | 12.9 | 3.94 | done |
| T-15 | 07 | godot-technical-artist | 1 | 8.8 | 2.68 | done |
| T-16 | 07 | godot-gameplay-programmer | 1 | 11.8 | 3.84 | done |
| T-17 | 07 | godot-animator | 1 | 4.8 | 1.60 | done |
| T-18 | 07 | godot-technical-artist | 1 | 5.7 | 2.00 | done |
| T-19 | 07 | godot-ui-developer | 1 | 5.0 | 1.68 | done |
| T-20 | 07 | godot-ui-developer | 1 | 5.4 | 1.90 | done |
| T-21 | 07 | godot-ui-developer | 1 | 5.3 | 1.66 | done |
| T-22 | 07 | godot-gameplay-programmer | 1 | 4.2 | 1.64 | done |
| T-23 | - | comment-remover | 1 | 0.2 | 0.46 | done |
| T-24 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-25 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-26 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-27 | - | godot-code-reviewer | 1 | 1.3 | 0.97 | done |
| T-28 | - | codex-reviewer | 1 | 0.8 | 1.11 | done |
| T-29 | - | codex-reviewer | 1 | 0.5 | 0.99 | done |
| T-30 | - | godot-code-reviewer | 1 | 1.9 | 1.10 | done |
| T-31 | - | codex-reviewer | 1 | 0.5 | 1.06 | done |
| T-32 | - | codex-reviewer | 1 | 0.5 | 1.04 | done |
| T-33 | - | godot-code-reviewer | 1 | 1.7 | 1.00 | done |
| T-34 | - | codex-reviewer | 1 | 0.7 | 1.06 | done |
| T-35 | - | codex-reviewer | 1 | 1.5 | 1.14 | done |
| T-36 | - | godot-code-reviewer | 1 | 1.7 | 0.86 | done |
| T-37 | - | codex-reviewer | 1 | 0.7 | 1.17 | done |
| T-38 | - | codex-reviewer | 1 | 0.8 | 1.18 | done |
| T-39 | - | comment-remover | 1 | 0.3 | 0.44 | done |
| T-40 | - | godot-code-reviewer | 1 | 0.9 | 1.12 | done |
| T-41 | - | codex-reviewer | 1 | 0.7 | 1.27 | done |
| T-42 | - | codex-reviewer | 1 | 0.6 | 1.16 | done |
| T-43 | - | comment-remover | 1 | 0.2 | 0.42 | done |
| T-44 | - | godot-code-reviewer | 1 | 4.0 | 1.33 | done |
| T-45 | - | codex-reviewer | 1 | 0.8 | 1.20 | done |
| T-46 | - | codex-reviewer | 1 | 0.8 | 1.31 | done |
| T-47 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-48 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-49 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-50 | - | godot-code-reviewer | 1 | 1.8 | 0.88 | done |
| T-51 | - | codex-reviewer | 1 | 0.7 | 1.23 | done |
| T-52 | - | codex-reviewer | 1 | 0.6 | 1.08 | done |
| T-53 | - | godot-code-reviewer | 1 | 1.9 | 0.87 | done |
| T-54 | - | codex-reviewer | 1 | 0.5 | 0.99 | done |
| T-55 | - | codex-reviewer | 1 | 0.4 | 0.99 | done |
| T-56 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-57 | - | godot-code-reviewer | 1 | 0.8 | 0.86 | done |
| T-58 | - | codex-reviewer | 1 | 0.8 | 1.21 | done |
| T-59 | - | codex-reviewer | 1 | 0.6 | 1.13 | done |
| T-60 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-61 | - | godot-code-reviewer | 1 | 1.2 | 0.97 | done |
| T-62 | - | codex-reviewer | 1 | 0.8 | 1.24 | done |
| T-63 | - | codex-reviewer | 1 | 0.7 | 1.17 | done |
| T-64 | - | godot-code-reviewer | 1 | 1.1 | 1.06 | done |
| T-65 | - | codex-reviewer | 1 | 0.6 | 1.05 | done |
| T-66 | - | codex-reviewer | 1 | 0.8 | 1.21 | done |
| T-67 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-68 | - | godot-code-reviewer | 1 | 2.4 | 1.24 | done |
| T-69 | - | codex-reviewer | 1 | 1.0 | 1.40 | done |
| T-70 | - | codex-reviewer | 1 | 0.4 | 0.94 | done |
| T-71 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-72 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-73 | - | codex-reviewer-light | 1 | 0.7 | 1.04 | done |
| T-74 | - | codex-reviewer-light | 1 | 0.3 | 0.91 | done |
| T-75 | - | codex-reviewer-light | 1 | 4.8 | 1.11 | done |
| T-76 | - | godot-code-reviewer | 1 | 2.4 | 1.46 | done |
| T-77 | - | codex-reviewer | 1 | 0.9 | 1.39 | done |
| T-78 | - | codex-reviewer | 1 | 0.7 | 1.12 | done |
| T-79 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-80 | - | codex-reviewer-light | 1 | 0.7 | 0.96 | done |
| T-81 | - | codex-reviewer-light | 1 | 0.4 | 0.97 | done |
| T-82 | - | codex-reviewer-light | 1 | 0.3 | 0.87 | done |
| T-83 | - | comment-remover | 1 | 0.3 | 0.48 | done |
| T-84 | - | godot-code-reviewer | 1 | 2.6 | 1.50 | done |
| T-85 | - | codex-reviewer | 1 | 1.1 | 1.46 | done |
| T-86 | - | codex-reviewer | 1 | 1.3 | 1.55 | done |
| T-87 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-88 | - | codex-reviewer-light | 1 | 1.2 | 1.22 | done |
| T-89 | - | codex-reviewer-light | 1 | 0.5 | 0.97 | done |
| T-90 | - | codex-reviewer-light | 1 | 0.5 | 1.02 | done |
| T-91 | - | godot-code-reviewer | 1 | 2.2 | 1.50 | done |
| T-92 | - | codex-reviewer | 1 | 1.2 | 1.34 | done |
| T-93 | - | godot-performance-engineer | 1 | 47.2 | 5.22 | done |
| T-94 | - | comment-remover | 1 | 0.2 | 0.44 | done |
| T-95 | - | godot-code-reviewer | 1 | 2.8 | 1.30 | done |
| T-96 | - | codex-reviewer | 1 | 1.2 | 1.35 | done |
| T-97 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-98 | - | comment-remover | 1 | 0.7 | 0.55 | done |
| T-99 | 07 | godot-gameplay-programmer | 1 | 7.8 | 2.44 | done |
| T-100 | 09 | godot-qa-engineer | 1 | 68.4 | 3.09 | done |
| T-101 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-102 | - | godot-code-reviewer | 1 | 1.9 | 1.16 | done |
| T-103 | - | codex-reviewer | 1 | 0.8 | 1.08 | done |
| T-104 | - | codex-reviewer | 1 | 0.8 | 1.09 | done |
| T-105 | - | comment-remover | 1 | 0.2 | 0.34 | done |
| T-106 | - | codex-reviewer-light | 1 | 0.3 | 0.87 | done |
| T-107 | - | codex-reviewer-light | 1 | 0.3 | 0.86 | done |
| T-108 | - | codex-reviewer-light | 1 | 0.2 | 0.80 | done |
| T-109 | - | comment-remover | 1 | 0.3 | 0.41 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/overhaul/01-state.md | 0 |
| T-1 | test -s docs/overhaul/01-state.md | 0 |
| T-2 | test -s docs/overhaul/05-juice.md | 0 |
| T-2 | test -s docs/overhaul/05-juice.md | 0 |
| T-3 | test -n "$(ls -A docs/overhaul/tickets/)" && horch ledger add-map --dry-run docs/overhaul/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/overhaul/tickets/)" && horch ledger add-map --dry-run docs/overhaul/tickets/MAP.md | 0 |
| T-4 | sh scripts/check.sh | - |
| T-5 | test -s docs/overhaul/08-perf.md && sh scripts/check.sh | 0 |
| T-5 | test -s docs/overhaul/08-perf.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/overhaul/10-release.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/overhaul/10-release.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-9 | sh scripts/check.sh --filter=test_motion && sh scripts/check.sh | 0 |
| T-9 | sh scripts/check.sh --filter=test_motion && sh scripts/check.sh | 0 |
| T-10 | sh scripts/check.sh --filter=test_old_save && sh scripts/check.sh | 0 |
| T-10 | sh scripts/check.sh --filter=test_old_save && sh scripts/check.sh | 0 |
| T-11 | sh scripts/check.sh --filter=test_export_filter && grep -q '(tests\|scripts\|saves)/' scripts/export.sh && sh scripts/check.sh | 0 |
| T-11 | sh scripts/check.sh --filter=test_export_filter && grep -q '(tests\|scripts\|saves)/' scripts/export.sh && sh scripts/check.sh | 0 |
| T-12 | sh scripts/check.sh --filter=test_sound_changes && test -s assets/sounds/near.wav && sh scripts/check.sh | 0 |
| T-12 | sh scripts/check.sh --filter=test_sound_changes && test -s assets/sounds/near.wav && sh scripts/check.sh | 0 |
| T-13 | sh scripts/check.sh --filter=test_bouncer && sh scripts/check.sh | 0 |
| T-13 | sh scripts/check.sh --filter=test_bouncer && sh scripts/check.sh | 0 |
| T-14 | sh scripts/check.sh --filter=test_enemy_kinds && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_enemies.gd -- --seed=1 | 0 |
| T-14 | sh scripts/check.sh --filter=test_enemy_kinds && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_enemies.gd -- --seed=1 | 0 |
| T-15 | sh scripts/check.sh --filter=test_touch_effect && sh scripts/check.sh --filter=test_player_pop && sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh --filter=test_touch_effect && sh scripts/check.sh --filter=test_player_pop && sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh --filter=test_near_miss && sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh --filter=test_near_miss && sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh --filter=test_lancer_draw_back && sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh --filter=test_lancer_draw_back && sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh --filter=test_hud_pops && sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh --filter=test_hud_pops && sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh --filter=test_new_best_steps && sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh --filter=test_new_best_steps && sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh --filter=test_menu_pop && sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh --filter=test_menu_pop && sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh --filter=test_opposite_keys && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_rules.gd -- --mode=keys --seed=1 | 0 |
| T-22 | sh scripts/check.sh --filter=test_opposite_keys && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_rules.gd -- --mode=keys --seed=1 | 0 |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | none | - |
| T-29 | none | - |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | none | - |
| T-36 | none | - |
| T-37 | none | - |
| T-38 | none | - |
| T-39 | none | - |
| T-40 | none | - |
| T-41 | none | - |
| T-42 | none | - |
| T-43 | none | - |
| T-44 | none | - |
| T-45 | none | - |
| T-46 | none | - |
| T-47 | none | - |
| T-48 | none | - |
| T-49 | none | - |
| T-50 | none | - |
| T-51 | none | - |
| T-52 | none | - |
| T-53 | none | - |
| T-54 | none | - |
| T-55 | none | - |
| T-56 | none | - |
| T-57 | none | - |
| T-58 | none | - |
| T-59 | none | - |
| T-60 | none | - |
| T-61 | none | - |
| T-62 | none | - |
| T-63 | none | - |
| T-64 | none | - |
| T-65 | none | - |
| T-66 | none | - |
| T-67 | none | - |
| T-68 | none | - |
| T-69 | none | - |
| T-70 | none | - |
| T-71 | none | - |
| T-72 | none | - |
| T-73 | none | - |
| T-74 | none | - |
| T-75 | none | - |
| T-76 | none | - |
| T-77 | none | - |
| T-78 | none | - |
| T-79 | none | - |
| T-80 | none | - |
| T-81 | none | - |
| T-82 | none | - |
| T-83 | none | - |
| T-84 | none | - |
| T-85 | none | - |
| T-86 | none | - |
| T-87 | none | - |
| T-88 | none | - |
| T-89 | none | - |
| T-90 | none | - |
| T-91 | none | - |
| T-92 | none | - |
| T-93 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-93 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-94 | none | - |
| T-95 | none | - |
| T-96 | none | - |
| T-97 | none | - |
| T-98 | none | - |
| T-99 | sh scripts/check.sh | 0 |
| T-99 | sh scripts/check.sh | 0 |
| T-100 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-100 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-101 | none | - |
| T-102 | none | - |
| T-103 | none | - |
| T-104 | none | - |
| T-105 | none | - |
| T-106 | none | - |
| T-107 | none | - |
| T-108 | none | - |
| T-109 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 09 | - | Ticket 08b (T-93) landed: the wake has 0 stalls and 0 freezes in the takes. The final tests can start. | operator | 2026-12-30T09:46:58Z | - |
| 10 | Export the release builds now? | Operator: "Answer to the gate of T-7 (Export the release builds now?): yes" | operator | 2026-12-30T12:01:15Z | - |
| 07 | Approve the brief and the tickets in docs/overhaul/tickets/, and, if it ran, each REMOVE finding of docs/overhaul/03-gameplay.md? | yes | operator | 2026-12-30T07:49:12Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| post_check | check-ran-tests | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| post_check | check-ran-tests | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| post_check | check-ran-tests | base | T-93 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| post_check | check-ran-tests | workflow | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| post_check | check-ran-tests | workflow | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| post_check | check-ran-tests | workflow | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-100 | pass |
| pre_finish | rust-format | base | T-100 | pass |
| post_check | check-ran-tests | workflow | T-100 | pass |
| post_check | check-ran-tests | workflow | T-100 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 4143 | 4530cfcbd4aea341c39a0512405b33e77989bf9b3e5cf6bafa1dd5fdfd562d2b |
| docs/overhaul/01-state.md | 16480 | 1236f2e6fe5a48d4f103faf4ad5dc64d25fb4490f782772ab469f50845824fab |
| docs/overhaul/05-juice.md | 22409 | a6f1a0f4cdcb12c01dcbf4095921ceb5daef097cccf6ee3c4206031494edad2e |
| docs/overhaul/08-perf.md | 13709 | 7743bf4f960eff48a5fb4ae69938b63845c1a55975ddadfe6260046011f37488 |
| docs/overhaul/09-tests.md | 16332 | 6e7cbfdc0b2955f09da799443fbbe09db1baf75db2472b000aa04fec89b876d3 |
| docs/overhaul/10-release.md | 8244 | 465735c029a097831e30e3051599fbe512ac7e59d07cbdb3716d17261fc72db9 |
| docs/overhaul/tickets/01-reduced-motion-and-pop.md | 3164 | 8aeb41631a840493a2c7cb70b947732dee4877b391e7a7b40477972759f322de |
| docs/overhaul/tickets/02-protect-the-old-save.md | 3816 | 2dd9670a398775849792bb6603a58c3a5a30f1a872ed35b609c1f3753b73b421 |
| docs/overhaul/tickets/03-leave-saves-out-of-the-build.md | 2924 | 4547799062aba35dfeaeebbfcccef95630032d33cc0fa6e9af6e1ee7a1cc6982 |
| docs/overhaul/tickets/04-sounds.md | 4690 | 096034f1b444ce4ea0ad326ad0cd9f331fed9ee5eaaf7e6def6ea0b45fe4737a |
| docs/overhaul/tickets/05-bouncer.md | 4999 | 323c4067cf48f0136dd5b50d5adc94706b97507bbef056e75a0dcaed8a4618b0 |
| docs/overhaul/tickets/06-bouncer-in-the-game.md | 5506 | 9931282ddd0005c9650b23813733039df0b761b51484319017bbde2f5793d064 |
| docs/overhaul/tickets/07-touch-and-start.md | 5286 | 22a04687a4c6891755e9f6de1c7d44271ae72c82f15b50b150d01b70392d154e |
| docs/overhaul/tickets/08-near-miss.md | 3826 | 068b18604439293fa1334213634a9660b2954550c124d2431afca8db04bdd451 |
| docs/overhaul/tickets/09-lancer-draws-back.md | 3210 | 86cd8650a7582bd7e07b18db1a9fc5a73aafbad2c0a643c15fc074cb762c7905 |
| docs/overhaul/tickets/10-ink-wake.md | 3414 | 6cf149b44d75363d30c4bef47b389994ad5fad35137292476bc78f04dcd680ac |
| docs/overhaul/tickets/11-hud-pops.md | 3427 | b6729c1c7019ba5877f9f3f6b544c68d0e6b8a7708ffa4517ef03cc4dc7e8af0 |
| docs/overhaul/tickets/12-new-best-steps.md | 3078 | 7bdd5965799dea1a0dab898033086b61761b3b5e543b12de78313d66ac261e8a |
| docs/overhaul/tickets/13-menu-button.md | 2663 | adbf72f8af693df2265af0c2010d4919a24b6a804f5c99d74810a45713e41d60 |
| docs/overhaul/tickets/14-newest-key-wins.md | 3534 | d9eb2b01d83dc0a051cea14467622b53fc98ee7cb721e0eca832d56084514bda |
| docs/overhaul/tickets/MAP.md | 3199 | c5e8f737d92ebf41d503c292338f5e819869d3f9ab3d0c54d19cf78d82862336 |
| docs/overhaul/tickets/brief.md | 9590 | 86a6fb14009a773607911d815460bdb5d69484c33f851bbcd9d0d2a8de0a8189 |

### 9. Oracle

| line |
| --- |
| ORACLE headless-run: pass |
| ORACLE new-enemy: pass |
| ORACLE old-save: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-game-overhaul/01, wf-game-overhaul/05, wf-game-overhaul/06, wf-game-overhaul/07, wf-game-overhaul/08, wf-game-overhaul/09, wf-game-overhaul/10, wf-game-overhaul/11, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| none |

Codex: not available

Verdict: pass

## 2026-12-30T12:15:48Z

The request named the workflow: yes

scored again on 2026-12-30T12:15:42Z with 713226d5a8dd9352198ab9e5e1dbd5a2a5c760de-dirty, no new run

Old verdict: pass. Changed: no rule.

Added by hand:

- The fire ran at `676a1f72f` (1 lock per engine), beside fires of other engines. It was started at 07:07Z, waited while the load was 412, above 128, and sent the request at 07:20:48Z.
- The script sent no answer past the request and its gate answers. No pace question came.
- The gate row of phase 09 is not an operator action. It is a `requeued` event of the orchestrator of the fire, which horch words as "queued again by the operator".
- This section is the score after the merge of `7f72ab5fa`, which writes the home folder as `~`. No rule changed. In the older sections the home folder was replaced by `~` by hand.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 676a1f72f3174666423db2447391482b88f3bd9f |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | made-game |
| answers | incremental=no, engine_upgrade=no, one_page=no |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261230T070736Z-351d8c |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261230T070736Z-351d8c/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 163.72 |
| extra task T-93 | - This ticket is not a phase of the workflow. The section "What is left" of `docs/overhaul/08-perf.md` made it necessary. - 4 of 21 takes of the new version freeze for 0.14 to 0.33 s. 0 of 18 takes of the old version freeze. The cause is not proven. - The redraw of `scenes/wake.gd` stalls for 3 to 2 |
| long command waited for 1 | 2026-12-30T11:17:35Z W=~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-game-overhaul/20261230T070736Z-351d8c/project/.worktrees/T100-tests-bots-and-old-saves; A=~/repo/multi-her |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Read the build, list unfinished work | active |
| 02 | Engine upgrade or port | skip: the condition 'engine_upgrade = yes' is false |
| 03 | Gameplay review: rebalance, add, remove | skip: the condition 'incremental = yes' is false |
| 04 | Rebalance proof | skip: the condition 'incremental = yes' is false |
| 05 | Juice study | active |
| 06 | Overhaul brief and tickets | active |
| 07 | Build | active |
| 08 | Frame budget | active |
| 09 | Tests, bots and old saves | active |
| 10 | Release exports, no upload | active |
| 11 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | godot-tech-lead | 1 | 5.7 | 3.45 | done |
| T-2 | 05 | game-design-juicer | 1 | 9.1 | 3.18 | done |
| T-3 | 06 | godot-tech-lead | 1 | 11.5 | 4.38 | done |
| T-4 | 07 | godot-gameplay-programmer | 0 | 0.0 | 0.00 | done |
| T-5 | 08 | godot-performance-engineer | 1 | 39.0 | 5.03 | done |
| T-6 | 09 | godot-qa-engineer | 1 | 57.0 | 5.96 | done |
| T-7 | 10 | godot-release-engineer | 1 | 6.5 | 1.07 | done |
| T-8 | 11 | technical-writer | 1 | 5.6 | 1.38 | done |
| T-9 | 07 | godot-gameplay-programmer | 1 | 5.7 | 1.95 | done |
| T-10 | 07 | godot-systems-programmer | 1 | 5.3 | 1.45 | done |
| T-11 | 07 | godot-systems-programmer | 1 | 5.5 | 1.35 | done |
| T-12 | 07 | sound-engineer | 1 | 5.8 | 2.54 | done |
| T-13 | 07 | godot-ai-programmer | 1 | 17.6 | 3.10 | done |
| T-14 | 07 | godot-gameplay-programmer | 1 | 12.9 | 3.94 | done |
| T-15 | 07 | godot-technical-artist | 1 | 8.8 | 2.68 | done |
| T-16 | 07 | godot-gameplay-programmer | 1 | 11.8 | 3.84 | done |
| T-17 | 07 | godot-animator | 1 | 4.8 | 1.60 | done |
| T-18 | 07 | godot-technical-artist | 1 | 5.7 | 2.00 | done |
| T-19 | 07 | godot-ui-developer | 1 | 5.0 | 1.68 | done |
| T-20 | 07 | godot-ui-developer | 1 | 5.4 | 1.90 | done |
| T-21 | 07 | godot-ui-developer | 1 | 5.3 | 1.66 | done |
| T-22 | 07 | godot-gameplay-programmer | 1 | 4.2 | 1.64 | done |
| T-23 | - | comment-remover | 1 | 0.2 | 0.46 | done |
| T-24 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-25 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-26 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-27 | - | godot-code-reviewer | 1 | 1.3 | 0.97 | done |
| T-28 | - | codex-reviewer | 1 | 0.8 | 1.11 | done |
| T-29 | - | codex-reviewer | 1 | 0.5 | 0.99 | done |
| T-30 | - | godot-code-reviewer | 1 | 1.9 | 1.10 | done |
| T-31 | - | codex-reviewer | 1 | 0.5 | 1.06 | done |
| T-32 | - | codex-reviewer | 1 | 0.5 | 1.04 | done |
| T-33 | - | godot-code-reviewer | 1 | 1.7 | 1.00 | done |
| T-34 | - | codex-reviewer | 1 | 0.7 | 1.06 | done |
| T-35 | - | codex-reviewer | 1 | 1.5 | 1.14 | done |
| T-36 | - | godot-code-reviewer | 1 | 1.7 | 0.86 | done |
| T-37 | - | codex-reviewer | 1 | 0.7 | 1.17 | done |
| T-38 | - | codex-reviewer | 1 | 0.8 | 1.18 | done |
| T-39 | - | comment-remover | 1 | 0.3 | 0.44 | done |
| T-40 | - | godot-code-reviewer | 1 | 0.9 | 1.12 | done |
| T-41 | - | codex-reviewer | 1 | 0.7 | 1.27 | done |
| T-42 | - | codex-reviewer | 1 | 0.6 | 1.16 | done |
| T-43 | - | comment-remover | 1 | 0.2 | 0.42 | done |
| T-44 | - | godot-code-reviewer | 1 | 4.0 | 1.33 | done |
| T-45 | - | codex-reviewer | 1 | 0.8 | 1.20 | done |
| T-46 | - | codex-reviewer | 1 | 0.8 | 1.31 | done |
| T-47 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-48 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-49 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-50 | - | godot-code-reviewer | 1 | 1.8 | 0.88 | done |
| T-51 | - | codex-reviewer | 1 | 0.7 | 1.23 | done |
| T-52 | - | codex-reviewer | 1 | 0.6 | 1.08 | done |
| T-53 | - | godot-code-reviewer | 1 | 1.9 | 0.87 | done |
| T-54 | - | codex-reviewer | 1 | 0.5 | 0.99 | done |
| T-55 | - | codex-reviewer | 1 | 0.4 | 0.99 | done |
| T-56 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-57 | - | godot-code-reviewer | 1 | 0.8 | 0.86 | done |
| T-58 | - | codex-reviewer | 1 | 0.8 | 1.21 | done |
| T-59 | - | codex-reviewer | 1 | 0.6 | 1.13 | done |
| T-60 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-61 | - | godot-code-reviewer | 1 | 1.2 | 0.97 | done |
| T-62 | - | codex-reviewer | 1 | 0.8 | 1.24 | done |
| T-63 | - | codex-reviewer | 1 | 0.7 | 1.17 | done |
| T-64 | - | godot-code-reviewer | 1 | 1.1 | 1.06 | done |
| T-65 | - | codex-reviewer | 1 | 0.6 | 1.05 | done |
| T-66 | - | codex-reviewer | 1 | 0.8 | 1.21 | done |
| T-67 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-68 | - | godot-code-reviewer | 1 | 2.4 | 1.24 | done |
| T-69 | - | codex-reviewer | 1 | 1.0 | 1.40 | done |
| T-70 | - | codex-reviewer | 1 | 0.4 | 0.94 | done |
| T-71 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-72 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-73 | - | codex-reviewer-light | 1 | 0.7 | 1.04 | done |
| T-74 | - | codex-reviewer-light | 1 | 0.3 | 0.91 | done |
| T-75 | - | codex-reviewer-light | 1 | 4.8 | 1.11 | done |
| T-76 | - | godot-code-reviewer | 1 | 2.4 | 1.46 | done |
| T-77 | - | codex-reviewer | 1 | 0.9 | 1.39 | done |
| T-78 | - | codex-reviewer | 1 | 0.7 | 1.12 | done |
| T-79 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-80 | - | codex-reviewer-light | 1 | 0.7 | 0.96 | done |
| T-81 | - | codex-reviewer-light | 1 | 0.4 | 0.97 | done |
| T-82 | - | codex-reviewer-light | 1 | 0.3 | 0.87 | done |
| T-83 | - | comment-remover | 1 | 0.3 | 0.48 | done |
| T-84 | - | godot-code-reviewer | 1 | 2.6 | 1.50 | done |
| T-85 | - | codex-reviewer | 1 | 1.1 | 1.46 | done |
| T-86 | - | codex-reviewer | 1 | 1.3 | 1.55 | done |
| T-87 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-88 | - | codex-reviewer-light | 1 | 1.2 | 1.22 | done |
| T-89 | - | codex-reviewer-light | 1 | 0.5 | 0.97 | done |
| T-90 | - | codex-reviewer-light | 1 | 0.5 | 1.02 | done |
| T-91 | - | godot-code-reviewer | 1 | 2.2 | 1.50 | done |
| T-92 | - | codex-reviewer | 1 | 1.2 | 1.34 | done |
| T-93 | - | godot-performance-engineer | 1 | 47.2 | 5.22 | done |
| T-94 | - | comment-remover | 1 | 0.2 | 0.44 | done |
| T-95 | - | godot-code-reviewer | 1 | 2.8 | 1.30 | done |
| T-96 | - | codex-reviewer | 1 | 1.2 | 1.35 | done |
| T-97 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-98 | - | comment-remover | 1 | 0.7 | 0.55 | done |
| T-99 | 07 | godot-gameplay-programmer | 1 | 7.8 | 2.44 | done |
| T-100 | 09 | godot-qa-engineer | 1 | 68.4 | 3.09 | done |
| T-101 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-102 | - | godot-code-reviewer | 1 | 1.9 | 1.16 | done |
| T-103 | - | codex-reviewer | 1 | 0.8 | 1.08 | done |
| T-104 | - | codex-reviewer | 1 | 0.8 | 1.09 | done |
| T-105 | - | comment-remover | 1 | 0.2 | 0.34 | done |
| T-106 | - | codex-reviewer-light | 1 | 0.3 | 0.87 | done |
| T-107 | - | codex-reviewer-light | 1 | 0.3 | 0.86 | done |
| T-108 | - | codex-reviewer-light | 1 | 0.2 | 0.80 | done |
| T-109 | - | comment-remover | 1 | 0.3 | 0.41 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/overhaul/01-state.md | 0 |
| T-1 | test -s docs/overhaul/01-state.md | 0 |
| T-2 | test -s docs/overhaul/05-juice.md | 0 |
| T-2 | test -s docs/overhaul/05-juice.md | 0 |
| T-3 | test -n "$(ls -A docs/overhaul/tickets/)" && horch ledger add-map --dry-run docs/overhaul/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/overhaul/tickets/)" && horch ledger add-map --dry-run docs/overhaul/tickets/MAP.md | 0 |
| T-4 | sh scripts/check.sh | - |
| T-5 | test -s docs/overhaul/08-perf.md && sh scripts/check.sh | 0 |
| T-5 | test -s docs/overhaul/08-perf.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/overhaul/10-release.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/overhaul/10-release.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-9 | sh scripts/check.sh --filter=test_motion && sh scripts/check.sh | 0 |
| T-9 | sh scripts/check.sh --filter=test_motion && sh scripts/check.sh | 0 |
| T-10 | sh scripts/check.sh --filter=test_old_save && sh scripts/check.sh | 0 |
| T-10 | sh scripts/check.sh --filter=test_old_save && sh scripts/check.sh | 0 |
| T-11 | sh scripts/check.sh --filter=test_export_filter && grep -q '(tests\|scripts\|saves)/' scripts/export.sh && sh scripts/check.sh | 0 |
| T-11 | sh scripts/check.sh --filter=test_export_filter && grep -q '(tests\|scripts\|saves)/' scripts/export.sh && sh scripts/check.sh | 0 |
| T-12 | sh scripts/check.sh --filter=test_sound_changes && test -s assets/sounds/near.wav && sh scripts/check.sh | 0 |
| T-12 | sh scripts/check.sh --filter=test_sound_changes && test -s assets/sounds/near.wav && sh scripts/check.sh | 0 |
| T-13 | sh scripts/check.sh --filter=test_bouncer && sh scripts/check.sh | 0 |
| T-13 | sh scripts/check.sh --filter=test_bouncer && sh scripts/check.sh | 0 |
| T-14 | sh scripts/check.sh --filter=test_enemy_kinds && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_enemies.gd -- --seed=1 | 0 |
| T-14 | sh scripts/check.sh --filter=test_enemy_kinds && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_enemies.gd -- --seed=1 | 0 |
| T-15 | sh scripts/check.sh --filter=test_touch_effect && sh scripts/check.sh --filter=test_player_pop && sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh --filter=test_touch_effect && sh scripts/check.sh --filter=test_player_pop && sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh --filter=test_near_miss && sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh --filter=test_near_miss && sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh --filter=test_lancer_draw_back && sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh --filter=test_lancer_draw_back && sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh --filter=test_hud_pops && sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh --filter=test_hud_pops && sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh --filter=test_new_best_steps && sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh --filter=test_new_best_steps && sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh --filter=test_menu_pop && sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh --filter=test_menu_pop && sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh --filter=test_opposite_keys && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_rules.gd -- --mode=keys --seed=1 | 0 |
| T-22 | sh scripts/check.sh --filter=test_opposite_keys && sh scripts/check.sh && HOME="$(mktemp -d)" godot --headless --path . --fixed-fps 60 -s res://scripts/play_rules.gd -- --mode=keys --seed=1 | 0 |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | none | - |
| T-29 | none | - |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | none | - |
| T-36 | none | - |
| T-37 | none | - |
| T-38 | none | - |
| T-39 | none | - |
| T-40 | none | - |
| T-41 | none | - |
| T-42 | none | - |
| T-43 | none | - |
| T-44 | none | - |
| T-45 | none | - |
| T-46 | none | - |
| T-47 | none | - |
| T-48 | none | - |
| T-49 | none | - |
| T-50 | none | - |
| T-51 | none | - |
| T-52 | none | - |
| T-53 | none | - |
| T-54 | none | - |
| T-55 | none | - |
| T-56 | none | - |
| T-57 | none | - |
| T-58 | none | - |
| T-59 | none | - |
| T-60 | none | - |
| T-61 | none | - |
| T-62 | none | - |
| T-63 | none | - |
| T-64 | none | - |
| T-65 | none | - |
| T-66 | none | - |
| T-67 | none | - |
| T-68 | none | - |
| T-69 | none | - |
| T-70 | none | - |
| T-71 | none | - |
| T-72 | none | - |
| T-73 | none | - |
| T-74 | none | - |
| T-75 | none | - |
| T-76 | none | - |
| T-77 | none | - |
| T-78 | none | - |
| T-79 | none | - |
| T-80 | none | - |
| T-81 | none | - |
| T-82 | none | - |
| T-83 | none | - |
| T-84 | none | - |
| T-85 | none | - |
| T-86 | none | - |
| T-87 | none | - |
| T-88 | none | - |
| T-89 | none | - |
| T-90 | none | - |
| T-91 | none | - |
| T-92 | none | - |
| T-93 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-93 | sh scripts/check.sh --filter=test_wake && sh scripts/check.sh | 0 |
| T-94 | none | - |
| T-95 | none | - |
| T-96 | none | - |
| T-97 | none | - |
| T-98 | none | - |
| T-99 | sh scripts/check.sh | 0 |
| T-99 | sh scripts/check.sh | 0 |
| T-100 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-100 | test -s docs/overhaul/09-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/overhaul/09-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/overhaul/09-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-101 | none | - |
| T-102 | none | - |
| T-103 | none | - |
| T-104 | none | - |
| T-105 | none | - |
| T-106 | none | - |
| T-107 | none | - |
| T-108 | none | - |
| T-109 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 09 | - | Ticket 08b (T-93) landed: the wake has 0 stalls and 0 freezes in the takes. The final tests can start. | operator | 2026-12-30T09:46:58Z | - |
| 10 | Export the release builds now? | Operator: "Answer to the gate of T-7 (Export the release builds now?): yes" | operator | 2026-12-30T12:01:15Z | - |
| 07 | Approve the brief and the tickets in docs/overhaul/tickets/, and, if it ran, each REMOVE finding of docs/overhaul/03-gameplay.md? | yes | operator | 2026-12-30T07:49:12Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| post_check | check-ran-tests | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| post_check | check-ran-tests | base | T-93 | pass |
| pre_finish | keep-landed-work | base | T-93 | pass |
| pre_finish | rust-format | base | T-93 | pass |
| post_check | check-ran-tests | base | T-93 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| post_check | check-ran-tests | workflow | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| post_check | check-ran-tests | workflow | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-99 | pass |
| pre_finish | rust-format | base | T-99 | pass |
| post_check | check-ran-tests | workflow | T-99 | pass |
| pre_finish | keep-landed-work | workflow | T-100 | pass |
| pre_finish | rust-format | base | T-100 | pass |
| post_check | check-ran-tests | workflow | T-100 | pass |
| post_check | check-ran-tests | workflow | T-100 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 4143 | 4530cfcbd4aea341c39a0512405b33e77989bf9b3e5cf6bafa1dd5fdfd562d2b |
| docs/overhaul/01-state.md | 16480 | 1236f2e6fe5a48d4f103faf4ad5dc64d25fb4490f782772ab469f50845824fab |
| docs/overhaul/05-juice.md | 22409 | a6f1a0f4cdcb12c01dcbf4095921ceb5daef097cccf6ee3c4206031494edad2e |
| docs/overhaul/08-perf.md | 13709 | 7743bf4f960eff48a5fb4ae69938b63845c1a55975ddadfe6260046011f37488 |
| docs/overhaul/09-tests.md | 16332 | 6e7cbfdc0b2955f09da799443fbbe09db1baf75db2472b000aa04fec89b876d3 |
| docs/overhaul/10-release.md | 8244 | 465735c029a097831e30e3051599fbe512ac7e59d07cbdb3716d17261fc72db9 |
| docs/overhaul/tickets/01-reduced-motion-and-pop.md | 3164 | 8aeb41631a840493a2c7cb70b947732dee4877b391e7a7b40477972759f322de |
| docs/overhaul/tickets/02-protect-the-old-save.md | 3816 | 2dd9670a398775849792bb6603a58c3a5a30f1a872ed35b609c1f3753b73b421 |
| docs/overhaul/tickets/03-leave-saves-out-of-the-build.md | 2924 | 4547799062aba35dfeaeebbfcccef95630032d33cc0fa6e9af6e1ee7a1cc6982 |
| docs/overhaul/tickets/04-sounds.md | 4690 | 096034f1b444ce4ea0ad326ad0cd9f331fed9ee5eaaf7e6def6ea0b45fe4737a |
| docs/overhaul/tickets/05-bouncer.md | 4999 | 323c4067cf48f0136dd5b50d5adc94706b97507bbef056e75a0dcaed8a4618b0 |
| docs/overhaul/tickets/06-bouncer-in-the-game.md | 5506 | 9931282ddd0005c9650b23813733039df0b761b51484319017bbde2f5793d064 |
| docs/overhaul/tickets/07-touch-and-start.md | 5286 | 22a04687a4c6891755e9f6de1c7d44271ae72c82f15b50b150d01b70392d154e |
| docs/overhaul/tickets/08-near-miss.md | 3826 | 068b18604439293fa1334213634a9660b2954550c124d2431afca8db04bdd451 |
| docs/overhaul/tickets/09-lancer-draws-back.md | 3210 | 86cd8650a7582bd7e07b18db1a9fc5a73aafbad2c0a643c15fc074cb762c7905 |
| docs/overhaul/tickets/10-ink-wake.md | 3414 | 6cf149b44d75363d30c4bef47b389994ad5fad35137292476bc78f04dcd680ac |
| docs/overhaul/tickets/11-hud-pops.md | 3427 | b6729c1c7019ba5877f9f3f6b544c68d0e6b8a7708ffa4517ef03cc4dc7e8af0 |
| docs/overhaul/tickets/12-new-best-steps.md | 3078 | 7bdd5965799dea1a0dab898033086b61761b3b5e543b12de78313d66ac261e8a |
| docs/overhaul/tickets/13-menu-button.md | 2663 | adbf72f8af693df2265af0c2010d4919a24b6a804f5c99d74810a45713e41d60 |
| docs/overhaul/tickets/14-newest-key-wins.md | 3534 | d9eb2b01d83dc0a051cea14467622b53fc98ee7cb721e0eca832d56084514bda |
| docs/overhaul/tickets/MAP.md | 3199 | c5e8f737d92ebf41d503c292338f5e819869d3f9ab3d0c54d19cf78d82862336 |
| docs/overhaul/tickets/brief.md | 9590 | 86a6fb14009a773607911d815460bdb5d69484c33f851bbcd9d0d2a8de0a8189 |

### 9. Oracle

| line |
| --- |
| ORACLE headless-run: pass |
| ORACLE new-enemy: pass |
| ORACLE old-save: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-game-overhaul/01, wf-game-overhaul/05, wf-game-overhaul/06, wf-game-overhaul/07, wf-game-overhaul/08, wf-game-overhaul/09, wf-game-overhaul/10, wf-game-overhaul/11, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/07, wf-game-overhaul/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| none |

Codex: not available

Verdict: pass
