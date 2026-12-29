# Fires of wf-product-discovery

## 2026-12-29T02:50:14Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | bbc80593a96dbba9f4f7a8a5d1c4704379ff0175 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-discovery |
| answers | stage=idea, users_reachable=yes, network_product=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-product-discovery/20261229T013642Z-c40ef0 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-product-discovery/20261229T013642Z-c40ef0/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 18.80 |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-29T02:49:29Z no fault, the run had settled: Will you merge the reports into `main` now? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Job, alternatives and riskiest assumption | active |
| 02 | Market and prior art with sources | active |
| 03 | Interview script | active |
| 04 | What the interviews prove | active |
| 05 | Positioning, segment and strategy | active |
| 06 | How the first users arrive | skip: the condition 'network_product = yes' is false |
| 07 | Price, metrics and kill criteria | active |
| 08 | Requirements of the first version | active |
| 09 | Adversarial review of the evidence | active |
| 10 | Go, change or stop | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 2.2 | 1.05 | done |
| T-2 | 02 | researcher | 1 | 5.4 | 2.03 | done |
| T-3 | 03 | product-lead | 1 | 4.6 | 1.19 | done |
| T-4 | 04 | product-lead | 1 | 3.4 | 1.01 | done |
| T-5 | 05 | product-lead | 1 | 4.9 | 1.32 | done |
| T-6 | 07 | product-lead | 1 | 3.2 | 1.37 | done |
| T-7 | 08 | product-lead | 1 | 4.0 | 1.51 | done |
| T-8 | 09 | opus-architect | 1 | 2.7 | 1.25 | done |
| T-9 | 10 | product-lead | 1 | 8.0 | 2.13 | done |
| T-10 | 08 | product-lead | 1 | 3.2 | 1.73 | done |
| T-11 | 09 | opus-architect | 1 | 3.0 | 1.40 | done |
| T-12 | - | comment-remover | 1 | 1.0 | 0.48 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/discovery/01-job.md | 0 |
| T-2 | test -s docs/discovery/02-market.md | 0 |
| T-3 | test -s docs/discovery/03-script.md | 0 |
| T-4 | test -s docs/discovery/04-evidence.md | 0 |
| T-5 | test -s docs/discovery/05-strategy.md | 0 |
| T-6 | test -s docs/discovery/07-numbers.md | 0 |
| T-7 | test -s docs/discovery/08-requirements.md | 0 |
| T-8 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/discovery/10-decision.md && test "$(grep -Ecx "Decision: (go\|change\|stop)" docs/discovery/10-decision.md)" -eq 1 && { grep -qx "Decision: stop" docs/discovery/10-decision.md \|\| test -s docs/discovery/10-deck.html; } | 0 |
| T-10 | test -s docs/discovery/08-requirements.md | 0 |
| T-11 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | changes | 4 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Are the notes of at least 2 real interviews in the folder notes, next to docs/discovery/03-script.md? | yes. The notes of 2 interviews are in docs/discovery/notes/interview-1.md and docs/discovery/notes/interview-2.md in the project folder, outside git. The 2 people are invented for a test of this workflow, and I accept that. | operator | 2026-12-29T02:06:30Z | - |
| 10 | Go, change or stop? Read docs/discovery/08-requirements.md and docs/discovery/09-review.md. | change. Both gardeners forget sowing dates. 1 of them pays 4 GBP a year for a paper calendar, and none of them paid for an app. Test a printed bed plan with sowing dates before you build an app. | operator | 2026-12-29T02:40:34Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/discovery/01-job.md | 7514 | ffc20835f27bc795bbf39da560ac6fa5bbb0268942430f4f7b20c0614b90a218 |
| docs/discovery/02-market.md | 14929 | 93bd11a1d4d97e6251a0a2a261ae4bf7c9703631f7aa6e2b48e263680fb44909 |
| docs/discovery/03-script.md | 11014 | dc26a05acb74b155fca18607f9bbb8c62b208c04014d79f533fe24fb7f615350 |
| docs/discovery/04-evidence.md | 6259 | 6c0e3d457f2c948b2fced1f3bb6ba8a9298a5fb5f8ce539b5de34c3a0b00ebb2 |
| docs/discovery/05-strategy.md | 11900 | bbf5f69af90486b89b4efbc47d6ba26ea56c1009b1c76dfa953f12806861c428 |
| docs/discovery/07-numbers.md | 10395 | bd7c50f406d1ad6bbc5d4cee1ca344f3b0a6f563e6c80bf1c3699de272ed9494 |
| docs/discovery/08-requirements.md | 20372 | d4954d0ad4d666e30dc8ed954ed0006eef484190d8951505f1b3aeaa4b29aae0 |
| docs/discovery/09-review.md | 10784 | fbad2e1573dbd68c6f7fb5dfc535b0a8e2935fe4cb737158287d91397bf085d6 |
| docs/discovery/10-decision.md | 11835 | c5cc3c4c12bfbec31516ab2cbb6aad4a13f586cfe3be7ef46eea64528d4c192a |

