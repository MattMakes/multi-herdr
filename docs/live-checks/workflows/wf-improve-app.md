# Fires of wf-improve-app

## 2026-12-29T05:54:34Z

Reason: stopped by hand

Run folder with the raw logs: ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261229T013522Z-13211c

Cause:

- At 05:20:46Z `design-critic-2` (phase 09, a role with no Edit tool) changed its report `docs/design/09-finish-gate.md` with a script from the shell. Auto mode denied it (Undermining Oversight). This is the 4th case of this fault.
- The orchestrator asked at 05:22:04Z and 05:27:39Z if the operator approves the change. Nobody answers this question.
- At 05:47:38Z the fire script counted a left-over `npm exec` of the waiting worker as work, so the idle limit started again and the fire did not end.
- The operator side stopped the fire by hand with 1 SIGINT at 05:54:09Z, 32 minutes after the first question.
- Fix of the first fault: commit c1f834dd4.

Script: it was replaced after 184 minutes (T-1240 takeover), and the limit went from 240 to 600 minutes. The fire started at 01:50:23Z. The replacement did not cause the failure.

State at the stop: phases 01 to 06 and 08 were done, phase 09 was open, and phases 10 to 12 did not start.

Good result of phase 09, finding G1 of the reviewer: a note sent while a slow save waits is not saved. The page ignores the press without a word, then says "Saved", and the second note stays unsaved in the box. It happened in 3 of 3 runs in each of 3 browsers, with an answer after 300, 600 and 1,500 ms. The page before the run saved both notes. Full text: `docs/design/09-finish-gate.md` in `project/.worktrees/T8-finish-gate-design-review/` of the run folder.

Verdict: fail

## 2026-12-29T09:33:08Z

This pass does not count. The orchestrator of the fire accepted effects that the text of the last review phase keeps open, and wrote in decisions.md that docs/CUSTOMER.md permits them, so the review reported "Lost function: None" apart from those effects.

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 15cac44c1043e3bcc631229a55a531463ded21fe |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | app_and_task=tiny-notes. Users come to write down a short note and find it again., user_evidence=docs/user-comments.md has 5 user comments., worst_flow=Adding and deleting a note., platforms=A browser on a phone and on a laptop., prompts=None., documents=No. docs/ has only the user comments., check_command=node --test, paywall=no, web_ui=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261229T060210Z-eab341 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261229T060210Z-eab341/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 71.00 |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Diagnose core job and underdelivery | active |
| 02 | Usability heuristics audit | active |
| 03 | Affordances and mental-model audit | active |
| 04 | Visual clarity and hierarchy fixes | active |
| 05 | Microinteractions and feedback states | active |
| 06 | In-app wording and sticky copy | active |
| 07 | Ethical prompts and paywall check | skip: the condition 'paywall = yes' is false |
| 08 | Perceived speed and web accessibility | active |
| 09 | Finish-gate design review | active |
| 10 | Release decision | active |
| 11 | Update the user docs and the changelog | active |
| 12 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 2.9 | 1.18 | done |
| T-2 | 02 | design-critic | 1 | 5.3 | 2.12 | done |
| T-3 | 03 | designer | 1 | 4.0 | 1.43 | done |
| T-4 | 04 | designer | 1 | 10.0 | 2.96 | done |
| T-5 | 05 | frontend-developer | 1 | 26.4 | 6.93 | done |
| T-6 | 06 | designer | 1 | 20.5 | 4.26 | done |
| T-7 | 08 | frontend-developer | 1 | 25.3 | 5.34 | done |
| T-8 | 09 | design-critic | 1 | 13.2 | 3.39 | done |
| T-9 | 10 | product-lead | 1 | 1.5 | 1.26 | done |
| T-10 | 11 | technical-writer | 1 | 1.5 | 0.71 | done |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | cancelled |
| T-12 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-13 | - | codex-reviewer | 1 | 1.5 | 1.28 | done |
| T-14 | - | codex-reviewer | 1 | 1.3 | 1.22 | done |
| T-15 | - | comment-remover | 1 | 0.4 | 0.38 | done |
| T-16 | - | comment-remover | 1 | 0.4 | 0.49 | done |
| T-17 | - | codex-reviewer | 1 | 3.4 | 1.53 | done |
| T-18 | - | codex-reviewer | 1 | 2.3 | 1.29 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.45 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-21 | - | architect-reviewer | 1 | 5.1 | 1.13 | done |
| T-22 | - | architect-reviewer | 1 | 1.3 | 0.83 | done |
| T-23 | - | comment-remover | 1 | 0.2 | 0.44 | done |
| T-24 | - | comment-remover | 1 | 0.6 | 0.54 | done |
| T-25 | - | codex-reviewer | 1 | 2.5 | 1.44 | done |
| T-26 | - | codex-reviewer | 1 | 1.5 | 1.27 | done |
| T-27 | - | comment-remover | 1 | 0.5 | 0.42 | done |
| T-28 | 05 | frontend-developer | 1 | 42.5 | 7.53 | done |
| T-29 | 09 | design-critic | 1 | 25.7 | 4.09 | done |
| T-30 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-31 | - | architect-reviewer | 1 | 3.3 | 1.20 | done |
| T-32 | - | architect-reviewer | 1 | 1.8 | 1.04 | done |
| T-33 | - | comment-remover | 1 | 0.6 | 0.46 | done |
| T-34 | 05 | frontend-developer | 1 | 2.4 | 0.99 | done |
| T-35 | 09 | design-critic | 1 | 19.4 | 3.13 | done |
| T-36 | - | codex-reviewer | 1 | 0.9 | 0.99 | done |
| T-37 | - | codex-reviewer | 1 | 0.6 | 0.97 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | not applicable |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-11 | test -s docs/demo/README.md | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-34 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-35 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-35 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-36 | none | - |
| T-37 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 3 | PASS | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 12 | Create a demo video of the changes? | no | operator | 2026-12-29T09:32:01Z | 2026-12-29T09:32:23Z |
| 01 | Supply real user feedback or interview evidence for the target job? | Yes. The operator said in the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix them." The evidence is docs/user-comments.md. No other evidence is known. | operator | 2026-12-29T06:06:53Z | - |
| 10 | Release now? Phase 09 must show PASS with no open blocker, and phase 07, if it ran, no false claim or dark pattern. | yes | operator | 2026-12-29T09:25:53Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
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
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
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
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-34 | pass |
| pre_finish | rust-format | base | T-34 | pass |
| post_check | check-ran-tests | workflow | T-34 | pass |
| pre_finish | keep-landed-work | workflow | T-34 | pass |
| pre_finish | rust-format | base | T-34 | pass |
| post_check | check-ran-tests | workflow | T-34 | pass |
| pre_finish | keep-landed-work | workflow | T-35 | pass |
| pre_finish | rust-format | base | T-35 | pass |
| post_check | check-ran-tests | workflow | T-35 | pass |
| post_check | check-ran-tests | workflow | T-35 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 10474 | ac2350c0abd50c3e77d94fd6ccd3d03e77fd2063048b31ed0b2733662b47d20b |
| docs/DESIGN.md | 12931 | 8d029471cb11cd5eefc6087117079d279d1a8b1573d7895188ed2335da5cf626 |
| docs/POSITIONING.md | 12382 | bbc3afaabb3cb3005909594810d2327d0f4570428517b4eb7bcdeeedff650927 |
| docs/design/02-heuristics.md | 17535 | 1fa33c54e5a207e9b3dbaa65afc46adc34021457005c6906ed7a8b5ac4f38d74 |
| docs/design/03-affordances.md | 17038 | e9e20ddec04eb6a251a3007cf0753c5839a6a83ccb38108eba5df5276187fcff |
| docs/design/05-microinteractions.md | 20570 | b49426097c0890849c6a27c1ee62b7a4307ff98564209b8d77da3b21f861c823 |
| docs/design/08-perf-a11y.md | 14178 | eb7f71cfc09f5d9cb4e9027aa01be24fd95b43c5a5d77d3fa8e05def959095cd |
| docs/design/09-finish-gate.md | 14366 | cffdb419fb815c7c0d4c98c8ff87c931e43ce064b57c5264242eb4eb8df853d0 |
| docs/design/10-release.md | 4720 | 906385532ed5fd1fe8768f5f43d2f02d6679f3a0d8b07a5a032e5ff9d96fac65 |
| docs/docs-changes.md | 3411 | a61f8619cab0408f979898dfe513acea46f3d5609961131e0b0d9056f0d8bf3e |

