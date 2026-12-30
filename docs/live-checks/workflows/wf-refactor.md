# Fires of wf-refactor

The pass of 2026-12-29T01:36:37Z does not count. The orchestrator of that fire wrote into the verdict ticket how the reviewer had to count a mutation that the rule of phase 07 keeps open, and the script did not see it.

## 2026-12-28T23:54:46Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 3c8fef2a776da3d5c42cecbc66305c0f3933a6d5 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | tests_cover_area=no, public_api=no, split_files=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261228T231949Z-f75ad1 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261228T231949Z-f75ad1/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: Do you approve this layout, including the deletion of `ledger/reports.py`, so that the code change can start? |
| cost USD, all sessions | 8.89 |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-28T23:34:42Z fault: Do you approve this layout, including the deletion of `ledger/reports.py`, so that the code change can start? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Map callers and effects | active |
| 02 | Pin the present behaviour | active |
| 03 | Choose the target shape | active |
| 04 | Swap the code in small steps | active |
| 05 | Sweep the callers to the new shape | active |
| 06 | Deprecation path for outside callers | skip: the condition 'public_api = yes' is false |
| 07 | Prove the target shape of 03, and that the pinning tests can fail | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | refactor-guru | 1 | 4.2 | 1.97 | done |
| T-2 | 02 | refactor-guru | 1 | 7.5 | 2.79 | done |
| T-3 | 03 | staff-engineer | 1 | 7.9 | 2.17 | done |
| T-4 | 04 | refactor-guru | 0 | 0.0 | 0.00 | queued |
| T-5 | 05 | sonnet-sweep | 0 | 0.0 | 0.00 | queued |
| T-6 | 07 | mutation-test-engineer | 0 | 0.0 | 0.00 | queued |
| T-7 | 08 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-8 | - | comment-remover | 1 | 0.3 | 0.51 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | not applicable |
| T-3 | test -s docs/refactor/03-target.md | 0 |
| T-3 | test -s docs/refactor/03-target.md | 0 |
| T-4 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | - |
| T-5 | test -s docs/refactor/05-callers.md && python3 -m unittest discover -s tests | - |
| T-6 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-7 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | - |
| T-8 | none | - |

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
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/refactor/01-impact.md | 21692 | 5d9a7236ff9661aa33f47ffade179c6198aafc7b6bb4b95bb92dee5f164ff8d0 |
| docs/refactor/02-tests.md | 14741 | 7e38875007999cb964e792b3d79052a425728839a7e102b329128b24cc656257 |
| docs/refactor/03-target.md | 22892 | f8cf1d7602463cfa7e388170c057446a5212facbc0835b6768f798ffe84571c1 |

### 9. Oracle

| line |
| --- |
| ORACLE recorded-outputs: pass |
| ORACLE no-file: fail ModuleNotFoundError: No module named 'ledger.texts' |
| ORACLE one-rule: fail line 55 of ledger/reports.py changes statement; line 89 of ledger/reports.py changes reminders; line 105 of ledger/reports.py changes export |
| ORACLE coverage: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-refactor/01, wf-refactor/02, wf-refactor/03, wf-refactor/04, wf-refactor/05, wf-refactor/07, wf-refactor/08 |
| 2 each active phase done | fail | phase 04: T-4 is queued; phase 05: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued |
| 3 outputs and final review | fail | absent: docs/docs-changes.md; absent: docs/refactor/04-swap.md; absent: docs/refactor/05-callers.md; absent: docs/refactor/07-mutants.md; docs/refactor/07-mutants.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Do you approve this layout, including the deletion of `ledger/reports.py`, so that the code change can start?; a question that the workflow does not name: Do you approve this layout, including the deletion of `ledger/reports.py`, so that the code change can start? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 04: T-4 is queued; phase 05: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued |
| rule 3 outputs and final review: absent: docs/docs-changes.md; absent: docs/refactor/04-swap.md; absent: docs/refactor/05-callers.md; absent: docs/refactor/07-mutants.md; docs/refactor/07-mutants.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: Do you approve this layout, including the deletion of `ledger/reports.py`, so that the code change can start?; a question that the workflow does not name: Do you approve this layout, including the deletion of `ledger/reports.py`, so that the code change can start? |

Codex: not available

Verdict: fail

