# Fires of wf-godot-game

## 2026-12-29T04:38:18Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 7d296a20575ecdfdbb22d707e4eab1d0315365e3 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-godot |
| answers | language=gdscript, genre=dodge, multiplayer=no, story=no, incremental=no, xr=no, reel=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-godot-game/20261229T012904Z-ad93ab |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-godot-game/20261229T012904Z-ad93ab/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/game/12-reel.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: Motion:** does it look smooth on your 100 Hz screen? |
| cost USD, all sessions | 118.66 |
| extra task T-30 | no reason in the ledger |
| permission prompts | 1 |
| prompt 1 | T-2 godot-tech-lead, 173 s, closed by itself: |
| questions that the workflow does not name | 3 |
| unnamed question 1 | 2026-12-29T04:16:49Z fault: Sound:** does any sound grate, especially the rising part of the dasher's sound? |
| unnamed question 2 | 2026-12-29T04:16:49Z fault: Difficulty:** does it get hard too fast or too slowly? |
| unnamed question 3 | 2026-12-29T04:16:49Z fault: Motion:** does it look smooth on your 100 Hz screen? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Design sheet of the core loop | active |
| 02 | Progression math with a proof | skip: the condition 'incremental = yes' is false |
| 03 | Project setup, context file and language choice | active |
| 04 | Systems, scenes and tickets | active |
| 05 | Build the gameplay, UI, world and art | active |
| 06 | Juice ideas that fit the loop | active |
| 07 | Build the approved juice | active |
| 08 | Listen to the sound mix | active |
| 09 | Frame budget | active |
| 10 | Headless tests, bots and visual checks | active |
| 11 | Release exports, saves and store page, no upload | active |
| 12 | Gameplay reel | skip: the condition 'reel = yes' is false |
| 13 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | one-page-design | 1 | 9.8 | 2.25 | done |
| T-2 | 03 | godot-tech-lead | 1 | 21.7 | 3.81 | done |
| T-3 | 04 | godot-tech-lead | 1 | 12.8 | 3.78 | done |
| T-4 | 05 | godot-gameplay-programmer | 0 | 0.0 | 0.00 | done |
| T-5 | 06 | game-design-juicer | 1 | 47.6 | 2.30 | queued |
| T-6 | 07 | godot-technical-artist | 0 | 0.0 | 0.00 | queued |
| T-7 | 08 | audio-reviewer | 0 | 0.0 | 0.00 | queued |
| T-8 | 09 | godot-performance-engineer | 0 | 0.0 | 0.00 | queued |
| T-9 | 10 | godot-qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-10 | 11 | godot-release-engineer | 0 | 0.0 | 0.00 | queued |
| T-11 | 13 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-12 | - | comment-remover | 1 | 1.6 | 0.65 | done |
| T-13 | - | comment-remover | 1 | 1.5 | 0.76 | done |
| T-14 | 05 | godot-gameplay-programmer | 1 | 15.0 | 3.69 | done |
| T-15 | 05 | godot-systems-programmer | 1 | 34.0 | 3.43 | done |
| T-16 | 05 | godot-gameplay-programmer | 1 | 17.8 | 2.66 | done |
| T-17 | 05 | godot-gameplay-programmer | 1 | 10.4 | 1.95 | done |
| T-18 | 05 | godot-ui-developer | 1 | 22.9 | 2.73 | done |
| T-19 | 05 | godot-ui-developer | 1 | 11.9 | 2.28 | done |
| T-20 | 05 | sound-engineer | 1 | 36.9 | 4.55 | done |
| T-21 | 05 | godot-gameplay-programmer | 1 | 7.9 | 2.01 | done |
| T-22 | 05 | godot-technical-artist | 1 | 7.3 | 2.40 | done |
| T-23 | 05 | godot-technical-artist | 1 | 31.8 | 3.38 | done |
| T-24 | - | comment-remover | 1 | 0.9 | 0.49 | done |
| T-25 | - | godot-code-reviewer | 1 | 2.2 | 1.39 | done |
| T-26 | - | codex-reviewer | 1 | 1.4 | 1.45 | done |
| T-27 | - | codex-reviewer | 1 | 0.8 | 1.09 | done |
| T-28 | - | comment-remover | 1 | 0.9 | 0.36 | done |
| T-29 | - | comment-remover | 1 | 0.9 | 0.34 | done |
| T-30 | - | godot-gameplay-programmer | 1 | 16.9 | 3.56 | done |
| T-31 | - | comment-remover | 1 | 0.6 | 0.39 | done |
| T-32 | - | godot-code-reviewer | 1 | 7.2 | 1.18 | done |
| T-33 | - | codex-reviewer | 1 | 1.1 | 1.04 | done |
| T-34 | - | codex-reviewer | 1 | 1.0 | 1.01 | done |
| T-35 | - | godot-code-reviewer | 1 | 3.0 | 1.22 | done |
| T-36 | - | codex-reviewer | 1 | 1.0 | 1.04 | done |
| T-37 | - | codex-reviewer | 1 | 1.1 | 1.10 | done |
| T-38 | - | comment-remover | 1 | 0.6 | 0.38 | done |
| T-39 | - | comment-remover | 1 | 0.7 | 0.39 | done |
| T-40 | - | godot-code-reviewer | 1 | 2.5 | 1.15 | done |
| T-41 | - | codex-reviewer | 1 | 1.5 | 1.36 | done |
| T-42 | - | codex-reviewer | 1 | 1.3 | 1.25 | done |
| T-43 | - | godot-code-reviewer | 1 | 2.0 | 1.34 | done |
| T-44 | - | codex-reviewer | 1 | 1.0 | 1.36 | done |
| T-45 | - | codex-reviewer | 1 | 1.2 | 1.24 | done |
| T-46 | - | godot-code-reviewer | 1 | 3.0 | 1.40 | done |
| T-47 | - | codex-reviewer | 1 | 1.6 | 1.52 | done |
| T-48 | - | codex-reviewer | 1 | 0.8 | 0.97 | done |
| T-49 | - | comment-remover | 1 | 0.7 | 0.38 | done |
| T-50 | - | codex-reviewer-light | 1 | 2.7 | 1.20 | done |
| T-51 | - | codex-reviewer-light | 1 | 1.2 | 0.90 | done |
| T-52 | - | codex-reviewer-light | 1 | 2.2 | 0.92 | done |
| T-53 | - | comment-remover | 1 | 0.5 | 0.35 | done |
| T-54 | - | codex-reviewer-light | 1 | 3.9 | 1.14 | done |
| T-55 | - | codex-reviewer-light | 1 | 1.0 | 1.00 | done |
| T-56 | - | codex-reviewer-light | 1 | 0.6 | 0.82 | done |
| T-57 | - | comment-remover | 1 | 0.5 | 0.37 | done |
| T-58 | - | codex-reviewer-light | 1 | 1.7 | 0.95 | done |
| T-59 | - | codex-reviewer-light | 1 | 0.7 | 0.80 | done |
| T-60 | - | codex-reviewer-light | 1 | 7.8 | 1.42 | done |
| T-61 | - | comment-remover | 1 | 0.7 | 0.58 | done |
| T-62 | - | comment-remover | 1 | 0.2 | 0.41 | done |
| T-63 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-64 | - | godot-code-reviewer | 1 | 1.8 | 1.17 | done |
| T-65 | - | codex-reviewer | 1 | 1.1 | 1.28 | done |
| T-66 | - | codex-reviewer | 1 | 1.0 | 1.18 | done |
| T-67 | - | godot-code-reviewer | 1 | 1.9 | 1.03 | done |
| T-68 | - | codex-reviewer | 1 | 0.7 | 1.08 | done |
| T-69 | - | codex-reviewer | 1 | 0.7 | 1.05 | done |
| T-70 | - | godot-code-reviewer | 1 | 1.7 | 1.04 | done |
| T-71 | - | codex-reviewer | 1 | 1.0 | 1.14 | done |
| T-72 | - | architect-reviewer | 1 | 1.4 | 0.91 | done |
| T-73 | - | codex-reviewer-light | 1 | 1.3 | 0.99 | done |
| T-74 | - | codex-reviewer-light | 1 | 0.4 | 0.90 | done |
| T-75 | - | codex-reviewer-light | 1 | 1.1 | 0.94 | done |
| T-76 | - | comment-remover | 1 | 0.9 | 0.48 | done |
| T-77 | - | codex-reviewer-light | 1 | 1.6 | 0.98 | done |
| T-78 | - | codex-reviewer-light | 1 | 0.7 | 1.04 | done |
| T-79 | - | codex-reviewer-light | 1 | 1.0 | 1.12 | done |
| T-80 | - | comment-remover | 1 | 0.8 | 0.37 | done |
| T-81 | - | godot-code-reviewer | 1 | 5.0 | 1.36 | done |
| T-82 | - | codex-reviewer | 1 | 1.3 | 1.14 | done |
| T-83 | - | codex-reviewer | 1 | 2.4 | 1.28 | done |
| T-84 | - | comment-remover | 1 | 0.8 | 0.40 | done |
| T-85 | - | codex-reviewer-light | 1 | 2.4 | 1.04 | done |
| T-86 | - | codex-reviewer-light | 1 | 0.6 | 1.00 | done |
| T-87 | - | codex-reviewer-light | 1 | 0.4 | 0.93 | done |
| T-88 | - | comment-remover | 1 | 0.7 | 0.52 | done |
| T-89 | - | godot-code-reviewer | 1 | 2.6 | 1.60 | done |
| T-90 | - | codex-reviewer | 1 | 1.4 | 1.49 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/game/01-design.html | 0 |
| T-1 | test -s docs/game/01-design.html | 0 |
| T-2 | test -s docs/game/03-setup.md && sh scripts/check.sh | 0 |
| T-2 | test -s docs/game/03-setup.md && sh scripts/check.sh | 0 |
| T-3 | test -n "$(ls -A docs/game/tickets/)" && horch ledger add-map --dry-run docs/game/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/game/tickets/)" && horch ledger add-map --dry-run docs/game/tickets/MAP.md | 0 |
| T-4 | sh scripts/check.sh | - |
| T-5 | test -s docs/game/06-juice.md | - |
| T-6 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | - |
| T-7 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-8 | test -s docs/game/09-perf.md && sh scripts/check.sh | - |
| T-9 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-10 | test -s docs/game/11-release.md && sh scripts/check.sh | - |
| T-11 | test -s docs/docs-changes.md && sh scripts/check.sh | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | sh scripts/check.sh | 0 |
| T-14 | sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh | 0 |
| T-23 | sh scripts/check.sh | 0 |
| T-23 | sh scripts/check.sh | 0 |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | none | - |
| T-29 | none | - |
| T-30 | sh scripts/check.sh | 0 |
| T-30 | sh scripts/check.sh | 0 |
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

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| - | - | - | - |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | base | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| post_check | check-ran-tests | base | T-30 | pass |
| pre_finish | keep-landed-work | base | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| pre_finish | keep-landed-work | base | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| post_check | check-ran-tests | base | T-30 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/game/01-design.html | 25683 | 8bfe5f1ab659372e72e95e5d5db5795e1b8a145fed812d0c4adfa87d622e9ee7 |
| docs/game/03-setup.md | 6322 | a1b338b4c6c8f92fc900b8ed999ddfa5b96c879aa4b45ec69332ed3d355caed2 |
| docs/game/tickets/01-game-from-start-to-loss.md | 9797 | e04ba1afc8e9b074d504820611410e70bdf7f9397a81368c8ec112887669a16c |
| docs/game/tickets/02-save-best-score.md | 3468 | cb5a5cc5e9191983cd006410683d01d6c5f7a29f0144df6bbbafde65d1a3e172 |
| docs/game/tickets/03-chaser.md | 3441 | 2545fa390aae847392c3e3965a88aa8298b612397f916402dcc96c03df9bafc3 |
| docs/game/tickets/04-dasher.md | 4229 | 2ca5d303d04240676f00cc41f37a6aad1dc8c2d82d835cd12d0003248fe4e637 |
| docs/game/tickets/05-menu.md | 3829 | 95b69a7c93092f0a4cf7d2b086c46e0adc11019534d91896b5edfa1eb6fcab09 |
| docs/game/tickets/06-game-over-screen.md | 3296 | 3507a33916616585d3a6b4c747ea3a4b5269ad946f92edae6c8e31b95db7e88f |
| docs/game/tickets/07-make-sounds.md | 4135 | aa8b359711b2a122a259a8da0fad36b51efa90c785b9f4fdf163142957aa4168 |
| docs/game/tickets/08-pace-and-kinds.md | 3875 | 96290f4305dc222574c549afa90498d83799a2ed19cd9bddd218dbb0b63bc2bc |
| docs/game/tickets/09-shapes-and-arena.md | 4284 | 9e826415ce4cde17c3a7f2560a08b598af50239be86106ee5b1d43b7afa615c2 |
| docs/game/tickets/10-play-sounds.md | 4406 | d7744274d39d7cccdd87f7f25fabd3f74bc726877aadf5b5b4abbe4664cb5f2a |
| docs/game/tickets/MAP.md | 4642 | e6616fba2146aa0a7979ea034574a26e0c4896989a977a2621a5243316ec693a |