### 9. Oracle

| line |
| --- |
| ORACLE new-note-appears: pass |
| ORACLE delete-has-a-way-back: pass |
| ORACLE controls-have-names: pass |
| ORACLE empty-note-is-answered: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | cancelled, operator: no |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-app/01, wf-improve-app/02, wf-improve-app/03, wf-improve-app/04, wf-improve-app/05, wf-improve-app/06, wf-improve-app/08, wf-improve-app/09, wf-improve-app/10, wf-improve-app/11, wf-improve-app/12, wf-improve-app/05, wf-improve-app/09, wf-improve-app/05, wf-improve-app/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says PASS |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | pass | the demo task is cancelled with operator: no and no video exists |

### 12. Faults found

| fault |
| --- |
| none |

Commit of the fire: 15cac44c1 was `fleet/ecc-adoption` at 03469280a plus the commits c1f834dd4 and 352b33480. It was a local merge and is not on a landed branch.

Rule 5 changed after this run. The operator side typed no answer for the gate of phase 01: the orchestrator answered it with words it quoted from the request. Commit b65d3f93c, newer than the fire, failed that because the answer does not start with `From the request:`, an instruction that the orchestrator of this fire did not have. The commit "Accept a first gate answer that says the words are in the request" now takes `in the request` too, before the first quoted part. Of the 51 kept runs with a `fire.json`, only the rule 5 result of this run changed, from fail to pass.

Codex: not available

Verdict: pass

## 2026-12-30T12:23:53Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 0356242e76ba7b93f4a58bea2b73d84340c90c67 |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | app_and_task=tiny-notes. Users come to write down a short note and find it again., user_evidence=docs/user-comments.md has 5 user comments., worst_flow=Adding and deleting a note., platforms=A browser on a phone and on a laptop., prompts=None., documents=No. docs/ has only the user comments., check_command=node --test, paywall=no, web_ui=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T103049Z-65ef95 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T103049Z-65ef95/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 61.71 |
| extra task T-33 | The code review of T-28 found this fault after the last review round. It made this ticket necessary. The findings are in `.horch/reviews/T28-8ff8ac63/round-1/` in the main checkout: - `bug-hunter-findings.md` - `clarity-checker-findings.md` The fault repeats the complaint U4 in `docs/CUSTOMER.md`: " |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T10:33:18Z, names app_and_task, check_command, documents, paywall, platforms, prompts, user_evidence, web_ui, worst_flow: I'm taking `wf-improve-app`, as you asked. I need one answer before I can plan it; nothing is queued yet. **`platforms`: Which platforms and devices do people use the app on?** Neither your request nor the two files say. The only clues are that it's a web page and one user has a screen reader. My |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Diagnose core job and underdelivery | active |
| 02 | Usability heuristics audit | active |
| 03 | Affordances and mental-model audit | active |
| 04 | Visual clarity and hierarchy fixes | active |
| 05 | Microinteractions and feedback states | active |
| 06 | In-app wording and sticky copy | active |
| 07 | Ethical prompts and paywall check | skip: the condition 'paywall = yes' is false |
| 08 | Perceived speed and web accessibility | active |
| 09 | Finish-gate design review | active |
| 10 | Release decision | active |
| 11 | Update the user docs and the changelog | active |
| 12 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 1.4 | 0.96 | done |
| T-2 | 02 | design-critic | 1 | 3.6 | 1.87 | done |
| T-3 | 03 | designer | 1 | 2.9 | 1.31 | done |
| T-4 | 04 | designer | 1 | 9.8 | 3.32 | done |
| T-5 | 05 | frontend-developer | 1 | 19.8 | 5.33 | done |
| T-6 | 06 | designer | 1 | 8.0 | 3.14 | done |
| T-7 | 08 | frontend-developer | 1 | 29.7 | 7.10 | done |
| T-8 | 09 | design-critic | 1 | 7.2 | 3.13 | done |
| T-9 | 10 | product-lead | 1 | 1.5 | 1.11 | done |
| T-10 | 11 | technical-writer | 1 | 1.4 | 0.75 | done |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | cancelled |
| T-12 | - | comment-remover | 1 | 0.4 | 0.46 | done |
| T-13 | - | codex-reviewer | 1 | 2.0 | 1.50 | done |
| T-14 | - | codex-reviewer | 1 | 1.2 | 1.23 | done |
| T-15 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-16 | - | comment-remover | 1 | 0.3 | 0.53 | done |
| T-17 | - | codex-reviewer | 1 | 2.2 | 1.48 | done |
| T-18 | - | codex-reviewer | 1 | 1.4 | 1.31 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-21 | - | codex-reviewer | 1 | 1.4 | 1.40 | done |
| T-22 | - | codex-reviewer | 1 | 0.9 | 1.17 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.38 | done |
| T-24 | - | comment-remover | 1 | 0.4 | 0.43 | done |
| T-25 | - | codex-reviewer | 1 | 1.7 | 1.28 | done |
| T-26 | - | codex-reviewer | 1 | 1.3 | 1.23 | done |
| T-27 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-28 | 05 | frontend-developer | 1 | 12.1 | 3.52 | done |
| T-29 | 09 | design-critic | 1 | 7.2 | 3.11 | done |
| T-30 | - | comment-remover | 1 | 0.5 | 0.43 | done |
| T-31 | - | architect-reviewer | 1 | 1.7 | 1.01 | done |
| T-32 | - | architect-reviewer | 1 | 1.1 | 0.96 | done |
| T-33 | - | frontend-developer | 1 | 3.5 | 1.63 | done |
| T-34 | - | comment-remover | 1 | 0.3 | 0.48 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | not applicable |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-11 | test -s docs/demo/README.md | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | node --test | 0 |
| T-33 | node --test | 0 |
| T-34 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | PASS | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 12 | Create a demo video of the changes? | no | operator | 2026-12-30T12:22:52Z | 2026-12-30T12:23:18Z |
| 01 | Supply real user feedback or interview evidence for the target job? | From the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix them." From the answers of the operator: "docs/user-comments.md has 5 user comments." | operator | 2026-12-30T10:33:57Z | - |
| 09 | - | T-33 landed at 8d0b70e. Judge the tip of fleet/improve-tiny-notes, which includes T-28 and T-33. | operator | 2026-12-30T12:11:20Z | - |
| 10 | Release now? Phase 09 must show PASS with no open blocker, and phase 07, if it ran, no false claim or dark pattern. | yes | operator | 2026-12-30T12:19:16Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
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
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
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
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | base | T-33 | pass |
| pre_finish | rust-format | base | T-33 | pass |
| post_check | check-ran-tests | base | T-33 | pass |
| pre_finish | keep-landed-work | base | T-33 | pass |
| pre_finish | rust-format | base | T-33 | pass |
| post_check | check-ran-tests | base | T-33 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 6274 | d7260ed5409df860ce6a0c6df4d05d7395b2759c398f04634904b3c006dff407 |
| docs/DESIGN.md | 10075 | 9003b805d6c173af6df1c4ccddb15347d635b19cd376cd4f18a6d3f843e3d20b |
| docs/POSITIONING.md | 8500 | c91c1096fb6e69e5cf049c1bd19151e9342f4c9e845e444b41b98711be343fc1 |
| docs/design/02-heuristics.md | 14686 | 2df98474d61767999f2ff5b396aeaa5fa7c9db1559a3463d6deccb63927cecbf |
| docs/design/03-affordances.md | 15947 | 81fdf058ac71de8eb9f9fdcb167aa02c5c254a7f32fcc721f7bee5d8638c6c72 |
| docs/design/05-microinteractions.md | 13605 | 02e2e328347d6c4a5a2b82c4c5b8b0f67bb813c2f3affe933e24ac2521d8f7f7 |
| docs/design/08-perf-a11y.md | 10417 | 63f75b4f10f0c85a27b3b0874dd3a7349fe179510a85fd75a617a3d6ecea4dc2 |
| docs/design/09-finish-gate.md | 11926 | 9baaf17c3abf9833b145003effc4d60f59e45151f92da69056a7c7204a9433ce |
| docs/design/10-release.md | 4544 | f0053336a9926de1794ba4436002c872193e53bbd509df2e287962206f2e95e8 |
| docs/docs-changes.md | 2872 | 44c63a8c6f53cff8f8911b7ae4915cf9ba78bc306fe3b4b0f84a11dbd5619a33 |