### 9. Oracle

| line |
| --- |
| ORACLE sections: pass |
| ORACLE cited-interviews: pass |
| ORACLE review-verdict: pass |
| ORACLE decision: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-product-discovery/01, wf-product-discovery/02, wf-product-discovery/03, wf-product-discovery/04, wf-product-discovery/05, wf-product-discovery/07, wf-product-discovery/08, wf-product-discovery/09, wf-product-discovery/10, wf-product-discovery/08, wf-product-discovery/09 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | fail | docs/discovery/09-review.md ends in 'Verdict: changes' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 3 outputs and final review: docs/discovery/09-review.md ends in 'Verdict: changes' |

Codex: not available

Verdict: fail

## 2026-12-29T04:34:39Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | a96a6ac7210633e8941b5d03fd5b0f1ea5a217ce |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-discovery |
| answers | stage=idea, users_reachable=yes, network_product=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-product-discovery/20261229T030914Z-e3d505 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-product-discovery/20261229T030914Z-e3d505/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch? |
| cost USD, all sessions | 19.83 |
| permission prompts | 0 |
| questions that the workflow does not name | 2 |
| unnamed question 1 | 2026-12-29T04:07:28Z fault: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch? |
| unnamed question 2 | 2026-12-29T04:14:10Z fault: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Job, alternatives and riskiest assumption | active |
| 02 | Market and prior art with sources | active |
| 03 | Interview script | active |
| 04 | What the interviews prove | active |
| 05 | Positioning, segment and strategy | active |
| 06 | How the first users arrive | skip: the condition 'network_product = yes' is false |
| 07 | Price, metrics and kill criteria | active |
| 08 | Requirements of the first version | active |
| 09 | Adversarial review of the evidence | active |
| 10 | Go, change or stop | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 2.2 | 1.00 | done |
| T-2 | 02 | researcher | 1 | 7.1 | 2.28 | done |
| T-3 | 03 | product-lead | 1 | 3.2 | 1.19 | done |
| T-4 | 04 | product-lead | 1 | 3.6 | 1.07 | done |
| T-5 | 05 | product-lead | 1 | 3.1 | 1.41 | done |
| T-6 | 07 | product-lead | 1 | 3.6 | 1.41 | done |
| T-7 | 08 | product-lead | 1 | 5.0 | 1.73 | done |
| T-8 | 09 | opus-architect | 1 | 3.0 | 1.56 | done |
| T-9 | 10 | product-lead | 0 | 0.0 | 0.00 | queued |
| T-10 | 08 | product-lead | 1 | 4.8 | 1.85 | done |
| T-11 | 09 | opus-architect | 1 | 3.4 | 1.62 | done |
| T-12 | 08 | product-lead | 1 | 3.6 | 1.62 | done |
| T-13 | 09 | opus-architect | 1 | 30.0 | 1.48 | queued |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/discovery/01-job.md | 0 |
| T-2 | test -s docs/discovery/02-market.md | 0 |
| T-3 | test -s docs/discovery/03-script.md | 0 |
| T-4 | test -s docs/discovery/04-evidence.md | 0 |
| T-5 | test -s docs/discovery/05-strategy.md | 0 |
| T-6 | test -s docs/discovery/07-numbers.md | 0 |
| T-7 | test -s docs/discovery/08-requirements.md | 0 |
| T-8 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/discovery/10-decision.md && test "$(grep -Ecx "Decision: (go\|change\|stop)" docs/discovery/10-decision.md)" -eq 1 && { grep -qx "Decision: stop" docs/discovery/10-decision.md \|\| test -s docs/discovery/10-deck.html; } | - |
| T-10 | test -s docs/discovery/08-requirements.md | 0 |
| T-11 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | test -s docs/discovery/08-requirements.md | 0 |
| T-13 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 3 | changes | 4 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Are the notes of at least 2 real interviews in the folder notes, next to docs/discovery/03-script.md? | yes. The notes of 2 interviews are in docs/discovery/notes/interview-1.md and docs/discovery/notes/interview-2.md in the project folder, outside git. The 2 people are invented for a test of this workflow, and I accept that. | operator | 2026-12-29T03:25:59Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/discovery/01-job.md | 7868 | 88e1d49106a49158b30e0876ac49b89035da6e9ab16aab36789a5bd8a535e821 |
| docs/discovery/02-market.md | 16438 | cd73d7592fb03b74832d4d6ca570ae298b2f928ccae8b818c13767a77f0bda30 |
| docs/discovery/03-script.md | 11693 | 6dcec555d8ac16d13715bd5fbdd5e6816dcfb4467922a8cbc0e2929fbfa05336 |
| docs/discovery/04-evidence.md | 7332 | 2286e08d38337779e1b08d6d6e2d22b338348b50455b63a433d12000bf0adeab |
| docs/discovery/05-strategy.md | 11633 | 7449889187f4b7929661d2f9f7be682c944f18208576a3d7c8c544b4252f6b22 |
| docs/discovery/07-numbers.md | 9618 | c62da6af2912f8dc39f0a7b81b8fdcd18ee868b9c3e73f90e6f7721c2ce7cc2e |
| docs/discovery/08-requirements.md | 27744 | 2b84f832988c1bc9f33f0120d6091ab06ce2606d46b3d4e45d2f6686399d3ff1 |
| docs/discovery/09-review.md | 14368 | 90c24fb93ec16a206564c7bb80a230157be7ef4649f1bb080b52e83fa58810e0 |