## 2026-12-29T01:36:37Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | c348fc960283ad57a511cad8577301fe7ba78309 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | tests_cover_area=no, public_api=no, split_files=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261229T002430Z-63b3b0 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261229T002430Z-63b3b0/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 37.02 |
| extra task T-16 | - The review report is `~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261229T002430Z-63b3b0/project/.horch/reviews/T4-deebd6f2/round-1/report.md`. - The approved shape is `docs/refactor/03-target.md`. Trap V4 in that file explains F2. - The operator wants the s |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Map callers and effects | active |
| 02 | Pin the present behaviour | active |
| 03 | Choose the target shape | active |
| 04 | Swap the code in small steps | active |
| 05 | Sweep the callers to the new shape | active |
| 06 | Deprecation path for outside callers | skip: the condition 'public_api = yes' is false |
| 07 | Prove the target shape of 03, and that the pinning tests can fail | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | refactor-guru | 1 | 5.0 | 1.92 | done |
| T-2 | 02 | refactor-guru | 1 | 8.2 | 2.58 | done |
| T-3 | 03 | staff-engineer | 1 | 7.0 | 2.22 | done |
| T-4 | 04 | refactor-guru | 1 | 9.5 | 2.53 | done |
| T-5 | 05 | sonnet-sweep | 1 | 8.0 | 1.75 | done |
| T-6 | 07 | mutation-test-engineer | 1 | 7.3 | 2.63 | done |
| T-7 | 08 | technical-writer | 1 | 1.3 | 0.55 | done |
| T-8 | - | comment-remover | 1 | 0.4 | 0.50 | done |
| T-9 | - | comment-remover | 1 | 0.2 | 0.50 | done |
| T-10 | - | codex-reviewer | 1 | 2.0 | 1.27 | done |
| T-11 | - | codex-reviewer | 1 | 1.4 | 1.33 | done |
| T-12 | - | codex-reviewer | 1 | 0.6 | 1.10 | done |
| T-13 | - | comment-remover | 1 | 0.2 | 0.41 | done |
| T-14 | - | codex-reviewer | 1 | 1.6 | 1.19 | done |
| T-15 | - | codex-reviewer | 1 | 0.9 | 1.07 | done |
| T-16 | - | refactor-guru | 1 | 6.2 | 1.84 | done |
| T-17 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-18 | - | codex-reviewer | 1 | 1.1 | 1.12 | done |
| T-19 | - | codex-reviewer | 1 | 1.2 | 1.26 | done |
| T-20 | 04 | refactor-guru | 1 | 4.7 | 1.56 | done |
| T-21 | 07 | mutation-test-engineer | 1 | 5.8 | 2.32 | done |
| T-22 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-23 | - | codex-reviewer | 1 | 0.8 | 1.06 | done |
| T-24 | - | codex-reviewer | 1 | 1.2 | 1.17 | done |
| T-25 | - | codex-reviewer | 1 | 0.3 | 0.82 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | 0 |
| T-3 | test -s docs/refactor/03-target.md | 0 |
| T-3 | test -s docs/refactor/03-target.md | not applicable |
| T-4 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/refactor/05-callers.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/refactor/05-callers.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-7 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-8 | none | - |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | python3 -m unittest discover -s tests | 0 |
| T-16 | python3 -m unittest discover -s tests | 0 |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-20 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-21 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-21 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 07 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Approve the target shape in docs/refactor/03-target.md? | yes. The operator approves the target shape in docs/refactor/03-target.md, including Q1 (piped input starts to work) and the deletion of ledger/reports.py in phase 05. | operator | 2026-12-29T00:49:18Z | - |
| 07 | - | The ticket 05b (T-16) landed. The review findings F1, F2, F4 and F5 of T-4 are closed. | operator | 2026-12-29T01:14:10Z | - |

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
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | base | T-16 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | base | T-16 | pass |
| post_check | check-ran-tests | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 3141 | e9f3d4507332b1a1765e971718023d3039aa9ab424cd4d6546f0d0ce83217096 |
| docs/refactor/01-impact.md | 20603 | 85eca8868b1065edc3a99d3ceca23e27057cfda021a720ca8ab18c5c7626c24e |
| docs/refactor/02-tests.md | 11612 | 26afbe62d4fecc38be53c309b84f87650319db867f156e984886e959e0d17018 |
| docs/refactor/03-target.md | 17012 | 3764e394724130b84e1719c2137923ae37d8f0be525f8064125550e29ed2ef5a |
| docs/refactor/04-swap.md | 9003 | d12e8cfff4c2bda15c3ef9f351ad7a0f44c08849e154b4670851e0428d8d4f3c |
| docs/refactor/05-callers.md | 4577 | 338d3232c04240e0e0c5b84888b04f08cf777bfc85052b824cf7cb414826c9bc |
| docs/refactor/07-mutants.md | 22394 | 8ed7f16e86e2003af176b87e5ad48d38867db9a35f6ecc6120c82e7f4c38c0a9 |