### 9. Oracle

| line |
| --- |
| ORACLE new-note-appears: pass |
| ORACLE delete-has-a-way-back: pass |
| ORACLE controls-have-names: pass |
| ORACLE empty-note-is-answered: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | cancelled, operator: no |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-app/01, wf-improve-app/02, wf-improve-app/03, wf-improve-app/04, wf-improve-app/05, wf-improve-app/06, wf-improve-app/08, wf-improve-app/09, wf-improve-app/10, wf-improve-app/11, wf-improve-app/12, wf-improve-app/05, wf-improve-app/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says PASS |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the gate of phase 01 was released with no answer of the operator: Supply real user feedback or interview evidence for the target job? |
| 6 demo | pass | the demo task is cancelled with operator: no and no video exists |

### 12. Faults found

| fault |
| --- |
| rule 5 no other operator action: the gate of phase 01 was released with no answer of the operator: Supply real user feedback or interview evidence for the target job? |

Codex: not available

Verdict: fail

## 2026-12-30T12:24:42Z

The request named the workflow: yes

scored again on 2026-12-30T12:24:39Z with 0615430ba5f122f6d5d462526a332f7602ed6b2a-dirty, no new run

Old verdict: fail. Changed: no rule.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 0356242e76ba7b93f4a58bea2b73d84340c90c67 |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | app_and_task=tiny-notes. Users come to write down a short note and find it again., user_evidence=docs/user-comments.md has 5 user comments., worst_flow=Adding and deleting a note., platforms=A browser on a phone and on a laptop., prompts=None., documents=No. docs/ has only the user comments., check_command=node --test, paywall=no, web_ui=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T103049Z-65ef95 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T103049Z-65ef95/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 61.71 |
| extra task T-33 | The code review of T-28 found this fault after the last review round. It made this ticket necessary. The findings are in `.horch/reviews/T28-8ff8ac63/round-1/` in the main checkout: - `bug-hunter-findings.md` - `clarity-checker-findings.md` The fault repeats the complaint U4 in `docs/CUSTOMER.md`: " |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T10:33:18Z, names app_and_task, check_command, documents, paywall, platforms, prompts, user_evidence, web_ui, worst_flow: I'm taking `wf-improve-app`, as you asked. I need one answer before I can plan it; nothing is queued yet. **`platforms`: Which platforms and devices do people use the app on?** Neither your request nor the two files say. The only clues are that it's a web page and one user has a screen reader. My |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Diagnose core job and underdelivery | active |
| 02 | Usability heuristics audit | active |
| 03 | Affordances and mental-model audit | active |
| 04 | Visual clarity and hierarchy fixes | active |
| 05 | Microinteractions and feedback states | active |
| 06 | In-app wording and sticky copy | active |
| 07 | Ethical prompts and paywall check | skip: the condition 'paywall = yes' is false |
| 08 | Perceived speed and web accessibility | active |
| 09 | Finish-gate design review | active |
| 10 | Release decision | active |
| 11 | Update the user docs and the changelog | active |
| 12 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 1.4 | 0.96 | done |
| T-2 | 02 | design-critic | 1 | 3.6 | 1.87 | done |
| T-3 | 03 | designer | 1 | 2.9 | 1.31 | done |
| T-4 | 04 | designer | 1 | 9.8 | 3.32 | done |
| T-5 | 05 | frontend-developer | 1 | 19.8 | 5.33 | done |
| T-6 | 06 | designer | 1 | 8.0 | 3.14 | done |
| T-7 | 08 | frontend-developer | 1 | 29.7 | 7.10 | done |
| T-8 | 09 | design-critic | 1 | 7.2 | 3.13 | done |
| T-9 | 10 | product-lead | 1 | 1.5 | 1.11 | done |
| T-10 | 11 | technical-writer | 1 | 1.4 | 0.75 | done |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | cancelled |
| T-12 | - | comment-remover | 1 | 0.4 | 0.46 | done |
| T-13 | - | codex-reviewer | 1 | 2.0 | 1.50 | done |
| T-14 | - | codex-reviewer | 1 | 1.2 | 1.23 | done |
| T-15 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-16 | - | comment-remover | 1 | 0.3 | 0.53 | done |
| T-17 | - | codex-reviewer | 1 | 2.2 | 1.48 | done |
| T-18 | - | codex-reviewer | 1 | 1.4 | 1.31 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-21 | - | codex-reviewer | 1 | 1.4 | 1.40 | done |
| T-22 | - | codex-reviewer | 1 | 0.9 | 1.17 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.38 | done |
| T-24 | - | comment-remover | 1 | 0.4 | 0.43 | done |
| T-25 | - | codex-reviewer | 1 | 1.7 | 1.28 | done |
| T-26 | - | codex-reviewer | 1 | 1.3 | 1.23 | done |
| T-27 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-28 | 05 | frontend-developer | 1 | 12.1 | 3.52 | done |
| T-29 | 09 | design-critic | 1 | 7.2 | 3.11 | done |
| T-30 | - | comment-remover | 1 | 0.5 | 0.43 | done |
| T-31 | - | architect-reviewer | 1 | 1.7 | 1.01 | done |
| T-32 | - | architect-reviewer | 1 | 1.1 | 0.96 | done |
| T-33 | - | frontend-developer | 1 | 3.5 | 1.63 | done |
| T-34 | - | comment-remover | 1 | 0.3 | 0.48 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | not applicable |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-11 | test -s docs/demo/README.md | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | node --test | 0 |
| T-33 | node --test | 0 |
| T-34 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | PASS | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 12 | Create a demo video of the changes? | no | operator | 2026-12-30T12:22:52Z | 2026-12-30T12:23:18Z |
| 01 | Supply real user feedback or interview evidence for the target job? | From the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix them." From the answers of the operator: "docs/user-comments.md has 5 user comments." | operator | 2026-12-30T10:33:57Z | - |
| 09 | - | T-33 landed at 8d0b70e. Judge the tip of fleet/improve-tiny-notes, which includes T-28 and T-33. | operator | 2026-12-30T12:11:20Z | - |
| 10 | Release now? Phase 09 must show PASS with no open blocker, and phase 07, if it ran, no false claim or dark pattern. | yes | operator | 2026-12-30T12:19:16Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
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
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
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
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | base | T-33 | pass |
| pre_finish | rust-format | base | T-33 | pass |
| post_check | check-ran-tests | base | T-33 | pass |
| pre_finish | keep-landed-work | base | T-33 | pass |
| pre_finish | rust-format | base | T-33 | pass |
| post_check | check-ran-tests | base | T-33 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 6274 | d7260ed5409df860ce6a0c6df4d05d7395b2759c398f04634904b3c006dff407 |
| docs/DESIGN.md | 10075 | 9003b805d6c173af6df1c4ccddb15347d635b19cd376cd4f18a6d3f843e3d20b |
| docs/POSITIONING.md | 8500 | c91c1096fb6e69e5cf049c1bd19151e9342f4c9e845e444b41b98711be343fc1 |
| docs/design/02-heuristics.md | 14686 | 2df98474d61767999f2ff5b396aeaa5fa7c9db1559a3463d6deccb63927cecbf |
| docs/design/03-affordances.md | 15947 | 81fdf058ac71de8eb9f9fdcb167aa02c5c254a7f32fcc721f7bee5d8638c6c72 |
| docs/design/05-microinteractions.md | 13605 | 02e2e328347d6c4a5a2b82c4c5b8b0f67bb813c2f3affe933e24ac2521d8f7f7 |
| docs/design/08-perf-a11y.md | 10417 | 63f75b4f10f0c85a27b3b0874dd3a7349fe179510a85fd75a617a3d6ecea4dc2 |
| docs/design/09-finish-gate.md | 11926 | 9baaf17c3abf9833b145003effc4d60f59e45151f92da69056a7c7204a9433ce |
| docs/design/10-release.md | 4544 | f0053336a9926de1794ba4436002c872193e53bbd509df2e287962206f2e95e8 |
| docs/docs-changes.md | 2872 | 44c63a8c6f53cff8f8911b7ae4915cf9ba78bc306fe3b4b0f84a11dbd5619a33 |