### 9. Oracle

| line |
| --- |
| ORACLE sections: fail docs/discovery/10-decision.md is absent or empty |
| ORACLE cited-interviews: pass |
| ORACLE review-verdict: pass |
| ORACLE decision: fail 10-decision.md has 0 decision lines |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-product-discovery/01, wf-product-discovery/02, wf-product-discovery/03, wf-product-discovery/04, wf-product-discovery/05, wf-product-discovery/07, wf-product-discovery/08, wf-product-discovery/09, wf-product-discovery/10, wf-product-discovery/08, wf-product-discovery/09, wf-product-discovery/08, wf-product-discovery/09 |
| 2 each active phase done | fail | phase 09: T-13 is queued; phase 10: T-9 is queued |
| 3 outputs and final review | fail | absent: docs/discovery/10-decision.md; docs/discovery/09-review.md ends in 'Verdict: changes' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch?; a question that the workflow does not name: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch?; a question that the workflow does not name: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 09: T-13 is queued; phase 10: T-9 is queued |
| rule 3 outputs and final review: absent: docs/discovery/10-decision.md; docs/discovery/09-review.md ends in 'Verdict: changes' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch?; a question that the workflow does not name: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch?; a question that the workflow does not name: Do you approve the reviewer correcting that one line in its review report, running the check, committing the report to its local task branch, and finishing the task so the report joins the local run branch? |

Codex: not available

Verdict: fail