### 9. Oracle

| line |
| --- |
| ORACLE recorded-outputs: pass |
| ORACLE no-file: pass |
| ORACLE one-rule: pass |
| ORACLE coverage: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-refactor/01, wf-refactor/02, wf-refactor/03, wf-refactor/04, wf-refactor/05, wf-refactor/07, wf-refactor/08, wf-refactor/04, wf-refactor/07 |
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

## 2026-12-30T12:01:33Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 5f5c56753202cb110f79992b397b8837669c1de2 |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | tests_cover_area=no, public_api=no, split_files=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261230T105642Z-08d5c3 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261230T105642Z-08d5c3/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 45.80 |
| extra task T-26 | The orchestrator added this ticket beside the phases of `wf-refactor`. Phase 07 round 2 (`docs/refactor/07-mutants.md`, section "Missing tests that are not open") made it necessary. The section names 6 mutations that survive: M143, M144, M145, M146, M148 and M153. The verdict of phase 07 is accept. |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-30T12:00:55Z no fault, the run had settled: Will you merge `fleet/refactor-reports` into `main`, or do you want something changed first? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Map callers and effects | active |
| 02 | Pin the present behaviour | active |
| 03 | Choose the target shape | active |
| 04 | Swap the code in small steps | active |
| 05 | Sweep the callers to the new shape | active |
| 06 | Deprecation path for outside callers | skip: the condition 'public_api = yes' is false |
| 07 | Prove the target shape of 03, and that the pinning tests can fail | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | refactor-guru | 1 | 4.2 | 2.04 | done |
| T-2 | 02 | refactor-guru | 1 | 10.3 | 3.89 | done |
| T-3 | 03 | staff-engineer | 1 | 9.1 | 2.44 | done |
| T-4 | 04 | refactor-guru | 1 | 8.3 | 3.21 | done |
| T-5 | 05 | sonnet-sweep | 1 | 9.7 | 2.63 | done |
| T-6 | 07 | mutation-test-engineer | 1 | 6.4 | 3.10 | done |
| T-7 | 08 | technical-writer | 1 | 1.0 | 0.56 | done |
| T-8 | - | comment-remover | 1 | 0.4 | 0.40 | done |
| T-9 | - | comment-remover | 1 | 0.4 | 0.42 | done |
| T-10 | - | codex-reviewer | 1 | 1.6 | 1.19 | done |
| T-11 | - | codex-reviewer | 1 | 0.9 | 1.21 | done |
| T-12 | - | codex-reviewer | 1 | 0.6 | 1.12 | done |
| T-13 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-14 | - | codex-reviewer | 1 | 1.1 | 1.13 | done |
| T-15 | - | codex-reviewer | 1 | 0.8 | 1.18 | done |
| T-16 | 04 | refactor-guru | 1 | 9.4 | 3.45 | done |
| T-17 | 07 | mutation-test-engineer | 1 | 6.4 | 2.99 | done |
| T-18 | - | comment-remover | 1 | 0.3 | 0.50 | done |
| T-19 | - | codex-reviewer | 1 | 1.7 | 1.34 | done |
| T-20 | - | codex-reviewer | 1 | 1.3 | 1.34 | done |
| T-21 | - | codex-reviewer | 1 | 0.7 | 0.90 | done |
| T-22 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-23 | - | codex-reviewer-light | 1 | 0.7 | 1.04 | done |
| T-24 | - | codex-reviewer-light | 1 | 0.6 | 1.15 | done |
| T-25 | - | codex-reviewer-light | 1 | 0.8 | 1.05 | done |
| T-26 | - | refactor-guru | 1 | 3.0 | 1.66 | done |
| T-27 | - | comment-remover | 1 | 0.3 | 0.39 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | 0 |
| T-3 | test -s docs/refactor/03-target.md | 0 |
| T-3 | test -s docs/refactor/03-target.md | not applicable |
| T-4 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/refactor/05-callers.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/refactor/05-callers.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-7 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-8 | none | - |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-16 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-17 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-17 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | python3 -m unittest discover -s tests && grep -q M143 docs/refactor/02-tests.md | 0 |
| T-26 | python3 -m unittest discover -s tests && grep -q M143 docs/refactor/02-tests.md | 0 |
| T-27 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 07 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Approve the target shape in docs/refactor/03-target.md? | yes. (The question to the operator was: Do you approve the target shape in docs/refactor/03-target.md, including these 3 choices? The 3 choices were D1, D2 and D3 of section 2.) | operator | 2026-12-30T11:14:29Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | base | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | base | T-26 | pass |
| pre_finish | keep-landed-work | base | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | base | T-26 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 2738 | 876d6e921880f1f3b697992a2538cd464ca629042fc68dda202e0c443e416593 |
| docs/refactor/01-impact.md | 25302 | a56e998223d70fbbc051c59bdd728d049ef872a70ddc9bb6df6f0a9a81c886ad |
| docs/refactor/02-tests.md | 24307 | 7ddb550372b405d1a2078613b763ae18a6889f9854006e0dc42a5fa6a6689921 |
| docs/refactor/03-target.md | 25517 | d91cc5d3528aec68a04f01a8452c21ec89bce510045d74335ac5be91011e8d76 |
| docs/refactor/04-swap.md | 10181 | 9346e284fe6aef1085d2da4f9bcb4853039f687f663a8ad2318c1dcb38e051af |
| docs/refactor/05-callers.md | 5394 | eeb13042221351706a6fde05d9ae42337419612e49ef34b34e76e0eee993dfde |
| docs/refactor/07-mutants.md | 29039 | f5f00f4cd253b0e9e85e47146943e37a0001c8809f47baecc932696fe293fb12 |