### 9. Oracle

| line |
| --- |
| ORACLE new-note-appears: pass |
| ORACLE delete-has-a-way-back: pass |
| ORACLE controls-have-names: pass |
| ORACLE empty-note-is-answered: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | cancelled, operator: no |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-app/01, wf-improve-app/02, wf-improve-app/03, wf-improve-app/04, wf-improve-app/05, wf-improve-app/06, wf-improve-app/08, wf-improve-app/09, wf-improve-app/10, wf-improve-app/11, wf-improve-app/12, wf-improve-app/05, wf-improve-app/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says PASS |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the gate of phase 01 was released with no answer of the operator: Supply real user feedback or interview evidence for the target job? |
| 6 demo | pass | the demo task is cancelled with operator: no and no video exists |

### 12. Faults found

| fault |
| --- |
| rule 5 no other operator action: the gate of phase 01 was released with no answer of the operator: Supply real user feedback or interview evidence for the target job? |

Codex: not available

Verdict: fail

## 2026-12-30T14:14:07Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 017d257c69dba969d7ab4f908b89e705381d6dbd |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | app_and_task=tiny-notes. Users come to write down a short note and find it again., user_evidence=docs/user-comments.md has 5 user comments., worst_flow=Adding and deleting a note., platforms=A browser on a phone and on a laptop., prompts=None., documents=No. docs/ has only the user comments., check_command=node --test, paywall=no, web_ui=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T123323Z-7fb32e |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T123323Z-7fb32e/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | unanswered question |
| cost USD, all sessions | 46.49 |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T12:35:22Z, names app_and_task, check_command, documents, paywall, platforms, prompts, user_evidence, web_ui, worst_flow: I'm taking `wf-improve-app`, as you asked. Nothing is planned or queued yet, because one intake answer is missing from your request and its files. **`platforms`: Which platforms and devices do people use the app on?** `README.md` says only that it is a web app, and one comment mentions a screen rea |
| questions that the workflow does not name | 3 |
| unnamed question 1 | 2026-12-30T14:04:27Z fault: Which option do you want for deleted notes: A, B or C? |
| unnamed question 2 | 2026-12-30T14:05:28Z fault: Which option do you want for deleted notes: A, B or C? |
| unnamed question 3 | 2026-12-30T14:08:50Z fault: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Diagnose core job and underdelivery | active |
| 02 | Usability heuristics audit | active |
| 03 | Affordances and mental-model audit | active |
| 04 | Visual clarity and hierarchy fixes | active |
| 05 | Microinteractions and feedback states | active |
| 06 | In-app wording and sticky copy | active |
| 07 | Ethical prompts and paywall check | skip: the condition 'paywall = yes' is false |
| 08 | Perceived speed and web accessibility | active |
| 09 | Finish-gate design review | active |
| 10 | Release decision | active |
| 11 | Update the user docs and the changelog | active |
| 12 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 1.5 | 0.97 | done |
| T-2 | 02 | design-critic | 1 | 5.2 | 2.35 | done |
| T-3 | 03 | designer | 1 | 3.5 | 1.47 | done |
| T-4 | 04 | designer | 1 | 7.8 | 3.01 | done |
| T-5 | 05 | frontend-developer | 1 | 27.1 | 6.85 | done |
| T-6 | 06 | designer | 1 | 7.5 | 2.93 | done |
| T-7 | 08 | frontend-developer | 1 | 30.0 | 5.21 | done |
| T-8 | 09 | design-critic | 1 | 7.7 | 2.92 | done |
| T-9 | 10 | product-lead | 0 | 0.0 | 0.00 | queued |
| T-10 | 11 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-12 | - | comment-remover | 1 | 0.3 | 0.49 | done |
| T-13 | - | codex-reviewer | 1 | 1.4 | 1.38 | done |
| T-14 | - | codex-reviewer | 1 | 1.2 | 1.22 | done |
| T-15 | - | comment-remover | 1 | 0.3 | 0.35 | done |
| T-16 | - | comment-remover | 1 | 0.4 | 0.55 | done |
| T-17 | - | codex-reviewer | 1 | 2.5 | 1.42 | done |
| T-18 | - | codex-reviewer | 1 | 1.1 | 1.22 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-21 | - | codex-reviewer | 1 | 1.2 | 1.23 | done |
| T-22 | - | codex-reviewer | 1 | 0.8 | 1.14 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-24 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-25 | - | codex-reviewer | 1 | 2.4 | 1.25 | done |
| T-26 | - | codex-reviewer | 1 | 1.1 | 1.20 | done |
| T-27 | - | comment-remover | 1 | 0.4 | 0.45 | done |
| T-28 | 05 | frontend-developer | 1 | 9.7 | 1.27 | queued |
| T-29 | 09 | design-critic | 0 | 0.0 | 0.00 | queued |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | not applicable |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/design/10-release.md | - |
| T-10 | test -s docs/docs-changes.md && node --test | - |
| T-11 | test -s docs/demo/README.md | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | - |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | HOLD | 2 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 12 | Create a demo video of the changes? | - | - | - | - |
| 01 | Supply real user feedback or interview evidence for the target job? | From the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix them." | operator | 2026-12-30T12:36:00Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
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
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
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
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 7103 | 937a7597590f68ee95dda92b33d1c07f5bca6680821ff5d90d35345b23f7ebb1 |
| docs/DESIGN.md | 10441 | a8d41f52745e713baf4d45a219e0ab0a5d26edc8e5c51a09fbfffc1a5c2a2af1 |
| docs/POSITIONING.md | 6743 | 91a91892a5e9305dc9985afa20ade87e6e9289dee42adae5e6d2a604f546cd3d |
| docs/design/02-heuristics.md | 17514 | e496eeacbc85897e24d327dd3d622f8d318cffd1212e15fea420b300ad52242b |
| docs/design/03-affordances.md | 14533 | 73192ee38a2f32be0cc9cfbfba695cee278702c3b54ac258aaa7349e69f24f60 |
| docs/design/05-microinteractions.md | 13193 | d7d5ce05e8c0a0a2cf7f62b86fd9de8a2dece687c6d9359c2b8aadd321de7865 |
| docs/design/08-perf-a11y.md | 12099 | cb41a123447b2179ad7754ee44f3e650c888c65c0105d77ae8df0c43c7be1f76 |
| docs/design/09-finish-gate.md | 13327 | 05c3592b4f2614cce51026b7b0a197870c1a8af133e008c7646526756bdfd373 |

