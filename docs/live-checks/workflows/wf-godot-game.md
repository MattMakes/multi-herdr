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