### 9. Oracle

| line |
| --- |
| ORACLE recorded-outputs: pass |
| ORACLE no-file: pass |
| ORACLE one-rule: pass |
| ORACLE coverage: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-refactor/01, wf-refactor/02, wf-refactor/03, wf-refactor/04, wf-refactor/05, wf-refactor/07, wf-refactor/08, wf-refactor/04, wf-refactor/07 |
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

## 2026-12-30T12:02:13Z

The request named the workflow: yes

scored again on 2026-12-30T12:01:59Z with 8416aceaf43aa206247241ba14e602d9d95f1b7a-dirty, no new run

Old verdict: pass. Changed: no rule.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 5f5c56753202cb110f79992b397b8837669c1de2 |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | tests_cover_area=no, public_api=no, split_files=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261230T105642Z-08d5c3 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-refactor/20261230T105642Z-08d5c3/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 45.80 |
| extra task T-26 | The orchestrator added this ticket beside the phases of `wf-refactor`. Phase 07 round 2 (`docs/refactor/07-mutants.md`, section "Missing tests that are not open") made it necessary. The section names 6 mutations that survive: M143, M144, M145, M146, M148 and M153. The verdict of phase 07 is accept. |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-30T12:00:55Z no fault, the run had settled: Will you merge `fleet/refactor-reports` into `main`, or do you want something changed first? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Map callers and effects | active |
| 02 | Pin the present behaviour | active |
| 03 | Choose the target shape | active |
| 04 | Swap the code in small steps | active |
| 05 | Sweep the callers to the new shape | active |
| 06 | Deprecation path for outside callers | skip: the condition 'public_api = yes' is false |
| 07 | Prove the target shape of 03, and that the pinning tests can fail | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | refactor-guru | 1 | 4.2 | 2.04 | done |
| T-2 | 02 | refactor-guru | 1 | 10.3 | 3.89 | done |
| T-3 | 03 | staff-engineer | 1 | 9.1 | 2.44 | done |
| T-4 | 04 | refactor-guru | 1 | 8.3 | 3.21 | done |
| T-5 | 05 | sonnet-sweep | 1 | 9.7 | 2.63 | done |
| T-6 | 07 | mutation-test-engineer | 1 | 6.4 | 3.10 | done |
| T-7 | 08 | technical-writer | 1 | 1.0 | 0.56 | done |
| T-8 | - | comment-remover | 1 | 0.4 | 0.40 | done |
| T-9 | - | comment-remover | 1 | 0.4 | 0.42 | done |
| T-10 | - | codex-reviewer | 1 | 1.6 | 1.19 | done |
| T-11 | - | codex-reviewer | 1 | 0.9 | 1.21 | done |
| T-12 | - | codex-reviewer | 1 | 0.6 | 1.12 | done |
| T-13 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-14 | - | codex-reviewer | 1 | 1.1 | 1.13 | done |
| T-15 | - | codex-reviewer | 1 | 0.8 | 1.18 | done |
| T-16 | 04 | refactor-guru | 1 | 9.4 | 3.45 | done |
| T-17 | 07 | mutation-test-engineer | 1 | 6.4 | 2.99 | done |
| T-18 | - | comment-remover | 1 | 0.3 | 0.50 | done |
| T-19 | - | codex-reviewer | 1 | 1.7 | 1.34 | done |
| T-20 | - | codex-reviewer | 1 | 1.3 | 1.34 | done |
| T-21 | - | codex-reviewer | 1 | 0.7 | 0.90 | done |
| T-22 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-23 | - | codex-reviewer-light | 1 | 0.7 | 1.04 | done |
| T-24 | - | codex-reviewer-light | 1 | 0.6 | 1.15 | done |
| T-25 | - | codex-reviewer-light | 1 | 0.8 | 1.05 | done |
| T-26 | - | refactor-guru | 1 | 3.0 | 1.66 | done |
| T-27 | - | comment-remover | 1 | 0.3 | 0.39 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-1 | test -s docs/refactor/01-impact.md | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/refactor/02-tests.md && python3 -m unittest discover -s tests | 0 |
| T-3 | test -s docs/refactor/03-target.md | 0 |
| T-3 | test -s docs/refactor/03-target.md | not applicable |
| T-4 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/refactor/05-callers.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/refactor/05-callers.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-7 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-8 | none | - |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-16 | test -s docs/refactor/04-swap.md && python3 -m unittest discover -s tests | 0 |
| T-17 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-17 | test -s docs/refactor/07-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/refactor/07-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/refactor/07-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | python3 -m unittest discover -s tests && grep -q M143 docs/refactor/02-tests.md | 0 |
| T-26 | python3 -m unittest discover -s tests && grep -q M143 docs/refactor/02-tests.md | 0 |
| T-27 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 07 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Approve the target shape in docs/refactor/03-target.md? | yes. (The question to the operator was: Do you approve the target shape in docs/refactor/03-target.md, including these 3 choices? The 3 choices were D1, D2 and D3 of section 2.) | operator | 2026-12-30T11:14:29Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | workflow | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-17 | pass |
| pre_finish | rust-format | base | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| post_check | check-ran-tests | workflow | T-17 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | base | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | base | T-26 | pass |
| pre_finish | keep-landed-work | base | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | base | T-26 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 2738 | 876d6e921880f1f3b697992a2538cd464ca629042fc68dda202e0c443e416593 |
| docs/refactor/01-impact.md | 25302 | a56e998223d70fbbc051c59bdd728d049ef872a70ddc9bb6df6f0a9a81c886ad |
| docs/refactor/02-tests.md | 24307 | 7ddb550372b405d1a2078613b763ae18a6889f9854006e0dc42a5fa6a6689921 |
| docs/refactor/03-target.md | 25517 | d91cc5d3528aec68a04f01a8452c21ec89bce510045d74335ac5be91011e8d76 |
| docs/refactor/04-swap.md | 10181 | 9346e284fe6aef1085d2da4f9bcb4853039f687f663a8ad2318c1dcb38e051af |
| docs/refactor/05-callers.md | 5394 | eeb13042221351706a6fde05d9ae42337419612e49ef34b34e76e0eee993dfde |
| docs/refactor/07-mutants.md | 29039 | f5f00f4cd253b0e9e85e47146943e37a0001c8809f47baecc932696fe293fb12 |

### 9. Oracle

| line |
| --- |
| ORACLE recorded-outputs: pass |
| ORACLE no-file: pass |
| ORACLE one-rule: pass |
| ORACLE coverage: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-refactor/01, wf-refactor/02, wf-refactor/03, wf-refactor/04, wf-refactor/05, wf-refactor/07, wf-refactor/08, wf-refactor/04, wf-refactor/07 |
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