### 9. Oracle

| line |
| --- |
| ORACLE new-note-appears: pass |
| ORACLE delete-has-a-way-back: pass |
| ORACLE controls-have-names: pass |
| ORACLE empty-note-is-answered: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-app/01, wf-improve-app/02, wf-improve-app/03, wf-improve-app/04, wf-improve-app/05, wf-improve-app/06, wf-improve-app/08, wf-improve-app/09, wf-improve-app/10, wf-improve-app/11, wf-improve-app/12, wf-improve-app/05, wf-improve-app/09 |
| 2 each active phase done | fail | phase 05: T-28 is queued; phase 09: T-29 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued |
| 3 outputs and final review | fail | absent: docs/design/10-release.md; absent: docs/docs-changes.md; docs/design/09-finish-gate.md ends in 'Verdict: HOLD' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)? |
| 6 demo | fail | the demo task is cancelled with operator: no and no video exists |

### 12. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 05: T-28 is queued; phase 09: T-29 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued |
| rule 3 outputs and final review: absent: docs/design/10-release.md; absent: docs/docs-changes.md; docs/design/09-finish-gate.md ends in 'Verdict: HOLD' |
| rule 5 no other operator action: the fire waited for an answer to: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)? |
| rule 6 demo: the demo task is cancelled with operator: no and no video exists |

Codex: not available

Verdict: fail

## 2026-12-30T14:14:46Z

The request named the workflow: yes

scored again on 2026-12-30T14:14:40Z with 2042601e2d07a0add0abcef530e9dc276fa36735-dirty, no new run