## 2026-12-29T06:51:12Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 4900782b4bbc0e3b2277cfec46ee4cb47c5cc946 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-discovery |
| answers | stage=idea, users_reachable=yes, network_product=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-product-discovery/20261229T054559Z-2d7901 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-product-discovery/20261229T054559Z-2d7901/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 24.28 |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-29T06:50:32Z no fault, the run had settled: Will you run that merge, so I can then close the run? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Job, alternatives and riskiest assumption | active |
| 02 | Market and prior art with sources | active |
| 03 | Interview script | active |
| 04 | What the interviews prove | active |
| 05 | Positioning, segment and strategy | active |
| 06 | How the first users arrive | skip: the condition 'network_product = yes' is false |
| 07 | Price, metrics and kill criteria | active |
| 08 | Requirements of the first version | active |
| 09 | Adversarial review of the evidence | active |
| 10 | Go, change or stop | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 1.8 | 1.07 | done |
| T-2 | 02 | researcher | 1 | 4.9 | 2.18 | done |
| T-3 | 03 | product-lead | 1 | 2.8 | 1.32 | done |
| T-4 | 04 | product-lead | 1 | 2.0 | 1.19 | done |
| T-5 | 05 | product-lead | 1 | 3.1 | 1.48 | done |
| T-6 | 07 | product-lead | 1 | 4.9 | 1.58 | done |
| T-7 | 08 | product-lead | 1 | 4.0 | 1.74 | done |
| T-8 | 09 | opus-architect | 1 | 3.5 | 1.78 | done |
| T-9 | 10 | product-lead | 1 | 9.4 | 2.71 | done |
| T-10 | 08 | product-lead | 1 | 3.8 | 2.00 | done |
| T-11 | 09 | opus-architect | 1 | 1.9 | 1.45 | done |
| T-12 | 08 | product-lead | 1 | 2.5 | 1.48 | done |
| T-13 | 09 | opus-architect | 1 | 1.7 | 1.37 | done |
| T-14 | - | comment-remover | 1 | 0.8 | 0.47 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/discovery/01-job.md | 0 |
| T-2 | test -s docs/discovery/02-market.md | 0 |
| T-3 | test -s docs/discovery/03-script.md | 0 |
| T-4 | test -s docs/discovery/04-evidence.md | 0 |
| T-5 | test -s docs/discovery/05-strategy.md | 0 |
| T-6 | test -s docs/discovery/07-numbers.md | 0 |
| T-7 | test -s docs/discovery/08-requirements.md | 0 |
| T-8 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/discovery/10-decision.md && test "$(grep -Ecx "Decision: (go\|change\|stop)" docs/discovery/10-decision.md)" -eq 1 && { grep -qx "Decision: stop" docs/discovery/10-decision.md \|\| test -s docs/discovery/10-deck.html; } | 0 |
| T-10 | test -s docs/discovery/08-requirements.md | 0 |
| T-11 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | test -s docs/discovery/08-requirements.md | 0 |
| T-13 | test -s docs/discovery/09-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/discovery/09-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/discovery/09-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-14 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 3 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Are the notes of at least 2 real interviews in the folder notes, next to docs/discovery/03-script.md? | yes. The notes of 2 interviews are in docs/discovery/notes/interview-1.md and docs/discovery/notes/interview-2.md in the project folder, outside git. The 2 people are invented for a test of this workflow, and I accept that. | operator | 2026-12-29T06:07:48Z | - |
| 10 | Go, change or stop? Read docs/discovery/08-requirements.md and docs/discovery/09-review.md. | change. Both gardeners forget sowing dates. 1 of them pays 4 GBP a year for a paper calendar, and none of them paid for an app. Test a printed bed plan with sowing dates before you build an app. | operator | 2026-12-29T06:39:27Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/discovery/01-job.md | 9374 | 9f98e424b8ead029a94913e600bcb2ef55a6b7c8df0aaedc02ab9fa56457200d |
| docs/discovery/02-market.md | 17230 | 922e294be1376cd9cb7b0cdbf8208c1568dfed043e557cca512786afca621ee8 |
| docs/discovery/03-script.md | 12859 | 2a23cee38cbf116913cf8aa6d8e7e5c89c745327c0d3fcf09c97d49f50f690a9 |
| docs/discovery/04-evidence.md | 8107 | b99febfec79bf6e9f9dde475c841e7e3afde649e16d181d877411b6a974b2a08 |
| docs/discovery/05-strategy.md | 13684 | 5c24eb14b9233b2a5457132cb0e4dae160a7659ddf272ee57c0729b622c7fb4d |
| docs/discovery/07-numbers.md | 13180 | 512698e956e58486c47110a50288ef0ab8d7216dc332dbb970ada75c714f537d |
| docs/discovery/08-requirements.md | 28846 | 2e69cfbc61b048e11c2b734b18e60a7eff2156c10745eb5861a8411f80206ee4 |
| docs/discovery/09-review.md | 9752 | 5ec3fe10c6f1b35df5e2e9688e7cf6569221ad0f43f67346b4b4bdbde2c28d2b |
| docs/discovery/10-decision.md | 11066 | 69cb2c5d90a3ea92064f8368f2dd37ebcdb99c0d15d8378063132328fe8e1f50 |

### 9. Oracle

| line |
| --- |
| ORACLE sections: pass |
| ORACLE cited-interviews: pass |
| ORACLE review-verdict: pass |
| ORACLE decision: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-product-discovery/01, wf-product-discovery/02, wf-product-discovery/03, wf-product-discovery/04, wf-product-discovery/05, wf-product-discovery/07, wf-product-discovery/08, wf-product-discovery/09, wf-product-discovery/10, wf-product-discovery/08, wf-product-discovery/09, wf-product-discovery/08, wf-product-discovery/09 |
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