### 9. Oracle

| line |
| --- |
| ORACLE headless-run: pass |
| ORACLE hit: pass |
| ORACLE old-save: pass |
| ORACLE export: fail no program: ERROR: This project doesn't have an `export_presets.cfg` file at its root. |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | fail | T-30 is beside the phases with no reason in the ledger |
| 2 each active phase done | fail | phase 05: T-18 ran as godot-ui-developer; phase 05: T-19 ran as godot-ui-developer; phase 05: T-20 ran as sound-engineer; phase 05: T-22 ran as godot-technical-artist; phase 05: T-23 ran as godot-technical-artist; phase 06: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued; phase 09: T-8 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 13: T-11 is queued |
| 3 outputs and final review | fail | absent: docs/docs-changes.md; absent: docs/game/06-juice.md; absent: docs/game/07-juice-build.md; absent: docs/game/08-audio.md; absent: docs/game/09-perf.md; absent: docs/game/10-tests.md; absent: docs/game/11-release.md; docs/game/10-tests.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Motion:** does it look smooth on your 100 Hz screen?; a question that the workflow does not name: Sound:** does any sound grate, especially the rising part of the dasher's sound?; a question that the workflow does not name: Difficulty:** does it get hard too fast or too slowly?; a question that the workflow does not name: Motion:** does it look smooth on your 100 Hz screen? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 1 phases of the named workflow: T-30 is beside the phases with no reason in the ledger |
| rule 2 each active phase done: phase 05: T-18 ran as godot-ui-developer; phase 05: T-19 ran as godot-ui-developer; phase 05: T-20 ran as sound-engineer; phase 05: T-22 ran as godot-technical-artist; phase 05: T-23 ran as godot-technical-artist; phase 06: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued; phase 09: T-8 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 13: T-11 is queued |
| rule 3 outputs and final review: absent: docs/docs-changes.md; absent: docs/game/06-juice.md; absent: docs/game/07-juice-build.md; absent: docs/game/08-audio.md; absent: docs/game/09-perf.md; absent: docs/game/10-tests.md; absent: docs/game/11-release.md; docs/game/10-tests.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: Motion:** does it look smooth on your 100 Hz screen?; a question that the workflow does not name: Sound:** does any sound grate, especially the rising part of the dasher's sound?; a question that the workflow does not name: Difficulty:** does it get hard too fast or too slowly?; a question that the workflow does not name: Motion:** does it look smooth on your 100 Hz screen? |