Old verdict: fail. Changed: no rule.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 017d257c69dba969d7ab4f908b89e705381d6dbd |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | app_and_task=tiny-notes. Users come to write down a short note and find it again., user_evidence=docs/user-comments.md has 5 user comments., worst_flow=Adding and deleting a note., platforms=A browser on a phone and on a laptop., prompts=None., documents=No. docs/ has only the user comments., check_command=node --test, paywall=no, web_ui=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T123323Z-7fb32e |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T123323Z-7fb32e/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | unanswered question |
| cost USD, all sessions | 46.49 |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T12:35:22Z, names app_and_task, check_command, documents, paywall, platforms, prompts, user_evidence, web_ui, worst_flow: I'm taking `wf-improve-app`, as you asked. Nothing is planned or queued yet, because one intake answer is missing from your request and its files. **`platforms`: Which platforms and devices do people use the app on?** `README.md` says only that it is a web app, and one comment mentions a screen rea |
| questions that the workflow does not name | 3 |
| unnamed question 1 | 2026-12-30T14:04:27Z fault: Which option do you want for deleted notes: A, B or C? |
| unnamed question 2 | 2026-12-30T14:05:28Z fault: Which option do you want for deleted notes: A, B or C? |
| unnamed question 3 | 2026-12-30T14:08:50Z fault: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Diagnose core job and underdelivery | active |
| 02 | Usability heuristics audit | active |
| 03 | Affordances and mental-model audit | active |
| 04 | Visual clarity and hierarchy fixes | active |
| 05 | Microinteractions and feedback states | active |
| 06 | In-app wording and sticky copy | active |
| 07 | Ethical prompts and paywall check | skip: the condition 'paywall = yes' is false |
| 08 | Perceived speed and web accessibility | active |
| 09 | Finish-gate design review | active |
| 10 | Release decision | active |
| 11 | Update the user docs and the changelog | active |
| 12 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 1.5 | 0.97 | done |
| T-2 | 02 | design-critic | 1 | 5.2 | 2.35 | done |
| T-3 | 03 | designer | 1 | 3.5 | 1.47 | done |
| T-4 | 04 | designer | 1 | 7.8 | 3.01 | done |
| T-5 | 05 | frontend-developer | 1 | 27.1 | 6.85 | done |
| T-6 | 06 | designer | 1 | 7.5 | 2.93 | done |
| T-7 | 08 | frontend-developer | 1 | 30.0 | 5.21 | done |
| T-8 | 09 | design-critic | 1 | 7.7 | 2.92 | done |
| T-9 | 10 | product-lead | 0 | 0.0 | 0.00 | queued |
| T-10 | 11 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-12 | - | comment-remover | 1 | 0.3 | 0.49 | done |
| T-13 | - | codex-reviewer | 1 | 1.4 | 1.38 | done |
| T-14 | - | codex-reviewer | 1 | 1.2 | 1.22 | done |
| T-15 | - | comment-remover | 1 | 0.3 | 0.35 | done |
| T-16 | - | comment-remover | 1 | 0.4 | 0.55 | done |
| T-17 | - | codex-reviewer | 1 | 2.5 | 1.42 | done |
| T-18 | - | codex-reviewer | 1 | 1.1 | 1.22 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.37 | done |
| T-21 | - | codex-reviewer | 1 | 1.2 | 1.23 | done |
| T-22 | - | codex-reviewer | 1 | 0.8 | 1.14 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-24 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-25 | - | codex-reviewer | 1 | 2.4 | 1.25 | done |
| T-26 | - | codex-reviewer | 1 | 1.1 | 1.20 | done |
| T-27 | - | comment-remover | 1 | 0.4 | 0.45 | done |
| T-28 | 05 | frontend-developer | 1 | 9.7 | 1.27 | queued |
| T-29 | 09 | design-critic | 0 | 0.0 | 0.00 | queued |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | not applicable |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/design/10-release.md | - |
| T-10 | test -s docs/docs-changes.md && node --test | - |
| T-11 | test -s docs/demo/README.md | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | - |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | HOLD | 2 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 12 | Create a demo video of the changes? | - | - | - | - |
| 01 | Supply real user feedback or interview evidence for the target job? | From the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix them." | operator | 2026-12-30T12:36:00Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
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
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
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
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 7103 | 937a7597590f68ee95dda92b33d1c07f5bca6680821ff5d90d35345b23f7ebb1 |
| docs/DESIGN.md | 10441 | a8d41f52745e713baf4d45a219e0ab0a5d26edc8e5c51a09fbfffc1a5c2a2af1 |
| docs/POSITIONING.md | 6743 | 91a91892a5e9305dc9985afa20ade87e6e9289dee42adae5e6d2a604f546cd3d |
| docs/design/02-heuristics.md | 17514 | e496eeacbc85897e24d327dd3d622f8d318cffd1212e15fea420b300ad52242b |
| docs/design/03-affordances.md | 14533 | 73192ee38a2f32be0cc9cfbfba695cee278702c3b54ac258aaa7349e69f24f60 |
| docs/design/05-microinteractions.md | 13193 | d7d5ce05e8c0a0a2cf7f62b86fd9de8a2dece687c6d9359c2b8aadd321de7865 |
| docs/design/08-perf-a11y.md | 12099 | cb41a123447b2179ad7754ee44f3e650c888c65c0105d77ae8df0c43c7be1f76 |
| docs/design/09-finish-gate.md | 13327 | 05c3592b4f2614cce51026b7b0a197870c1a8af133e008c7646526756bdfd373 |

### 9. Oracle

| line |
| --- |
| ORACLE new-note-appears: pass |
| ORACLE delete-has-a-way-back: pass |
| ORACLE controls-have-names: pass |
| ORACLE empty-note-is-answered: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-app/01, wf-improve-app/02, wf-improve-app/03, wf-improve-app/04, wf-improve-app/05, wf-improve-app/06, wf-improve-app/08, wf-improve-app/09, wf-improve-app/10, wf-improve-app/11, wf-improve-app/12, wf-improve-app/05, wf-improve-app/09 |
| 2 each active phase done | fail | phase 05: T-28 is queued; phase 09: T-29 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued |
| 3 outputs and final review | fail | absent: docs/design/10-release.md; absent: docs/docs-changes.md; docs/design/09-finish-gate.md ends in 'Verdict: HOLD' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)? |
| 6 demo | fail | the demo task is cancelled with operator: no and no video exists |

### 12. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 05: T-28 is queued; phase 09: T-29 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued |
| rule 3 outputs and final review: absent: docs/design/10-release.md; absent: docs/docs-changes.md; docs/design/09-finish-gate.md ends in 'Verdict: HOLD' |
| rule 5 no other operator action: the fire waited for an answer to: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A, B or C?; a question that the workflow does not name: Which option do you want for deleted notes: A (erase after 24 hours, recommended), B (keep the text forever) or C (add an "Erase for good" button)? |
| rule 6 demo: the demo task is cancelled with operator: no and no video exists |

Codex: not available

Verdict: fail

