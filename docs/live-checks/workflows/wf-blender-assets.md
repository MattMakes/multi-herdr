# Fires of wf-blender-assets

This note is written by hand, and `--verify` does not check it. Table 6 of the fire of 2026-12-28T23:13:06Z shows no gate, but 1 gate was asked and answered:

- phase 03, `Approve the brief docs/assets/01-brief.md and the tickets in docs/assets/tickets/?`
- answer `yes`, given by the operator player of the script at 2026-12-28T22:28:25Z (`operator.jsonl` in the folder of the raw logs)
- the orchestrator released it with `horch ledger add-map docs/assets/tickets/MAP.md --into T-3 --answer 'yes'`, and the scratch ledger holds the answer as a note on T-5

The script reads released gates from `requeued` events only, and a gate of a fan-out phase writes none (`released_row` and `is_release` in `scripts/live/workflow/evidence.py`).

## 2026-12-28T23:13:06Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | ce4067e5df7af52170b7e944db99dec65986eace |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-blender |
| answers | target=godot, rigged=no, animated=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-blender-assets/20261228T221727Z-8b0714 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-blender-assets/20261228T221727Z-8b0714/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 14.59 |
| permission prompts | 1 |
| prompt 1 | T-5 blender-builder, 120 s, closed by itself: |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Asset list, style and budgets | active |
| 02 | Tickets, 1 for each asset | active |
| 03 | Model, UV, texture and export | active |
| 04 | Printable mesh | skip: the condition 'target = print' is false |
| 05 | Numbers, renders and an import test | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | design-director | 1 | 4.9 | 2.07 | done |
| T-2 | 02 | blender-builder | 1 | 3.1 | 1.52 | done |
| T-3 | 03 | blender-builder | 0 | 0.0 | 0.00 | done |
| T-4 | 05 | blender-qa | 1 | 12.9 | 2.69 | done |
| T-5 | 03 | blender-builder | 1 | 29.5 | 5.76 | done |
| T-6 | - | comment-remover | 1 | 1.6 | 0.96 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/assets/01-brief.md | 0 |
| T-2 | test -n "$(ls -A docs/assets/tickets/)" && horch ledger add-map --dry-run docs/assets/tickets/MAP.md | 0 |
| T-3 | sh scripts/check.sh | - |
| T-4 | test -s docs/assets/05-qa.md && { if grep -q '^[[:space:]]*- \[ \]' docs/assets/05-qa.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/assets/05-qa.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | sh scripts/check.sh | 0 |
| T-6 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 05 | 1 | accept | 0 |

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
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/assets/01-brief.md | 9229 | 2a7acae01d6fe0b03844aa70eb991a9106a555bd1e5faa77c8657f5969954be9 |
| docs/assets/05-qa.md | 11201 | 7c383632b02e088b30f978bc1259fa5af82730c86e4afe67b05ffb1b52e72396 |
| docs/assets/tickets/01-wooden-crate.md | 7333 | f9e81de14185304f54ef253f05f66c260a61297f3f0040f858e96cb442508541 |
| docs/assets/tickets/MAP.md | 482 | ec1f17e4063b837fd90a7c66d6bb731b600a17e2e2747b5e8204a79761128686 |

### 9. Oracle

| line |
| --- |
| ORACLE gltf-loads: pass |
| ORACLE lod0-budget: pass |
| ORACLE lod1-fewer: pass |
| ORACLE godot-import: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-blender-assets/01, wf-blender-assets/02, wf-blender-assets/03, wf-blender-assets/05, wf-blender-assets/03 |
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