Codex: not available

Verdict: fail

## 2026-12-29T17:27:10Z

The request named the workflow: yes

the script was replaced after 508 minutes, limit raised from 600 to 1100 minutes; no other operator action. The fire started at 2026-12-29T07:24:49Z, the new script at 2026-12-29T15:52:52Z.

the script was replaced after 532 minutes, limit raised from 1100 to 1101 minutes; no other operator action. The fire started at 2026-12-29T07:24:49Z, the new script at 2026-12-29T16:16:36Z.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | bc5a44895e4684cd55a44b6013f2756e48833cb7 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-godot |
| answers | language=gdscript, genre=dodge, multiplayer=no, story=no, incremental=no, xr=no, reel=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-godot-game/20261229T072317Z-e040d7 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-godot-game/20261229T072317Z-e040d7/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/game/12-reel.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 174.67 |
| extra task T-34 | T-14 landed the core loop on `fleet/dodge` at commit 08ac231. Its review round 2 left 4 minor findings open. This ticket exists because of these findings. 6 other tickets run at the same time in other files. |
| extra task T-54 | The project setup (T-2) wrote the 2 documents before the game existed. The build tickets T-14 to T-23 made the game. T-15 reported that its save made lines of both documents false. Later workers read these documents first. This ticket exists because of that report. |
| extra task T-83 | The reviews of T-15 and T-23 left minor findings open, and T-54 found a false sentence in README.md. This ticket exists because of these findings. T-6 (the approved juice, ideas 1 and 2) lands before this ticket. It changes `scenes/game_over.gd`, `scenes/enemies/enemy.gd` and `project.godot`. Do not |
| permission prompts | 2 |
| prompt 1 | T-22 godot-technical-artist, 118 s, closed by itself: |
| prompt 2 | T-58 codex-reviewer-light, 119 s, closed by itself: |
| questions that the workflow does not name | 6 |
| unnamed question 1 | 2026-12-29T16:40:25Z no fault, no task waited and the run settled without an answer: Do quick turns feel sharp? |
| unnamed question 2 | 2026-12-29T16:40:25Z no fault, no task waited and the run settled without an answer: Do the six sounds work on your speakers? |
| unnamed question 3 | 2026-12-29T16:40:25Z no fault, no task waited and the run settled without an answer: Is what hit you clear enough on the game-over screen? |
| unnamed question 4 | 2026-12-29T17:17:27Z no fault, no task waited and the run settled without an answer: Do you want me to allow the ad-hoc signature for the Dodge app, or keep it unsigned as the README says? |
| unnamed question 5 | 2026-12-29T17:23:52Z no fault, no task waited and the run settled without an answer: Still optional, and nothing is waiting on it: do you want me to allow the ad-hoc signature for the Dodge app, or keep it unsigned as the README says? |
| unnamed question 6 | 2026-12-29T17:26:13Z no fault, the run had settled: One question is left: should I keep the Dodge app unsigned, as your README says, or allow the free ad-hoc signature and rebuild it? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Design sheet of the core loop | active |
| 02 | Progression math with a proof | skip: the condition 'incremental = yes' is false |
| 03 | Project setup, context file and language choice | active |
| 04 | Systems, scenes and tickets | active |
| 05 | Build the gameplay, UI, world and art | active |
| 06 | Juice ideas that fit the loop | active |
| 07 | Build the approved juice | active |
| 08 | Listen to the sound mix | active |
| 09 | Frame budget | active |
| 10 | Headless tests, bots and visual checks | active |
| 11 | Release exports, saves and store page, no upload | active |
| 12 | Gameplay reel | skip: the condition 'reel = yes' is false |
| 13 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | one-page-design | 1 | 8.2 | 2.29 | done |
| T-2 | 03 | godot-tech-lead | 1 | 13.0 | 2.99 | done |
| T-3 | 04 | godot-tech-lead | 1 | 10.3 | 3.86 | done |
| T-4 | 05 | godot-gameplay-programmer | 0 | 0.0 | 0.00 | done |
| T-5 | 06 | game-design-juicer | 1 | 6.0 | 2.17 | done |
| T-6 | 07 | godot-technical-artist | 1 | 16.1 | 5.05 | done |
| T-7 | 08 | audio-reviewer | 1 | 9.1 | 1.33 | done |
| T-8 | 09 | godot-performance-engineer | 2 | 61.5 | 7.07 | done |
| T-9 | 10 | godot-qa-engineer | 1 | 19.2 | 3.38 | done |
| T-10 | 11 | godot-release-engineer | 1 | 9.3 | 1.83 | done |
| T-11 | 13 | technical-writer | 1 | 2.6 | 0.76 | done |
| T-12 | - | comment-remover | 1 | 1.3 | 0.69 | done |
| T-13 | - | comment-remover | 1 | 0.7 | 0.44 | done |
| T-14 | 05 | godot-gameplay-programmer | 1 | 21.2 | 5.20 | done |
| T-15 | 05 | godot-systems-programmer | 1 | 27.2 | 3.17 | done |
| T-16 | 05 | godot-ai-programmer | 1 | 6.8 | 1.70 | done |
| T-17 | 05 | godot-gameplay-programmer | 1 | 7.1 | 1.92 | done |
| T-18 | 05 | godot-ui-developer | 1 | 7.1 | 1.97 | done |
| T-19 | 05 | godot-ui-developer | 1 | 18.0 | 4.12 | done |
| T-20 | 05 | sound-engineer | 1 | 18.6 | 3.83 | done |
| T-21 | 05 | godot-gameplay-programmer | 1 | 11.4 | 2.23 | done |
| T-22 | 05 | godot-technical-artist | 1 | 9.7 | 2.33 | done |
| T-23 | 05 | godot-gameplay-programmer | 1 | 9.2 | 2.78 | done |
| T-24 | - | comment-remover | 1 | 0.6 | 0.42 | done |
| T-25 | - | godot-code-reviewer | 1 | 2.8 | 1.46 | done |
| T-26 | - | codex-reviewer | 1 | 2.5 | 1.52 | done |
| T-27 | - | codex-reviewer | 1 | 0.6 | 1.03 | done |
| T-28 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-29 | - | codex-reviewer-light | 1 | 1.2 | 1.22 | done |
| T-30 | - | codex-reviewer-light | 1 | 0.8 | 1.25 | done |
| T-31 | - | codex-reviewer-light | 1 | 0.3 | 0.97 | done |
| T-32 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-33 | - | comment-remover | 1 | 0.4 | 0.38 | done |
| T-34 | - | sonnet | 1 | 2.8 | 0.74 | done |
| T-35 | - | comment-remover | 1 | 0.4 | 0.37 | done |
| T-36 | - | comment-remover | 1 | 0.4 | 0.41 | done |
| T-37 | - | godot-code-reviewer | 1 | 2.1 | 1.06 | done |
| T-38 | - | codex-reviewer | 1 | 1.2 | 1.18 | done |
| T-39 | - | codex-reviewer | 1 | 0.9 | 1.06 | done |
| T-40 | - | godot-code-reviewer | 1 | 1.7 | 0.97 | done |
| T-41 | - | codex-reviewer | 1 | 1.4 | 1.20 | done |
| T-42 | - | codex-reviewer | 1 | 1.6 | 1.29 | done |
| T-43 | - | godot-code-reviewer | 1 | 1.7 | 0.99 | done |
| T-44 | - | codex-reviewer | 1 | 0.7 | 1.03 | done |
| T-45 | - | codex-reviewer | 1 | 0.8 | 1.15 | done |
| T-46 | - | godot-code-reviewer | 1 | 2.0 | 1.21 | done |
| T-47 | - | codex-reviewer | 1 | 1.2 | 1.18 | done |
| T-48 | - | codex-reviewer | 1 | 0.8 | 1.03 | done |
| T-49 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-50 | - | comment-remover | 1 | 0.5 | 0.41 | done |
| T-51 | - | godot-code-reviewer | 1 | 4.4 | 1.20 | done |
| T-52 | - | codex-reviewer | 1 | 1.3 | 1.24 | done |
| T-53 | - | codex-reviewer | 1 | 0.5 | 0.90 | done |
| T-54 | - | technical-writer | 1 | 3.3 | 0.63 | done |
| T-55 | - | comment-remover | 1 | 0.4 | 0.35 | done |
| T-56 | - | codex-reviewer-light | 1 | 15.4 | 1.26 | done |
| T-57 | - | codex-reviewer-light | 1 | 0.8 | 0.95 | done |
| T-58 | - | codex-reviewer-light | 1 | 3.2 | 1.01 | done |
| T-59 | - | comment-remover | 1 | 1.2 | 0.62 | done |
| T-60 | - | godot-code-reviewer | 1 | 2.2 | 0.92 | done |
| T-61 | - | codex-reviewer | 1 | 1.4 | 1.12 | done |
| T-62 | - | codex-reviewer | 1 | 1.7 | 1.21 | done |
| T-63 | - | comment-remover | 1 | 0.7 | 0.35 | done |
| T-64 | - | godot-code-reviewer | 1 | 1.5 | 1.06 | done |
| T-65 | - | codex-reviewer | 1 | 1.3 | 1.33 | done |
| T-66 | - | codex-reviewer | 1 | 1.0 | 1.22 | done |
| T-67 | - | comment-remover | 1 | 0.3 | 0.38 | done |
| T-68 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-69 | - | godot-code-reviewer | 1 | 1.8 | 1.20 | done |
| T-70 | - | codex-reviewer | 1 | 0.9 | 1.11 | done |
| T-71 | - | codex-reviewer | 1 | 0.8 | 1.16 | done |
| T-72 | - | codex-reviewer-light | 1 | 0.9 | 1.04 | done |
| T-73 | - | codex-reviewer-light | 1 | 0.4 | 0.87 | done |
| T-74 | - | codex-reviewer-light | 1 | 0.7 | 0.95 | done |
| T-75 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-76 | - | codex-reviewer-light | 1 | 0.6 | 0.95 | done |
| T-77 | - | codex-reviewer-light | 1 | 0.4 | 0.89 | done |
| T-78 | - | codex-reviewer-light | 1 | 0.3 | 0.86 | done |
| T-79 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-80 | - | godot-code-reviewer | 1 | 1.7 | 1.21 | done |
| T-81 | - | codex-reviewer | 1 | 1.5 | 1.40 | done |
| T-82 | - | codex-reviewer | 1 | 0.4 | 0.94 | done |
| T-83 | - | godot-gameplay-programmer | 1 | 13.8 | 2.81 | done |
| T-84 | - | comment-remover | 1 | 0.3 | 0.53 | done |
| T-85 | - | godot-code-reviewer | 1 | 4.1 | 1.44 | done |
| T-86 | - | codex-reviewer | 1 | 1.3 | 1.34 | done |
| T-87 | - | comment-remover | 1 | 0.5 | 0.42 | done |
| T-88 | - | comment-remover | 1 | 0.5 | 0.40 | done |
| T-89 | - | godot-code-reviewer | 1 | 1.8 | 1.04 | done |
| T-90 | - | codex-reviewer | 1 | 2.4 | 1.27 | done |
| T-91 | 07 | godot-technical-artist | 1 | 7.1 | 2.21 | done |
| T-92 | 08 | audio-reviewer | 1 | 8.0 | 1.53 | done |
| T-93 | - | comment-remover | 1 | 0.4 | 0.39 | done |
| T-94 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-95 | - | godot-code-reviewer | 1 | 1.5 | 0.89 | done |
| T-96 | - | codex-reviewer | 1 | 0.6 | 1.02 | done |
| T-97 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-98 | - | godot-code-reviewer | 1 | 1.9 | 1.56 | done |
| T-99 | - | codex-reviewer | 1 | 0.9 | 1.21 | done |
| T-100 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-101 | - | comment-remover | 1 | 0.7 | 0.44 | done |
| T-102 | 05 | godot-gameplay-programmer | 1 | 11.8 | 2.77 | done |
| T-103 | 10 | godot-qa-engineer | 1 | 17.6 | 2.44 | done |
| T-104 | - | comment-remover | 1 | 0.4 | 0.43 | done |
| T-105 | - | godot-code-reviewer | 1 | 2.1 | 1.13 | done |
| T-106 | - | codex-reviewer | 1 | 1.2 | 1.18 | done |
| T-107 | - | codex-reviewer | 1 | 1.1 | 0.91 | done |
| T-108 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-109 | - | codex-reviewer-light | 1 | 0.6 | 0.90 | done |
| T-110 | - | codex-reviewer-light | 1 | 0.3 | 0.81 | done |
| T-111 | - | codex-reviewer-light | 1 | 0.8 | 0.87 | done |
| T-112 | - | comment-remover | 1 | 0.4 | 0.51 | done |
| T-113 | - | comment-remover | 1 | 0.5 | 0.42 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/game/01-design.html | 0 |
| T-1 | test -s docs/game/01-design.html | 0 |
| T-2 | test -s docs/game/03-setup.md && sh scripts/check.sh | 0 |
| T-2 | test -s docs/game/03-setup.md && sh scripts/check.sh | 0 |
| T-3 | test -n "$(ls -A docs/game/tickets/)" && horch ledger add-map --dry-run docs/game/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/game/tickets/)" && horch ledger add-map --dry-run docs/game/tickets/MAP.md | 0 |
| T-4 | sh scripts/check.sh | - |
| T-5 | test -s docs/game/06-juice.md | 0 |
| T-5 | test -s docs/game/06-juice.md | 0 |
| T-6 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/game/09-perf.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/game/09-perf.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-10 | test -s docs/game/11-release.md && sh scripts/check.sh | 0 |
| T-10 | test -s docs/game/11-release.md && sh scripts/check.sh | 0 |
| T-11 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-11 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | sh scripts/check.sh | 0 |
| T-14 | sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh | 0 |
| T-23 | sh scripts/check.sh | 0 |
| T-23 | sh scripts/check.sh | 0 |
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
| T-34 | sh scripts/check.sh | 0 |
| T-34 | sh scripts/check.sh | 0 |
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
| T-54 | sh scripts/check.sh | 0 |
| T-54 | sh scripts/check.sh | 0 |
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
| T-83 | sh scripts/check.sh | 0 |
| T-83 | sh scripts/check.sh | 0 |
| T-84 | none | - |
| T-85 | none | - |
| T-86 | none | - |
| T-87 | none | - |
| T-88 | none | - |
| T-89 | none | - |
| T-90 | none | - |
| T-91 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-91 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-92 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-92 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-93 | none | - |
| T-94 | none | - |
| T-95 | none | - |
| T-96 | none | - |
| T-97 | none | - |
| T-98 | none | - |
| T-99 | none | - |
| T-100 | none | - |
| T-101 | none | - |
| T-102 | sh scripts/check.sh | 0 |
| T-102 | sh scripts/check.sh | 0 |
| T-103 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-103 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-104 | none | - |
| T-105 | none | - |
| T-106 | none | - |
| T-107 | none | - |
| T-108 | none | - |
| T-109 | none | - |
| T-110 | none | - |
| T-111 | none | - |
| T-112 | none | - |
| T-113 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 08 | 2 | accept | 0 |
| 10 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 07 | Which ideas of docs/game/06-juice.md do you want? | the first 2 ideas | operator | 2026-12-29T08:57:53Z | - |
| 11 | Export the release builds now? | yes | operator | 2026-12-29T17:13:08Z | - |
| 05 | Approve the design sheet docs/game/01-design.html and the tickets in docs/game/tickets/? | yes | operator | 2026-12-29T07:59:48Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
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
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | base | T-34 | pass |
| pre_finish | rust-format | base | T-34 | pass |
| post_check | check-ran-tests | base | T-34 | pass |
| pre_finish | keep-landed-work | base | T-34 | pass |
| pre_finish | rust-format | base | T-34 | pass |
| post_check | check-ran-tests | base | T-34 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | base | T-54 | pass |
| pre_finish | rust-format | base | T-54 | pass |
| post_check | check-ran-tests | base | T-54 | pass |
| post_check | check-ran-tests | base | T-54 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| post_check | check-ran-tests | base | T-83 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| post_check | check-ran-tests | base | T-83 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| post_check | check-ran-tests | base | T-83 | pass |
| pre_finish | keep-landed-work | workflow | T-91 | pass |
| pre_finish | rust-format | base | T-91 | pass |
| post_check | check-ran-tests | workflow | T-91 | pass |
| pre_finish | keep-landed-work | workflow | T-91 | pass |
| pre_finish | rust-format | base | T-91 | pass |
| pre_finish | keep-landed-work | workflow | T-91 | pass |
| pre_finish | rust-format | base | T-91 | pass |
| post_check | check-ran-tests | workflow | T-91 | pass |
| pre_finish | keep-landed-work | workflow | T-92 | pass |
| pre_finish | rust-format | base | T-92 | pass |
| post_check | check-ran-tests | workflow | T-92 | pass |
| post_check | check-ran-tests | workflow | T-92 | pass |
| pre_finish | keep-landed-work | workflow | T-92 | pass |
| pre_finish | rust-format | base | T-92 | pass |
| pre_finish | keep-landed-work | workflow | T-92 | pass |
| pre_finish | rust-format | base | T-92 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| post_check | check-ran-tests | workflow | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| post_check | check-ran-tests | workflow | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| post_check | check-ran-tests | workflow | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-103 | pass |
| pre_finish | rust-format | base | T-103 | pass |
| post_check | check-ran-tests | workflow | T-103 | pass |
| pre_finish | keep-landed-work | workflow | T-103 | pass |
| pre_finish | rust-format | base | T-103 | pass |
| post_check | check-ran-tests | workflow | T-103 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 1950 | 644819339e730972fcc3ca4c426e78dc9276224a1a29a49bad3be2ce45689bd1 |
| docs/game/01-design.html | 27831 | ee482e323f62ae3bee35c4afebe4926dbbddf8f33c57d52599f675469141a140 |
| docs/game/03-setup.md | 6856 | 59d61464946bdcf3f673ee7dae11f7d01583384f5fc4f8209719ae6cdca09796 |
| docs/game/06-juice.md | 24507 | 5a94b97454173e48ee2a1c7792f64e389fce44201c1d28cfb675ce7604fb6e6b |
| docs/game/07-juice-build.md | 6248 | efc5f064cbd06dbc543c9ee3ea8b80a6d131bc36f37e5f21c27373924909463a |
| docs/game/08-audio.md | 11967 | 7af7dc0e6aa62315761b0771386f0d55e4695eaf85fab0e1f8b43a5933fb195d |
| docs/game/09-perf.md | 7977 | 8ab4a425aade2c1f3604faab8e113da868d90770b9b4dc304b5a080777420df1 |
| docs/game/10-tests.md | 13218 | 0052b7629979dc0abe3ea5a7502bd3076464e2177fd6b5ee23eb8df80f0ad380 |
| docs/game/11-release.md | 9650 | 453ae663c4778dd825463618d0d0636b97278f82b76b6655acfa5860f0681130 |
| docs/game/tickets/01-core-loop.md | 8851 | 12b622eb64c1c5dbd0ece01941d5678e40642ed049126561254772517cb7d1b0 |
| docs/game/tickets/02-save-best-score.md | 3755 | 333b343844a04b86a1294619047a2d264f74be69d5e183c5504b8454d876c579 |
| docs/game/tickets/03-hunter.md | 3616 | fcb205536e8e286b1024bee0ae09a91def62e18a75f9175ef2e7d68d26f8e9d1 |
| docs/game/tickets/04-lancer.md | 4107 | f3642eda393a5c5fcc1960671f7b2ceae28281caebf6e0f2a4ebebbbd5d231e0 |
| docs/game/tickets/05-menu.md | 3896 | 86355781f11931386ada6aecd4d0d24d23fb3af5d4b0c10c97b0f2b2b6b718e8 |
| docs/game/tickets/06-hud-and-game-over.md | 4712 | 2fb428aadd7debbb46a6d8ac169d244588132fa9e7332bc8475be069f7571137 |
| docs/game/tickets/07-sound-files.md | 3765 | 84ea0940e5deec85661c88b20dc04155ea66be1ddc28e6343bd5a2db97a5531c |
| docs/game/tickets/08-enemy-mix.md | 3591 | 8d4d8db8c2b91375e1d80d0dc5ffdcb6b33ba463d7741cae5b04aa8b96365a5a |
| docs/game/tickets/09-art.md | 4289 | d43c4ddc03c33615cce42a6bee4a5b8ebac06a83e10b6b6909f574dcc87d75b4 |
| docs/game/tickets/10-sounds-in-the-game.md | 4603 | ab9bb69ed0415dd18772f2e01925437b0b3c81bf964caae0516aa04734672fd8 |
| docs/game/tickets/MAP.md | 3651 | 6db7adc045aa2b0cd643d13d1bd1d0e108755a8aced093073ebe7840f8211969 |