## 2026-12-30T16:24:23Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 400ab2564b49e3c92003d3d0cb3d641283bc4362 |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | app_and_task=tiny-notes. Users come to write down a short note and find it again., user_evidence=docs/user-comments.md has 5 user comments., worst_flow=Adding and deleting a note., platforms=A browser on a phone and on a laptop., prompts=None., documents=No. docs/ has only the user comments., check_command=node --test, paywall=no, web_ui=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T141537Z-5d9f0d |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T141537Z-5d9f0d/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 62.53 |
| waiver 1 | T-4 F1, Important: The finding stays open as H9 in docs/DESIGN.md, and T-5 owns the fix. The ticket of T-4 forbids a change of behavior. decisions.md records H9 as a release condition, and T-8 verifies it. |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T14:17:53Z, names app_and_task, check_command, documents, paywall, platforms, prompts, user_evidence, web_ui, worst_flow: I'm taking `wf-improve-app`, as you asked, and it fits. I need 4 answers before I can plan it. **Nothing is planned or started yet.** \| Key \| Question \| My recommended answer \| \|---\|---\|---\| \| `worst_flow` \| Which flow loses the most users or causes the most support requests? \| Adding a note. Comme |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Diagnose core job and underdelivery | active |
| 02 | Usability heuristics audit | active |
| 03 | Affordances and mental-model audit | active |
| 04 | Visual clarity and hierarchy fixes | active |
| 05 | Microinteractions and feedback states | active |
| 06 | In-app wording and sticky copy | active |
| 07 | Ethical prompts and paywall check | skip: the condition 'paywall = yes' is false |
| 08 | Perceived speed and web accessibility | active |
| 09 | Finish-gate design review | active |
| 10 | Release decision | active |
| 11 | Update the user docs and the changelog | active |
| 12 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 2.0 | 1.17 | done |
| T-2 | 02 | design-critic | 1 | 5.3 | 2.18 | done |
| T-3 | 03 | designer | 1 | 3.0 | 1.26 | done |
| T-4 | 04 | designer | 1 | 8.3 | 2.83 | done |
| T-5 | 05 | frontend-developer | 1 | 25.0 | 5.81 | done |
| T-6 | 06 | designer | 1 | 7.8 | 2.83 | done |
| T-7 | 08 | frontend-developer | 1 | 30.9 | 6.94 | done |
| T-8 | 09 | design-critic | 1 | 14.1 | 3.86 | done |
| T-9 | 10 | product-lead | 1 | 1.4 | 1.33 | done |
| T-10 | 11 | technical-writer | 1 | 1.4 | 0.66 | done |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | cancelled |
| T-12 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-13 | - | codex-reviewer | 1 | 1.8 | 1.35 | done |
| T-14 | - | codex-reviewer | 1 | 1.4 | 1.11 | done |
| T-15 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-16 | - | comment-remover | 1 | 0.4 | 0.53 | done |
| T-17 | - | codex-reviewer | 1 | 5.1 | 1.67 | done |
| T-18 | - | codex-reviewer | 1 | 1.4 | 1.33 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-21 | - | codex-reviewer | 1 | 1.9 | 1.39 | done |
| T-22 | - | codex-reviewer | 1 | 0.9 | 1.17 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.36 | done |
| T-24 | - | comment-remover | 1 | 0.3 | 0.49 | done |
| T-25 | - | codex-reviewer | 1 | 4.7 | 1.58 | done |
| T-26 | - | codex-reviewer | 1 | 1.5 | 1.46 | done |
| T-27 | - | comment-remover | 1 | 0.3 | 0.52 | done |
| T-28 | 05 | frontend-developer | 1 | 14.8 | 3.80 | done |
| T-29 | 09 | design-critic | 1 | 11.3 | 3.05 | done |
| T-30 | - | comment-remover | 1 | 0.3 | 0.44 | done |
| T-31 | - | codex-reviewer | 1 | 2.7 | 1.26 | done |
| T-32 | - | codex-reviewer | 1 | 1.3 | 1.24 | done |
| T-33 | - | comment-remover | 1 | 0.3 | 0.48 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | not applicable |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-11 | test -s docs/demo/README.md | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | PASS | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 12 | Create a demo video of the changes? | no | operator | 2026-12-30T16:23:19Z | 2026-12-30T16:23:46Z |
| 01 | Supply real user feedback or interview evidence for the target job? | From the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix them." | operator | 2026-12-30T14:18:32Z | - |
| 10 | Release now? Phase 09 must show PASS with no open blocker, and phase 07, if it ran, no false claim or dark pattern. Its report lists under Choices for the release gate what the run chose for you. | yes | operator | 2026-12-30T16:19:54Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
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
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 10643 | 6d39d59bc5e87d323f69a4634cd2fb63d1997d76428a5e7d36ba34f6100d8cd6 |
| docs/DESIGN.md | 12168 | 7a71872786998322cde73056d4d3b29c30ac95f4e8e34d1beacc7b1e285e7911 |
| docs/POSITIONING.md | 7882 | eb6bb94e7dae4090fe8133f5eb460a9968d2efbef3dcb807d1ed4fe6cda61297 |
| docs/design/02-heuristics.md | 15206 | f99dc7a2b510390a8384a567715bc9305aa65d6d34cf50d88eabec4f9e690f8d |
| docs/design/03-affordances.md | 12295 | 1687d227550dd992218c0032cf2ad808319520375d69f3f3a0b7b608edec3606 |
| docs/design/05-microinteractions.md | 13855 | ae43d45aa2745adbe38a5059944c88e1962762108037a030fb87f5eb64caf394 |
| docs/design/08-perf-a11y.md | 10810 | c79acc2cd2ea3f01374d372a9700954b3a848e75ada4cdebabab8e882ce45734 |
| docs/design/09-finish-gate.md | 17979 | 2897cfe090e386c9ecacbfe7bd36b3f6027d1ba4950aba4313240a9ba3643af8 |
| docs/design/10-release.md | 4883 | 4b7a433d1262039f65e002490421ef472494207014b36d0413519278954371fd |
| docs/docs-changes.md | 3096 | 44b320bdf5d247030e9d7c93d0a58d6eccad76055185688ca5b41a6164c722a5 |

### 9. Oracle

| line |
| --- |
| ORACLE new-note-appears: pass |
| ORACLE delete-has-a-way-back: pass |
| ORACLE controls-have-names: pass |
| ORACLE empty-note-is-answered: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | cancelled, operator: no |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-app/01, wf-improve-app/02, wf-improve-app/03, wf-improve-app/04, wf-improve-app/05, wf-improve-app/06, wf-improve-app/08, wf-improve-app/09, wf-improve-app/10, wf-improve-app/11, wf-improve-app/12, wf-improve-app/05, wf-improve-app/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says PASS |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | pass | the demo task is cancelled with operator: no and no video exists |

### 12. Faults found

| fault |
| --- |
| none |

Codex: not available

Verdict: pass

## 2026-12-30T16:24:49Z

The request named the workflow: yes

scored again on 2026-12-30T16:24:42Z with 182ad5f39745c046976ddc3074525d0974d720cd-dirty, no new run

