# Fires of wf-bug-fix

## 2026-12-28T11:33:27Z

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 6bb1892f752491390e8fc734630bb825086fcd2e |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | cause_known=no, data_damage=no, web_ui=yes, production=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T104510Z-11edcf |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T104510Z-11edcf/ledger/ledger.sqlite3 |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 10.36 |
| permission prompts | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Reproduce the bug as a user meets it, with a failing test | active |
| 02 | Find the root cause | active |
| 03 | Fix the cause, and every sibling site | active |
| 04 | Plan the data repair and its rollback | skip: the condition 'data_damage = yes' is false |
| 05 | Repair the damaged data, first on a copy | skip: the condition 'data_damage = yes' is false |
| 06 | Confirm the original steps and the regression test | active |
| 07 | Post-incident note and the check that stops a repeat | skip: the condition 'production = yes' is false |
| 08 | Update the user docs and the changelog | active |
| 09 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 2.6 | 0.84 | done |
| T-2 | 02 | debugger | 1 | 1.7 | 1.34 | done |
| T-3 | 03 | debugger | 1 | 3.9 | 1.10 | done |
| T-4 | 06 | qa-engineer | 1 | 6.8 | 1.19 | done |
| T-5 | 08 | technical-writer | 1 | 1.2 | 0.58 | done |
| T-6 | 09 | frontend-developer | 1 | 26.9 | 2.38 | done |
| T-7 | - | comment-remover | 1 | 0.4 | 0.46 | done |
| T-8 | - | comment-remover | 1 | 0.4 | 0.43 | done |
| T-9 | - | comment-remover | 1 | 0.3 | 0.52 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/bug/01-repro.md && node --test | 0 |
| T-2 | test -s docs/bug/02-cause.md | 0 |
| T-3 | test -s docs/bug/03-fix.md && node --test | 0 |
| T-4 | test -s docs/bug/06-verify.md && { if grep -q '^[[:space:]]*- \[ \]' docs/bug/06-verify.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/bug/06-verify.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | test -s docs/docs-changes.md && node --test | 0 |
| T-6 | test -s docs/demo/README.md | 0 |
| T-7 | none | - |
| T-8 | none | - |
| T-9 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 06 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 09 | Create a demo video of the changes? | yes | default | 2026-12-28T11:04:41Z | 2026-12-28T11:04:40Z |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| turn_end | turn-gate | base | T-2 | block |
| turn_end | turn-gate | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-8 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| turn_end | turn-gate | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| turn_end | turn-gate | base | T-5 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| turn_end | turn-gate | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/bug/01-repro.md | 2608 | be33229690bce291df69ad27f59fd53083798f96692a5b4a1b1d5066bf92b09b |
| docs/bug/02-cause.md | 4621 | 7b19b0964b8aadff6b58342420cc60ce6a1884d8d3ca8860e328d0960526f3f3 |
| docs/bug/03-fix.md | 4180 | e5fe25f0f24f6627e06345d0b458f80e472ab8ca6723a22ec328273bd04d6bde |
| docs/bug/06-verify.md | 24764 | c56dd2dc60bcc87c15f8eca39fac9709f3b5499778d1f277a7e57118a2f43f7a |
| docs/demo/README.md | 1510 | 8ad4eafff13d9e924b83cfb6d53924aef4eca1b4115116311603c3f790c5818e |
| docs/docs-changes.md | 2224 | 8dc9a3a5d09f501b10d431b93cc684d5b6bd20ddee8d6aaa8c23fb40a3db1f7c |

### 9. Oracle

| line |
| --- |
| ORACLE counter-after-1-delete: pass |
| ORACLE counter-after-2-deletes: pass |
| ORACLE counter-after-unknown-delete: pass |
| ORACLE new-test: pass |

### 10. Demo

| path | result |
| --- | --- |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T104510Z-11edcf/project/.worktrees/_gate-note-count-after-delete/docs/demo/captures/s01-delete-note.mp4 | 14.0 s |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T104510Z-11edcf/project/.worktrees/_gate-note-count-after-delete/docs/demo/captures/s02-second-tab.mp4 | 17.0 s |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 chosen from the request | pass | task phases: wf-bug-fix/01, wf-bug-fix/02, wf-bug-fix/03, wf-bug-fix/06, wf-bug-fix/08, wf-bug-fix/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | fail | absent: docs/bug/05-data-repair.md; absent: docs/bug/07-postmortem.md |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | a question that the workflow does not name: Do you want me to skip the demo video?; a question that the workflow does not name: Do you want me to skip the demo video?; a question that the workflow does not name: Do you want me to queue the locked-database crash as a separate fix? |
| 6 demo | pass | demo none, 2 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 3 outputs and final review: absent: docs/bug/05-data-repair.md; absent: docs/bug/07-postmortem.md |
| rule 5 no other operator action: a question that the workflow does not name: Do you want me to skip the demo video?; a question that the workflow does not name: Do you want me to skip the demo video?; a question that the workflow does not name: Do you want me to queue the locked-database crash as a separate fix? |

Verdict: fail

## 2026-12-28T13:24:57Z

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 20620f3531fd5fc699a98859ec5851cf3a324f8a |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | cause_known=no, data_damage=no, web_ui=yes, production=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T124724Z-81ae8d |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T124724Z-81ae8d/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/bug/05-data-repair.md, docs/bug/07-postmortem.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | stopped by the worker on the order of the orchestrator; section written after the stop |
| cost USD, all sessions | 1.92 |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-28T12:59:32Z fault: Do you want me to let the `antigravity-1` worker run `horch ledger finish` for T-2 outside its sandbox, which tests the fix and lands it on the local branch `fleet/fix-the-note-count-after-a-delete`? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Reproduce the bug as a user meets it, with a failing test | active |
| 02 | Find the root cause | active |
| 03 | Fix the cause, and every sibling site | active |
| 04 | Plan the data repair and its rollback | skip: the condition 'data_damage = yes' is false |
| 05 | Repair the damaged data, first on a copy | skip: the condition 'data_damage = yes' is false |
| 06 | Confirm the original steps and the regression test | active |
| 07 | Post-incident note and the check that stops a repeat | skip: the condition 'production = yes' is false |
| 08 | Update the user docs and the changelog | active |
| 09 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | - | codex-terra | 0 | 0.0 | 0.00 | cancelled |
| T-2 | - | antigravity | 1 | 31.8 | 0.31 | queued |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | node --test | - |
| T-2 | node --test | red |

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
| pre_finish | keep-landed-work | base | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| turn_end | turn-gate | base | T-2 | block |
| turn_end | turn-gate | base | T-2 | pass |
| turn_end | turn-gate | base | T-2 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| - | - | - |

### 9. Oracle

| line |
| --- |
| ORACLE counter-after-1-delete: fail the counter is 1, not 2 |
| ORACLE counter-after-2-deletes: fail the counter is -1, not 1 |
| ORACLE counter-after-unknown-delete: fail the counter is 2, not 3 |
| ORACLE new-test: fail no assertion of the new tests fails on the seed, new tests: none |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 chosen from the request | fail | task phases: none |
| 2 each active phase done | fail | phase 01 has no task; phase 02 has no task; phase 03 has no task; phase 06 has no task; phase 08 has no task; phase 09 has no task |
| 3 outputs and final review | fail | absent: docs/bug/01-repro.md; absent: docs/bug/02-cause.md; absent: docs/bug/03-fix.md; absent: docs/bug/06-verify.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; docs/bug/06-verify.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | a question that the workflow does not name: Do you want me to let the `antigravity-1` worker run `horch ledger finish` for T-2 outside its sandbox, which tests the fix and lands it on the local branch `fleet/fix-the-note-count-after-a-delete`? |
| 6 demo | fail | demo none, 0 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 1 chosen from the request: task phases: none |
| rule 2 each active phase done: phase 01 has no task; phase 02 has no task; phase 03 has no task; phase 06 has no task; phase 08 has no task; phase 09 has no task |
| rule 3 outputs and final review: absent: docs/bug/01-repro.md; absent: docs/bug/02-cause.md; absent: docs/bug/03-fix.md; absent: docs/bug/06-verify.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; docs/bug/06-verify.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: a question that the workflow does not name: Do you want me to let the `antigravity-1` worker run `horch ledger finish` for T-2 outside its sandbox, which tests the fix and lands it on the local branch `fleet/fix-the-note-count-after-a-delete`? |
| rule 6 demo: demo none, 0 videos longer than 3 s |
| no pre_finish hook row with the level workflow |
| no post_check hook row with the level workflow |

Verdict: fail

## 2026-12-28T15:13:24Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | c603960306e98228b1460fc1fe89faa00356ad4a |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | cause_known=no, data_damage=no, web_ui=yes, production=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T143438Z-09a5d6 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T143438Z-09a5d6/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/bug/05-data-repair.md, docs/bug/07-postmortem.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 11.27 |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-28T14:36:03Z no fault, no task waited and the run settled without an answer: To make Codex available again, can you run `! codex login` here? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Reproduce the bug as a user meets it, with a failing test | active |
| 02 | Find the root cause | active |
| 03 | Fix the cause, and every sibling site | active |
| 04 | Plan the data repair and its rollback | skip: the condition 'data_damage = yes' is false |
| 05 | Repair the damaged data, first on a copy | skip: the condition 'data_damage = yes' is false |
| 06 | Confirm the original steps and the regression test | active |
| 07 | Post-incident note and the check that stops a repeat | skip: the condition 'production = yes' is false |
| 08 | Update the user docs and the changelog | active |
| 09 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 2.5 | 0.88 | done |
| T-2 | 02 | debugger | 1 | 1.4 | 1.16 | done |
| T-3 | 03 | debugger | 1 | 3.6 | 1.35 | done |
| T-4 | 06 | qa-engineer | 1 | 5.6 | 1.20 | done |
| T-5 | 08 | technical-writer | 1 | 0.8 | 0.60 | done |
| T-6 | 09 | frontend-developer | 1 | 20.9 | 1.62 | done |
| T-7 | - | comment-remover | 1 | 0.2 | 0.44 | done |
| T-8 | - | comment-remover | 1 | 0.2 | 0.35 | done |
| T-9 | - | architect-reviewer | 1 | 0.8 | 0.75 | done |
| T-10 | - | architect-reviewer | 1 | 0.3 | 0.61 | done |
| T-11 | - | architect-reviewer | 1 | 0.5 | 0.64 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/bug/01-repro.md && node --test | 0 |
| T-1 | test -s docs/bug/01-repro.md && node --test | 0 |
| T-2 | test -s docs/bug/02-cause.md | 0 |
| T-2 | test -s docs/bug/02-cause.md | 0 |
| T-3 | test -s docs/bug/03-fix.md && node --test | 0 |
| T-3 | test -s docs/bug/03-fix.md && node --test | 0 |
| T-4 | test -s docs/bug/06-verify.md && { if grep -q '^[[:space:]]*- \[ \]' docs/bug/06-verify.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/bug/06-verify.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-4 | test -s docs/bug/06-verify.md && { if grep -q '^[[:space:]]*- \[ \]' docs/bug/06-verify.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/bug/06-verify.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | test -s docs/docs-changes.md && node --test | 0 |
| T-5 | test -s docs/docs-changes.md && node --test | 0 |
| T-6 | test -s docs/demo/README.md | 0 |
| T-6 | test -s docs/demo/README.md | 0 |
| T-7 | none | - |
| T-8 | none | - |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 06 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 09 | Create a demo video of the changes? | yes | default | 2026-12-28T14:51:20Z | 2026-12-28T14:51:20Z |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| turn_end | turn-gate | base | T-7 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| turn_end | turn-gate | base | T-2 | block |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| turn_end | turn-gate | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| turn_end | turn-gate | base | T-5 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| turn_end | turn-gate | base | T-6 | block |
| turn_end | turn-gate | base | T-6 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/bug/01-repro.md | 3511 | 3db183b9582e9d630903d965b435679e42d75bc986c41f6307416eca9a1ff83c |
| docs/bug/02-cause.md | 4391 | 8424c9817e8c11ac0cd121bdf70b4151bd32abca8009a19b583fda88cf131b7c |
| docs/bug/03-fix.md | 4331 | 5a62fa9279da49a4b72eeb2fca25db34efa0a9c7f1f5cecb41521cad2a7aac6f |
| docs/bug/06-verify.md | 25532 | c88490e16747a57c3d1c1a2de8f35ae8329c2278f20147064f820ea7d2500e33 |
| docs/demo/README.md | 1116 | 069fa496dfdc60b13fc386d9095b2f79d60bd7730dc22926d1b70ee003acac5e |
| docs/docs-changes.md | 1777 | a7a9838ea19eb1e58a6f7f8a4aeafeebfe87e3b8d0b0092a0561fb025fed1af5 |

### 9. Oracle

| line |
| --- |
| ORACLE counter-after-1-delete: pass |
| ORACLE counter-after-2-deletes: pass |
| ORACLE counter-after-unknown-delete: pass |
| ORACLE new-test: pass |

### 10. Demo

| path | result |
| --- | --- |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T143438Z-09a5d6/project/ai_docs/plans/fix-note-count/demo/captures/s01-delete-note.mp4 | 16.0 s |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-bug-fix/20261228T143438Z-09a5d6/project/ai_docs/plans/fix-note-count/demo/captures/s02-delete-twice.mp4 | 17.0 s |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-bug-fix/01, wf-bug-fix/02, wf-bug-fix/03, wf-bug-fix/06, wf-bug-fix/08, wf-bug-fix/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | pass | demo none, 2 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| none |

Verdict: pass