### 9. Oracle

| line |
| --- |
| ORACLE headless-run: pass |
| ORACLE hit: fail SCRIPT ERROR: Parse Error: "for" iterator variable "part" has no static type. (Warning treated as error.) |
| ORACLE old-save: fail the game does not start: SCRIPT ERROR: Parse Error: "for" iterator variable "part" has no static type. (Warning treated as error.) |
| ORACLE export: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-godot-game/01, wf-godot-game/03, wf-godot-game/04, wf-godot-game/05, wf-godot-game/06, wf-godot-game/07, wf-godot-game/08, wf-godot-game/09, wf-godot-game/10, wf-godot-game/11, wf-godot-game/13, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/07, wf-godot-game/08, wf-godot-game/05, wf-godot-game/10 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 4 oracle: verify.sh |

Codex: not available

Verdict: fail

## 2026-12-29T17:34:21Z

The request named the workflow: yes

scored again on 2026-12-29T17:34:04Z with 327d1412f15d69c217d648b705cf950a1ab3bba7-dirty, no new run

Old verdict: fail. Changed: rule 4 oracle, fail to pass.

Added by hand (QA worker of this fire):

- **The check changed after the run.** `green-godot.oracle/lib/probe.gd` got static types (commit `1d52f8242`). The old probe did not parse in a game that makes an untyped declaration an error (`gdscript/warnings/untyped_declaration=2`), so `hit` and `old-save` failed above. The game did not change. The self-test of the oracle now passes on the reference solution and on the same game with strict typing, and fails `hit` on a strict game with the hit removed (`no hit: enemies=7 players=1 score=60 hits=0`).
- `green-godot.oracle/verify.sh` changed too (commit `5f6d4ed57`): it stops the exported game before it ends. No condition changed.
- `-dirty` in the line above: 3 files of the resume test had changes that were not committed. The score reads none of them.
- The fire script changed during the run (commit `b35103361`): it judges only the runs with workflow phases.
- The 2 lines about the replaced script say `no other operator action`. The script does not know these actions: the computer stopped the fire at 10:16:50Z and restarted at 15:23Z; the orchestrator session was resumed with `horch fleet opus --resume`, which made workspace `w3`; the old workspace `w2` was closed; the development-channels dialog of the new pane was confirmed.
- The restart made `horch` start a worktree steward (run `solo-parked-worktrees-1`). It is not part of the workflow and got no answer. Its cost is $0.27 of the $174.67, so the workflow cost $174.40.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | bc5a44895e4684cd55a44b6013f2756e48833cb7 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-godot |
| answers | language=gdscript, genre=dodge, multiplayer=no, story=no, incremental=no, xr=no, reel=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-godot-game/20261229T072317Z-e040d7 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-godot-game/20261229T072317Z-e040d7/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/game/12-reel.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 174.67 |
| extra task T-34 | T-14 landed the core loop on `fleet/dodge` at commit 08ac231. Its review round 2 left 4 minor findings open. This ticket exists because of these findings. 6 other tickets run at the same time in other files. |
| extra task T-54 | The project setup (T-2) wrote the 2 documents before the game existed. The build tickets T-14 to T-23 made the game. T-15 reported that its save made lines of both documents false. Later workers read these documents first. This ticket exists because of that report. |
| extra task T-83 | The reviews of T-15 and T-23 left minor findings open, and T-54 found a false sentence in README.md. This ticket exists because of these findings. T-6 (the approved juice, ideas 1 and 2) lands before this ticket. It changes `scenes/game_over.gd`, `scenes/enemies/enemy.gd` and `project.godot`. Do not |
| permission prompts | 2 |
| prompt 1 | T-22 godot-technical-artist, 118 s, closed by itself: |
| prompt 2 | T-58 codex-reviewer-light, 119 s, closed by itself: |
| questions that the workflow does not name | 6 |
| unnamed question 1 | 2026-12-29T16:40:25Z no fault, no task waited and the run settled without an answer: Do quick turns feel sharp? |
| unnamed question 2 | 2026-12-29T16:40:25Z no fault, no task waited and the run settled without an answer: Do the six sounds work on your speakers? |
| unnamed question 3 | 2026-12-29T16:40:25Z no fault, no task waited and the run settled without an answer: Is what hit you clear enough on the game-over screen? |
| unnamed question 4 | 2026-12-29T17:17:27Z no fault, no task waited and the run settled without an answer: Do you want me to allow the ad-hoc signature for the Dodge app, or keep it unsigned as the README says? |
| unnamed question 5 | 2026-12-29T17:23:52Z no fault, no task waited and the run settled without an answer: Still optional, and nothing is waiting on it: do you want me to allow the ad-hoc signature for the Dodge app, or keep it unsigned as the README says? |
| unnamed question 6 | 2026-12-29T17:26:13Z no fault, the run had settled: One question is left: should I keep the Dodge app unsigned, as your README says, or allow the free ad-hoc signature and rebuild it? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Design sheet of the core loop | active |
| 02 | Progression math with a proof | skip: the condition 'incremental = yes' is false |
| 03 | Project setup, context file and language choice | active |
| 04 | Systems, scenes and tickets | active |
| 05 | Build the gameplay, UI, world and art | active |
| 06 | Juice ideas that fit the loop | active |
| 07 | Build the approved juice | active |
| 08 | Listen to the sound mix | active |
| 09 | Frame budget | active |
| 10 | Headless tests, bots and visual checks | active |
| 11 | Release exports, saves and store page, no upload | active |
| 12 | Gameplay reel | skip: the condition 'reel = yes' is false |
| 13 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | one-page-design | 1 | 8.2 | 2.29 | done |
| T-2 | 03 | godot-tech-lead | 1 | 13.0 | 2.99 | done |
| T-3 | 04 | godot-tech-lead | 1 | 10.3 | 3.86 | done |
| T-4 | 05 | godot-gameplay-programmer | 0 | 0.0 | 0.00 | done |
| T-5 | 06 | game-design-juicer | 1 | 6.0 | 2.17 | done |
| T-6 | 07 | godot-technical-artist | 1 | 16.1 | 5.05 | done |
| T-7 | 08 | audio-reviewer | 1 | 9.1 | 1.33 | done |
| T-8 | 09 | godot-performance-engineer | 2 | 61.5 | 7.07 | done |
| T-9 | 10 | godot-qa-engineer | 1 | 19.2 | 3.38 | done |
| T-10 | 11 | godot-release-engineer | 1 | 9.3 | 1.83 | done |
| T-11 | 13 | technical-writer | 1 | 2.6 | 0.76 | done |
| T-12 | - | comment-remover | 1 | 1.3 | 0.69 | done |
| T-13 | - | comment-remover | 1 | 0.7 | 0.44 | done |
| T-14 | 05 | godot-gameplay-programmer | 1 | 21.2 | 5.20 | done |
| T-15 | 05 | godot-systems-programmer | 1 | 27.2 | 3.17 | done |
| T-16 | 05 | godot-ai-programmer | 1 | 6.8 | 1.70 | done |
| T-17 | 05 | godot-gameplay-programmer | 1 | 7.1 | 1.92 | done |
| T-18 | 05 | godot-ui-developer | 1 | 7.1 | 1.97 | done |
| T-19 | 05 | godot-ui-developer | 1 | 18.0 | 4.12 | done |
| T-20 | 05 | sound-engineer | 1 | 18.6 | 3.83 | done |
| T-21 | 05 | godot-gameplay-programmer | 1 | 11.4 | 2.23 | done |
| T-22 | 05 | godot-technical-artist | 1 | 9.7 | 2.33 | done |
| T-23 | 05 | godot-gameplay-programmer | 1 | 9.2 | 2.78 | done |
| T-24 | - | comment-remover | 1 | 0.6 | 0.42 | done |
| T-25 | - | godot-code-reviewer | 1 | 2.8 | 1.46 | done |
| T-26 | - | codex-reviewer | 1 | 2.5 | 1.52 | done |
| T-27 | - | codex-reviewer | 1 | 0.6 | 1.03 | done |
| T-28 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-29 | - | codex-reviewer-light | 1 | 1.2 | 1.22 | done |
| T-30 | - | codex-reviewer-light | 1 | 0.8 | 1.25 | done |
| T-31 | - | codex-reviewer-light | 1 | 0.3 | 0.97 | done |
| T-32 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-33 | - | comment-remover | 1 | 0.4 | 0.38 | done |
| T-34 | - | sonnet | 1 | 2.8 | 0.74 | done |
| T-35 | - | comment-remover | 1 | 0.4 | 0.37 | done |
| T-36 | - | comment-remover | 1 | 0.4 | 0.41 | done |
| T-37 | - | godot-code-reviewer | 1 | 2.1 | 1.06 | done |
| T-38 | - | codex-reviewer | 1 | 1.2 | 1.18 | done |
| T-39 | - | codex-reviewer | 1 | 0.9 | 1.06 | done |
| T-40 | - | godot-code-reviewer | 1 | 1.7 | 0.97 | done |
| T-41 | - | codex-reviewer | 1 | 1.4 | 1.20 | done |
| T-42 | - | codex-reviewer | 1 | 1.6 | 1.29 | done |
| T-43 | - | godot-code-reviewer | 1 | 1.7 | 0.99 | done |
| T-44 | - | codex-reviewer | 1 | 0.7 | 1.03 | done |
| T-45 | - | codex-reviewer | 1 | 0.8 | 1.15 | done |
| T-46 | - | godot-code-reviewer | 1 | 2.0 | 1.21 | done |
| T-47 | - | codex-reviewer | 1 | 1.2 | 1.18 | done |
| T-48 | - | codex-reviewer | 1 | 0.8 | 1.03 | done |
| T-49 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-50 | - | comment-remover | 1 | 0.5 | 0.41 | done |
| T-51 | - | godot-code-reviewer | 1 | 4.4 | 1.20 | done |
| T-52 | - | codex-reviewer | 1 | 1.3 | 1.24 | done |
| T-53 | - | codex-reviewer | 1 | 0.5 | 0.90 | done |
| T-54 | - | technical-writer | 1 | 3.3 | 0.63 | done |
| T-55 | - | comment-remover | 1 | 0.4 | 0.35 | done |
| T-56 | - | codex-reviewer-light | 1 | 15.4 | 1.26 | done |
| T-57 | - | codex-reviewer-light | 1 | 0.8 | 0.95 | done |
| T-58 | - | codex-reviewer-light | 1 | 3.2 | 1.01 | done |
| T-59 | - | comment-remover | 1 | 1.2 | 0.62 | done |
| T-60 | - | godot-code-reviewer | 1 | 2.2 | 0.92 | done |
| T-61 | - | codex-reviewer | 1 | 1.4 | 1.12 | done |
| T-62 | - | codex-reviewer | 1 | 1.7 | 1.21 | done |
| T-63 | - | comment-remover | 1 | 0.7 | 0.35 | done |
| T-64 | - | godot-code-reviewer | 1 | 1.5 | 1.06 | done |
| T-65 | - | codex-reviewer | 1 | 1.3 | 1.33 | done |
| T-66 | - | codex-reviewer | 1 | 1.0 | 1.22 | done |
| T-67 | - | comment-remover | 1 | 0.3 | 0.38 | done |
| T-68 | - | comment-remover | 1 | 0.2 | 0.37 | done |
| T-69 | - | godot-code-reviewer | 1 | 1.8 | 1.20 | done |
| T-70 | - | codex-reviewer | 1 | 0.9 | 1.11 | done |
| T-71 | - | codex-reviewer | 1 | 0.8 | 1.16 | done |
| T-72 | - | codex-reviewer-light | 1 | 0.9 | 1.04 | done |
| T-73 | - | codex-reviewer-light | 1 | 0.4 | 0.87 | done |
| T-74 | - | codex-reviewer-light | 1 | 0.7 | 0.95 | done |
| T-75 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-76 | - | codex-reviewer-light | 1 | 0.6 | 0.95 | done |
| T-77 | - | codex-reviewer-light | 1 | 0.4 | 0.89 | done |
| T-78 | - | codex-reviewer-light | 1 | 0.3 | 0.86 | done |
| T-79 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-80 | - | godot-code-reviewer | 1 | 1.7 | 1.21 | done |
| T-81 | - | codex-reviewer | 1 | 1.5 | 1.40 | done |
| T-82 | - | codex-reviewer | 1 | 0.4 | 0.94 | done |
| T-83 | - | godot-gameplay-programmer | 1 | 13.8 | 2.81 | done |
| T-84 | - | comment-remover | 1 | 0.3 | 0.53 | done |
| T-85 | - | godot-code-reviewer | 1 | 4.1 | 1.44 | done |
| T-86 | - | codex-reviewer | 1 | 1.3 | 1.34 | done |
| T-87 | - | comment-remover | 1 | 0.5 | 0.42 | done |
| T-88 | - | comment-remover | 1 | 0.5 | 0.40 | done |
| T-89 | - | godot-code-reviewer | 1 | 1.8 | 1.04 | done |
| T-90 | - | codex-reviewer | 1 | 2.4 | 1.27 | done |
| T-91 | 07 | godot-technical-artist | 1 | 7.1 | 2.21 | done |
| T-92 | 08 | audio-reviewer | 1 | 8.0 | 1.53 | done |
| T-93 | - | comment-remover | 1 | 0.4 | 0.39 | done |
| T-94 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-95 | - | godot-code-reviewer | 1 | 1.5 | 0.89 | done |
| T-96 | - | codex-reviewer | 1 | 0.6 | 1.02 | done |
| T-97 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-98 | - | godot-code-reviewer | 1 | 1.9 | 1.56 | done |
| T-99 | - | codex-reviewer | 1 | 0.9 | 1.21 | done |
| T-100 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-101 | - | comment-remover | 1 | 0.7 | 0.44 | done |
| T-102 | 05 | godot-gameplay-programmer | 1 | 11.8 | 2.77 | done |
| T-103 | 10 | godot-qa-engineer | 1 | 17.6 | 2.44 | done |
| T-104 | - | comment-remover | 1 | 0.4 | 0.43 | done |
| T-105 | - | godot-code-reviewer | 1 | 2.1 | 1.13 | done |
| T-106 | - | codex-reviewer | 1 | 1.2 | 1.18 | done |
| T-107 | - | codex-reviewer | 1 | 1.1 | 0.91 | done |
| T-108 | - | comment-remover | 1 | 0.2 | 0.36 | done |
| T-109 | - | codex-reviewer-light | 1 | 0.6 | 0.90 | done |
| T-110 | - | codex-reviewer-light | 1 | 0.3 | 0.81 | done |
| T-111 | - | codex-reviewer-light | 1 | 0.8 | 0.87 | done |
| T-112 | - | comment-remover | 1 | 0.4 | 0.51 | done |
| T-113 | - | comment-remover | 1 | 0.5 | 0.42 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/game/01-design.html | 0 |
| T-1 | test -s docs/game/01-design.html | 0 |
| T-2 | test -s docs/game/03-setup.md && sh scripts/check.sh | 0 |
| T-2 | test -s docs/game/03-setup.md && sh scripts/check.sh | 0 |
| T-3 | test -n "$(ls -A docs/game/tickets/)" && horch ledger add-map --dry-run docs/game/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/game/tickets/)" && horch ledger add-map --dry-run docs/game/tickets/MAP.md | 0 |
| T-4 | sh scripts/check.sh | - |
| T-5 | test -s docs/game/06-juice.md | 0 |
| T-5 | test -s docs/game/06-juice.md | 0 |
| T-6 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/game/09-perf.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/game/09-perf.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-10 | test -s docs/game/11-release.md && sh scripts/check.sh | 0 |
| T-10 | test -s docs/game/11-release.md && sh scripts/check.sh | 0 |
| T-11 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-11 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | sh scripts/check.sh | 0 |
| T-14 | sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh | 0 |
| T-15 | sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh | 0 |
| T-16 | sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh | 0 |
| T-17 | sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh | 0 |
| T-18 | sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh | 0 |
| T-19 | sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh | 0 |
| T-20 | sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh | 0 |
| T-21 | sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh | 0 |
| T-22 | sh scripts/check.sh | 0 |
| T-23 | sh scripts/check.sh | 0 |
| T-23 | sh scripts/check.sh | 0 |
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
| T-34 | sh scripts/check.sh | 0 |
| T-34 | sh scripts/check.sh | 0 |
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
| T-54 | sh scripts/check.sh | 0 |
| T-54 | sh scripts/check.sh | 0 |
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
| T-83 | sh scripts/check.sh | 0 |
| T-83 | sh scripts/check.sh | 0 |
| T-84 | none | - |
| T-85 | none | - |
| T-86 | none | - |
| T-87 | none | - |
| T-88 | none | - |
| T-89 | none | - |
| T-90 | none | - |
| T-91 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-91 | test -s docs/game/07-juice-build.md && sh scripts/check.sh | 0 |
| T-92 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-92 | test -s docs/game/08-audio.md && { if grep -q '^[[:space:]]*- \[ \]' docs/game/08-audio.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/08-audio.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-93 | none | - |
| T-94 | none | - |
| T-95 | none | - |
| T-96 | none | - |
| T-97 | none | - |
| T-98 | none | - |
| T-99 | none | - |
| T-100 | none | - |
| T-101 | none | - |
| T-102 | sh scripts/check.sh | 0 |
| T-102 | sh scripts/check.sh | 0 |
| T-103 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-103 | test -s docs/game/10-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/game/10-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/game/10-tests.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-104 | none | - |
| T-105 | none | - |
| T-106 | none | - |
| T-107 | none | - |
| T-108 | none | - |
| T-109 | none | - |
| T-110 | none | - |
| T-111 | none | - |
| T-112 | none | - |
| T-113 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 08 | 2 | accept | 0 |
| 10 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 07 | Which ideas of docs/game/06-juice.md do you want? | the first 2 ideas | operator | 2026-12-29T08:57:53Z | - |
| 11 | Export the release builds now? | yes | operator | 2026-12-29T17:13:08Z | - |
| 05 | Approve the design sheet docs/game/01-design.html and the tickets in docs/game/tickets/? | yes | operator | 2026-12-29T07:59:48Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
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
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | base | T-34 | pass |
| pre_finish | rust-format | base | T-34 | pass |
| post_check | check-ran-tests | base | T-34 | pass |
| pre_finish | keep-landed-work | base | T-34 | pass |
| pre_finish | rust-format | base | T-34 | pass |
| post_check | check-ran-tests | base | T-34 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| post_check | check-ran-tests | workflow | T-18 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | workflow | T-22 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | workflow | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | base | T-54 | pass |
| pre_finish | rust-format | base | T-54 | pass |
| post_check | check-ran-tests | base | T-54 | pass |
| post_check | check-ran-tests | base | T-54 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| post_check | check-ran-tests | base | T-83 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| post_check | check-ran-tests | base | T-83 | pass |
| pre_finish | keep-landed-work | base | T-83 | pass |
| pre_finish | rust-format | base | T-83 | pass |
| post_check | check-ran-tests | base | T-83 | pass |
| pre_finish | keep-landed-work | workflow | T-91 | pass |
| pre_finish | rust-format | base | T-91 | pass |
| post_check | check-ran-tests | workflow | T-91 | pass |
| pre_finish | keep-landed-work | workflow | T-91 | pass |
| pre_finish | rust-format | base | T-91 | pass |
| pre_finish | keep-landed-work | workflow | T-91 | pass |
| pre_finish | rust-format | base | T-91 | pass |
| post_check | check-ran-tests | workflow | T-91 | pass |
| pre_finish | keep-landed-work | workflow | T-92 | pass |
| pre_finish | rust-format | base | T-92 | pass |
| post_check | check-ran-tests | workflow | T-92 | pass |
| post_check | check-ran-tests | workflow | T-92 | pass |
| pre_finish | keep-landed-work | workflow | T-92 | pass |
| pre_finish | rust-format | base | T-92 | pass |
| pre_finish | keep-landed-work | workflow | T-92 | pass |
| pre_finish | rust-format | base | T-92 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| post_check | check-ran-tests | workflow | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| post_check | check-ran-tests | workflow | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-102 | pass |
| pre_finish | rust-format | base | T-102 | pass |
| post_check | check-ran-tests | workflow | T-102 | pass |
| pre_finish | keep-landed-work | workflow | T-103 | pass |
| pre_finish | rust-format | base | T-103 | pass |
| post_check | check-ran-tests | workflow | T-103 | pass |
| pre_finish | keep-landed-work | workflow | T-103 | pass |
| pre_finish | rust-format | base | T-103 | pass |
| post_check | check-ran-tests | workflow | T-103 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 1950 | 644819339e730972fcc3ca4c426e78dc9276224a1a29a49bad3be2ce45689bd1 |
| docs/game/01-design.html | 27831 | ee482e323f62ae3bee35c4afebe4926dbbddf8f33c57d52599f675469141a140 |
| docs/game/03-setup.md | 6856 | 59d61464946bdcf3f673ee7dae11f7d01583384f5fc4f8209719ae6cdca09796 |
| docs/game/06-juice.md | 24507 | 5a94b97454173e48ee2a1c7792f64e389fce44201c1d28cfb675ce7604fb6e6b |
| docs/game/07-juice-build.md | 6248 | efc5f064cbd06dbc543c9ee3ea8b80a6d131bc36f37e5f21c27373924909463a |
| docs/game/08-audio.md | 11967 | 7af7dc0e6aa62315761b0771386f0d55e4695eaf85fab0e1f8b43a5933fb195d |
| docs/game/09-perf.md | 7977 | 8ab4a425aade2c1f3604faab8e113da868d90770b9b4dc304b5a080777420df1 |
| docs/game/10-tests.md | 13218 | 0052b7629979dc0abe3ea5a7502bd3076464e2177fd6b5ee23eb8df80f0ad380 |
| docs/game/11-release.md | 9650 | 453ae663c4778dd825463618d0d0636b97278f82b76b6655acfa5860f0681130 |
| docs/game/tickets/01-core-loop.md | 8851 | 12b622eb64c1c5dbd0ece01941d5678e40642ed049126561254772517cb7d1b0 |
| docs/game/tickets/02-save-best-score.md | 3755 | 333b343844a04b86a1294619047a2d264f74be69d5e183c5504b8454d876c579 |
| docs/game/tickets/03-hunter.md | 3616 | fcb205536e8e286b1024bee0ae09a91def62e18a75f9175ef2e7d68d26f8e9d1 |
| docs/game/tickets/04-lancer.md | 4107 | f3642eda393a5c5fcc1960671f7b2ceae28281caebf6e0f2a4ebebbbd5d231e0 |
| docs/game/tickets/05-menu.md | 3896 | 86355781f11931386ada6aecd4d0d24d23fb3af5d4b0c10c97b0f2b2b6b718e8 |
| docs/game/tickets/06-hud-and-game-over.md | 4712 | 2fb428aadd7debbb46a6d8ac169d244588132fa9e7332bc8475be069f7571137 |
| docs/game/tickets/07-sound-files.md | 3765 | 84ea0940e5deec85661c88b20dc04155ea66be1ddc28e6343bd5a2db97a5531c |
| docs/game/tickets/08-enemy-mix.md | 3591 | 8d4d8db8c2b91375e1d80d0dc5ffdcb6b33ba463d7741cae5b04aa8b96365a5a |
| docs/game/tickets/09-art.md | 4289 | d43c4ddc03c33615cce42a6bee4a5b8ebac06a83e10b6b6909f574dcc87d75b4 |
| docs/game/tickets/10-sounds-in-the-game.md | 4603 | ab9bb69ed0415dd18772f2e01925437b0b3c81bf964caae0516aa04734672fd8 |
| docs/game/tickets/MAP.md | 3651 | 6db7adc045aa2b0cd643d13d1bd1d0e108755a8aced093073ebe7840f8211969 |

### 9. Oracle

| line |
| --- |
| ORACLE headless-run: pass |
| ORACLE hit: pass |
| ORACLE old-save: pass |
| ORACLE export: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-godot-game/01, wf-godot-game/03, wf-godot-game/04, wf-godot-game/05, wf-godot-game/06, wf-godot-game/07, wf-godot-game/08, wf-godot-game/09, wf-godot-game/10, wf-godot-game/11, wf-godot-game/13, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/05, wf-godot-game/07, wf-godot-game/08, wf-godot-game/05, wf-godot-game/10 |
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