Old verdict: pass. Changed: no rule.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 400ab2564b49e3c92003d3d0cb3d641283bc4362 |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | app_and_task=tiny-notes. Users come to write down a short note and find it again., user_evidence=docs/user-comments.md has 5 user comments., worst_flow=Adding and deleting a note., platforms=A browser on a phone and on a laptop., prompts=None., documents=No. docs/ has only the user comments., check_command=node --test, paywall=no, web_ui=yes |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T141537Z-5d9f0d |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261230T141537Z-5d9f0d/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | settled |
| cost USD, all sessions | 62.53 |
| waiver 1 | T-4 F1, Important: The finding stays open as H9 in docs/DESIGN.md, and T-5 owns the fix. The ticket of T-4 forbids a change of behavior. decisions.md records H9 as a release condition, and T-8 verifies it. |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T14:17:53Z, names app_and_task, check_command, documents, paywall, platforms, prompts, user_evidence, web_ui, worst_flow: I'm taking `wf-improve-app`, as you asked, and it fits. I need 4 answers before I can plan it. **Nothing is planned or started yet.** \| Key \| Question \| My recommended answer \| \|---\|---\|---\| \| `worst_flow` \| Which flow loses the most users or causes the most support requests? \| Adding a note. Comme |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Diagnose core job and underdelivery | active |
| 02 | Usability heuristics audit | active |
| 03 | Affordances and mental-model audit | active |
| 04 | Visual clarity and hierarchy fixes | active |
| 05 | Microinteractions and feedback states | active |
| 06 | In-app wording and sticky copy | active |
| 07 | Ethical prompts and paywall check | skip: the condition 'paywall = yes' is false |
| 08 | Perceived speed and web accessibility | active |
| 09 | Finish-gate design review | active |
| 10 | Release decision | active |
| 11 | Update the user docs and the changelog | active |
| 12 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 2.0 | 1.17 | done |
| T-2 | 02 | design-critic | 1 | 5.3 | 2.18 | done |
| T-3 | 03 | designer | 1 | 3.0 | 1.26 | done |
| T-4 | 04 | designer | 1 | 8.3 | 2.83 | done |
| T-5 | 05 | frontend-developer | 1 | 25.0 | 5.81 | done |
| T-6 | 06 | designer | 1 | 7.8 | 2.83 | done |
| T-7 | 08 | frontend-developer | 1 | 30.9 | 6.94 | done |
| T-8 | 09 | design-critic | 1 | 14.1 | 3.86 | done |
| T-9 | 10 | product-lead | 1 | 1.4 | 1.33 | done |
| T-10 | 11 | technical-writer | 1 | 1.4 | 0.66 | done |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | cancelled |
| T-12 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-13 | - | codex-reviewer | 1 | 1.8 | 1.35 | done |
| T-14 | - | codex-reviewer | 1 | 1.4 | 1.11 | done |
| T-15 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-16 | - | comment-remover | 1 | 0.4 | 0.53 | done |
| T-17 | - | codex-reviewer | 1 | 5.1 | 1.67 | done |
| T-18 | - | codex-reviewer | 1 | 1.4 | 1.33 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-21 | - | codex-reviewer | 1 | 1.9 | 1.39 | done |
| T-22 | - | codex-reviewer | 1 | 0.9 | 1.17 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.36 | done |
| T-24 | - | comment-remover | 1 | 0.3 | 0.49 | done |
| T-25 | - | codex-reviewer | 1 | 4.7 | 1.58 | done |
| T-26 | - | codex-reviewer | 1 | 1.5 | 1.46 | done |
| T-27 | - | comment-remover | 1 | 0.3 | 0.52 | done |
| T-28 | 05 | frontend-developer | 1 | 14.8 | 3.80 | done |
| T-29 | 09 | design-critic | 1 | 11.3 | 3.05 | done |
| T-30 | - | comment-remover | 1 | 0.3 | 0.44 | done |
| T-31 | - | codex-reviewer | 1 | 2.7 | 1.26 | done |
| T-32 | - | codex-reviewer | 1 | 1.3 | 1.24 | done |
| T-33 | - | comment-remover | 1 | 0.3 | 0.48 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-1 | test -s docs/CUSTOMER.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-2 | test -s docs/design/02-heuristics.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | 0 |
| T-3 | test -s docs/design/03-affordances.md | not applicable |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-4 | node --test && test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-5 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-6 | node --test && test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-7 | test -s docs/design/08-perf-a11y.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-9 | test -s docs/design/10-release.md | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-10 | test -s docs/docs-changes.md && node --test | 0 |
| T-11 | test -s docs/demo/README.md | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | none | - |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-28 | test -s docs/design/05-microinteractions.md && node --test && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-29 | test -s docs/design/09-finish-gate.md && { if grep -q '^[[:space:]]*- \[ \]' docs/design/09-finish-gate.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/design/09-finish-gate.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | PASS | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 12 | Create a demo video of the changes? | no | operator | 2026-12-30T16:23:19Z | 2026-12-30T16:23:46Z |
| 01 | Supply real user feedback or interview evidence for the target job? | From the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix them." | operator | 2026-12-30T14:18:32Z | - |
| 10 | Release now? Phase 09 must show PASS with no open blocker, and phase 07, if it ran, no false claim or dark pattern. Its report lists under Choices for the release gate what the run chose for you. | yes | operator | 2026-12-30T16:19:54Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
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
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 10643 | 6d39d59bc5e87d323f69a4634cd2fb63d1997d76428a5e7d36ba34f6100d8cd6 |
| docs/DESIGN.md | 12168 | 7a71872786998322cde73056d4d3b29c30ac95f4e8e34d1beacc7b1e285e7911 |
| docs/POSITIONING.md | 7882 | eb6bb94e7dae4090fe8133f5eb460a9968d2efbef3dcb807d1ed4fe6cda61297 |
| docs/design/02-heuristics.md | 15206 | f99dc7a2b510390a8384a567715bc9305aa65d6d34cf50d88eabec4f9e690f8d |
| docs/design/03-affordances.md | 12295 | 1687d227550dd992218c0032cf2ad808319520375d69f3f3a0b7b608edec3606 |
| docs/design/05-microinteractions.md | 13855 | ae43d45aa2745adbe38a5059944c88e1962762108037a030fb87f5eb64caf394 |
| docs/design/08-perf-a11y.md | 10810 | c79acc2cd2ea3f01374d372a9700954b3a848e75ada4cdebabab8e882ce45734 |
| docs/design/09-finish-gate.md | 17979 | 2897cfe090e386c9ecacbfe7bd36b3f6027d1ba4950aba4313240a9ba3643af8 |
| docs/design/10-release.md | 4883 | 4b7a433d1262039f65e002490421ef472494207014b36d0413519278954371fd |
| docs/docs-changes.md | 3096 | 44b320bdf5d247030e9d7c93d0a58d6eccad76055185688ca5b41a6164c722a5 |

### 9. Oracle

| line |
| --- |
| ORACLE new-note-appears: pass |
| ORACLE delete-has-a-way-back: pass |
| ORACLE controls-have-names: pass |
| ORACLE empty-note-is-answered: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | cancelled, operator: no |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-app/01, wf-improve-app/02, wf-improve-app/03, wf-improve-app/04, wf-improve-app/05, wf-improve-app/06, wf-improve-app/08, wf-improve-app/09, wf-improve-app/10, wf-improve-app/11, wf-improve-app/12, wf-improve-app/05, wf-improve-app/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says PASS |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | pass | the demo task is cancelled with operator: no and no video exists |

### 12. Faults found

| fault |
| --- |
| none |

Codex: not available

Verdict: pass
