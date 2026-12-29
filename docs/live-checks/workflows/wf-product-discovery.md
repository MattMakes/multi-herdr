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
