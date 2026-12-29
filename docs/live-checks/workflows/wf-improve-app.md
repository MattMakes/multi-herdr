# Fires of wf-improve-app

## 2026-12-29T05:54:34Z

Reason: stopped by hand

Run folder with the raw logs: /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261229T013522Z-13211c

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
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261229T060210Z-eab341 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261229T060210Z-eab341/ledger/ledger.sqlite3 |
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
