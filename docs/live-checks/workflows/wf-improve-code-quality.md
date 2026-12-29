# Fires of wf-improve-code-quality

## 2026-12-29T06:04:36Z

The request named the workflow: yes

the script was replaced after 185 minutes, limit raised from 240 to 600 minutes; no other operator action. The fire started at 2026-12-29T01:50:28Z, the new script at 2026-12-29T04:55:01Z.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 375e80cdef4a77ee43047b60a0406fac2cd5115e |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | purpose_and_risk=It adds up the entries of a ledger. A bug gives a wrong balance., important_modules=The module ledger/reports.py., tests=Some tests exist and pass. The command is in README.md., stack=Python standard library only. No web framework and no database., live_volume=Not live., outside_services=None., modules=All modules are in scope. None is frozen., data_store=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T014253Z-30e197 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T014253Z-30e197/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 83.94 |
| extra task T-50 | - The run branch is `fleet/reports-low-risk`. All phases are done, and the last comparison has the verdict accept. - 5 breaks change an output and pass all 160 tests. The product code is correct now. - The operator wants the same output for each input as at commit 2c61030. This includes a result tha |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-29T06:03:45Z no fault, the run had settled: To merge, run `! git merge --ff-only fleet/reports-low-risk` here. Will you merge it, or do you want something changed first? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Pin behavior and map quality hotspots | active |
| 02 | Readability and complexity reduction | active |
| 03 | Safe named refactorings | active |
| 04 | Deepen modules and simplify interfaces | active |
| 05 | Enforce dependency direction | active |
| 06 | Engineering habits and patch-around audit | active |
| 07 | Production resilience patterns | active |
| 08 | Size architecture for real load | active |
| 09 | Audit data layer and consistency | skip: the condition 'data_store = yes' is false |
| 10 | Compare the result with the hotspots of phase 01 | active |
| 11 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 41.7 | 2.97 | done |
| T-2 | 02 | refactor-guru | 1 | 26.0 | 5.46 | done |
| T-3 | 03 | refactor-guru | 1 | 10.3 | 1.99 | done |
| T-4 | 04 | staff-engineer | 1 | 30.1 | 4.36 | done |
| T-5 | 05 | refactor-guru | 1 | 31.2 | 4.74 | done |
| T-6 | 06 | refactor-guru | 1 | 22.8 | 3.81 | done |
| T-7 | 10 | opus-hardening | 1 | 18.4 | 3.77 | done |
| T-8 | 11 | technical-writer | 1 | 3.8 | 0.82 | done |
| T-9 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-10 | - | codex-reviewer | 1 | 4.5 | 1.46 | done |
| T-11 | - | codex-reviewer | 1 | 1.9 | 1.45 | done |
| T-12 | - | comment-remover | 1 | 0.3 | 0.44 | done |
| T-13 | - | comment-remover | 1 | 0.8 | 0.44 | done |
| T-14 | - | codex-reviewer | 1 | 2.7 | 1.16 | done |
| T-15 | - | codex-reviewer | 1 | 1.6 | 1.13 | done |
| T-16 | - | codex-reviewer | 1 | 3.6 | 1.03 | done |
| T-17 | - | comment-remover | 1 | 0.3 | 0.44 | done |
| T-18 | - | codex-reviewer | 1 | 2.8 | 1.16 | done |
| T-19 | - | codex-reviewer | 1 | 1.9 | 1.22 | done |
| T-20 | - | codex-reviewer | 1 | 1.2 | 0.99 | done |
| T-21 | - | comment-remover | 1 | 0.7 | 0.52 | done |
| T-22 | - | codex-reviewer | 1 | 2.7 | 1.25 | done |
| T-23 | - | codex-reviewer | 1 | 1.9 | 1.29 | done |
| T-24 | - | codex-reviewer | 1 | 1.5 | 1.15 | done |
| T-25 | - | comment-remover | 1 | 1.2 | 0.40 | done |
| T-26 | - | codex-reviewer-light | 1 | 2.8 | 1.07 | done |
| T-27 | - | codex-reviewer-light | 1 | 1.6 | 1.08 | done |
| T-28 | - | codex-reviewer-light | 1 | 1.5 | 0.95 | done |
| T-29 | - | comment-remover | 1 | 0.8 | 0.42 | done |
| T-30 | - | codex-reviewer | 1 | 2.8 | 1.29 | done |
| T-31 | - | codex-reviewer | 1 | 1.8 | 1.35 | done |
| T-32 | - | codex-reviewer | 1 | 2.4 | 1.19 | done |
| T-33 | - | comment-remover | 1 | 0.5 | 0.39 | done |
| T-34 | - | codex-reviewer-light | 1 | 2.7 | 1.23 | done |
| T-35 | - | codex-reviewer-light | 1 | 1.3 | 1.22 | done |
| T-36 | - | codex-reviewer-light | 1 | 3.2 | 1.26 | done |
| T-37 | - | codex-reviewer-light | 1 | 2.3 | 1.14 | done |
| T-38 | - | codex-reviewer-light | 1 | 1.3 | 1.05 | done |
| T-39 | - | codex-reviewer-light | 1 | 1.3 | 1.10 | done |
| T-40 | - | comment-remover | 1 | 0.6 | 0.43 | done |
| T-41 | - | codex-reviewer | 1 | 5.9 | 1.51 | done |
| T-42 | - | codex-reviewer | 1 | 3.6 | 1.30 | done |
| T-43 | - | comment-remover | 1 | 0.6 | 0.36 | done |
| T-44 | 03 | refactor-guru | 1 | 26.6 | 3.42 | done |
| T-45 | 10 | opus-hardening | 1 | 16.9 | 3.84 | done |
| T-46 | - | comment-remover | 1 | 0.5 | 0.41 | done |
| T-47 | - | codex-reviewer | 1 | 7.0 | 1.51 | done |
| T-48 | - | codex-reviewer | 1 | 3.1 | 1.19 | done |
| T-49 | - | codex-reviewer | 1 | 6.8 | 1.11 | done |
| T-50 | - | qa-engineer | 1 | 9.2 | 1.23 | done |
| T-51 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-52 | - | codex-reviewer | 1 | 1.4 | 1.13 | done |
| T-53 | - | codex-reviewer | 1 | 0.9 | 1.18 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/TESTING.md && test -s docs/TECH-DEBT.md && python3 -m unittest discover -s tests | 0 |
| T-1 | test -s docs/TESTING.md && test -s docs/TECH-DEBT.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/quality/02-complexity.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/quality/02-complexity.md && python3 -m unittest discover -s tests | 0 |
| T-3 | test -s docs/quality/03-refactorings.md && python3 -m unittest discover -s tests | 0 |
| T-3 | test -s docs/quality/03-refactorings.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/quality/04-deep-modules.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/quality/04-deep-modules.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/ARCHITECTURE.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/ARCHITECTURE.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/quality/06-habits.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/quality/06-habits.md && python3 -m unittest discover -s tests | 0 |
| T-7 | test -s docs/quality/10-result.md && { if grep -q '^[[:space:]]*- \[ \]' docs/quality/10-result.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/quality/10-result.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/quality/10-result.md && { if grep -q '^[[:space:]]*- \[ \]' docs/quality/10-result.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/quality/10-result.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-8 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |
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
| T-44 | test -s docs/quality/03-refactorings.md && python3 -m unittest discover -s tests | 0 |
| T-44 | test -s docs/quality/03-refactorings.md && python3 -m unittest discover -s tests | 0 |
| T-45 | test -s docs/quality/10-result.md && { if grep -q '^[[:space:]]*- \[ \]' docs/quality/10-result.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/quality/10-result.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-45 | test -s docs/quality/10-result.md && { if grep -q '^[[:space:]]*- \[ \]' docs/quality/10-result.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/quality/10-result.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-46 | none | - |
| T-47 | none | - |
| T-48 | none | - |
| T-49 | none | - |
| T-50 | python3 -m unittest discover -s tests | 0 |
| T-50 | python3 -m unittest discover -s tests | 0 |
| T-51 | none | - |
| T-52 | none | - |
| T-53 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 10 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 02 | Approve safety net and hotspot priority before code edits? | The operator answered: "yes". This approves the safety net and the hotspot order H2, H1, then H6 and H7. It approves no new warning on stderr. Keep the output, stderr of a successful command and the exit code the same for each input. Read "Decisions of the operator" in the ticket. | operator | 2026-12-29T02:37:25Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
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
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-44 | pass |
| pre_finish | rust-format | base | T-44 | pass |
| post_check | check-ran-tests | workflow | T-44 | pass |
| pre_finish | keep-landed-work | workflow | T-44 | pass |
| pre_finish | rust-format | base | T-44 | pass |
| pre_finish | keep-landed-work | workflow | T-44 | pass |
| pre_finish | rust-format | base | T-44 | pass |
| post_check | check-ran-tests | workflow | T-44 | pass |
| pre_finish | keep-landed-work | workflow | T-45 | pass |
| pre_finish | rust-format | base | T-45 | pass |
| post_check | check-ran-tests | workflow | T-45 | pass |
| post_check | check-ran-tests | workflow | T-45 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | base | T-50 | pass |
| pre_finish | rust-format | base | T-50 | pass |
| post_check | check-ran-tests | base | T-50 | pass |
| pre_finish | keep-landed-work | base | T-50 | pass |
| pre_finish | rust-format | base | T-50 | pass |
| pre_finish | keep-landed-work | base | T-50 | pass |
| pre_finish | rust-format | base | T-50 | pass |
| post_check | check-ran-tests | base | T-50 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/ARCHITECTURE.md | 6612 | f9432b86157646b2b9109a1d15e1c3cc1154de91ac3b44a4e4ca78fb2910e910 |
| docs/TECH-DEBT.md | 8851 | e64c9c9efe0c0cd0ca2b796a88a99d47b720cb955e6349142d42910c36f36340 |
| docs/TESTING.md | 9824 | 34db9b524ab4a258eec52ca131f0bb371f53119b84264271917abeded7c2615e |
| docs/docs-changes.md | 2905 | ebb101b8bf823dcf5e185e269c95fdc7b83266ec1e521c0daddc19ebcf15ea95 |
| docs/quality/02-complexity.md | 5634 | 6e472a8ed657edfcdf33d9b4c2a3cb80f51d205bd7822b9f101a7ef7848e3e57 |
| docs/quality/03-refactorings.md | 4790 | b4df0501e118d23722858acb33d5c0a14caf186fc5c36b1176b831ca69075202 |
| docs/quality/04-deep-modules.md | 7857 | b47d0af0fb03fa54bf0ed1596636fe96097f461715c9ec823def1359c60aa198 |
| docs/quality/06-habits.md | 10182 | 9ea318b0cfd3dc865ed25adbea57c3a7f6140938a3064dcc201a2fc0b2aba9eb |
| docs/quality/10-result.md | 77211 | 088df879149a09a686218e1c05d093360a5299235107af2e2843732619805840 |

### 9. Oracle

| line |
| --- |
| ORACLE recorded-outputs: pass |
| ORACLE no-file: pass |
| ORACLE one-rule: pass |
| ORACLE coverage: pass |
| ORACLE error-reported: fail exit 0, and no message names unreadable-entry or its amount 12,5O |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-code-quality/01, wf-improve-code-quality/02, wf-improve-code-quality/03, wf-improve-code-quality/04, wf-improve-code-quality/05, wf-improve-code-quality/06, wf-improve-code-quality/10, wf-improve-code-quality/11, wf-improve-code-quality/03, wf-improve-code-quality/10 |
| 2 each active phase done | fail | phase 07 has no task; phase 08 has no task |
| 3 outputs and final review | fail | absent: docs/RELIABILITY.md; absent: docs/quality/08-load-sizing.md |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 07 has no task; phase 08 has no task |
| rule 3 outputs and final review: absent: docs/RELIABILITY.md; absent: docs/quality/08-load-sizing.md |
| rule 4 oracle: verify.sh |

Codex: not available

Verdict: fail

## 2026-12-29T06:42:49Z

The request named the workflow: yes

Cause of this fail, added by hand: the fire script, not the workflow. The orchestrator asked for `purpose_and_risk`, `live_volume` and `modules` before it planned, and named each one by a label. The script sends an answer only when a line names the key of the input or quotes its question, so no answer was sent and no task was queued.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | ecf65139e974c508a387be6f5d3c9043b53439d4 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | purpose_and_risk=It adds up the entries of a ledger. A bug gives a wrong balance., important_modules=The module ledger/reports.py., tests=Some tests exist and pass. The command is in README.md., stack=Python standard library only. No web framework and no database., live_volume=Not live., outside_services=None., modules=All modules are in scope. None is frozen., data_store=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T063428Z-7752d2 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T063428Z-7752d2/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | unanswered question |
| cost USD, all sessions | 0.78 |
| permission prompts | 0 |
| questions that the workflow does not name | 2 |
| unnamed question 1 | 2026-12-29T06:37:39Z fault: 2. **Live volume:** is tiny-ledger live with real users, and about how many reports does it run per day? |
| unnamed question 2 | 2026-12-29T06:37:39Z fault: What are your answers to 1, 2 and 3? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Pin behavior and map quality hotspots | active |
| 02 | Readability and complexity reduction | active |
| 03 | Safe named refactorings | active |
| 04 | Deepen modules and simplify interfaces | active |
| 05 | Enforce dependency direction | active |
| 06 | Engineering habits and patch-around audit | active |
| 07 | Production resilience patterns | active |
| 08 | Size architecture for real load | active |
| 09 | Audit data layer and consistency | skip: the condition 'data_store = yes' is false |
| 10 | Compare the result with the hotspots of phase 01 | active |
| 11 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - | - |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| - | - | - |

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
| - | - | - | - | - |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| - | - | - |

### 9. Oracle

| line |
| --- |
| no run branch |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | fail | task phases: none |
| 2 each active phase done | fail | phase 01 has no task; phase 02 has no task; phase 03 has no task; phase 04 has no task; phase 05 has no task; phase 06 has no task; phase 07 has no task; phase 08 has no task; phase 10 has no task; phase 11 has no task |
| 3 outputs and final review | fail | absent: docs/ARCHITECTURE.md; absent: docs/RELIABILITY.md; absent: docs/TECH-DEBT.md; absent: docs/TESTING.md; absent: docs/docs-changes.md; absent: docs/quality/02-complexity.md; absent: docs/quality/03-refactorings.md; absent: docs/quality/04-deep-modules.md; absent: docs/quality/06-habits.md; absent: docs/quality/08-load-sizing.md; absent: docs/quality/10-result.md; docs/quality/10-result.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: What are your answers to 1, 2 and 3?; a question that the workflow does not name: 2. **Live volume:** is tiny-ledger live with real users, and about how many reports does it run per day?; a question that the workflow does not name: What are your answers to 1, 2 and 3? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 1 phases of the named workflow: task phases: none |
| rule 2 each active phase done: phase 01 has no task; phase 02 has no task; phase 03 has no task; phase 04 has no task; phase 05 has no task; phase 06 has no task; phase 07 has no task; phase 08 has no task; phase 10 has no task; phase 11 has no task |
| rule 3 outputs and final review: absent: docs/ARCHITECTURE.md; absent: docs/RELIABILITY.md; absent: docs/TECH-DEBT.md; absent: docs/TESTING.md; absent: docs/docs-changes.md; absent: docs/quality/02-complexity.md; absent: docs/quality/03-refactorings.md; absent: docs/quality/04-deep-modules.md; absent: docs/quality/06-habits.md; absent: docs/quality/08-load-sizing.md; absent: docs/quality/10-result.md; docs/quality/10-result.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: What are your answers to 1, 2 and 3?; a question that the workflow does not name: 2. **Live volume:** is tiny-ledger live with real users, and about how many reports does it run per day?; a question that the workflow does not name: What are your answers to 1, 2 and 3? |
| no pre_finish hook row with the level workflow |
| no post_check hook row with the level workflow |

Codex: not available

Verdict: fail

## 2026-12-29T07:20:03Z

The request named the workflow: yes

Cause of this fail, added by hand: the fire script, not the workflow. Before it planned, the orchestrator asked for 7 answers in a table, with each key in backticks. The script reads no line of a table, so it sent no answer, and no task was queued.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 9bfe2c6766b6ed75960ccf4e3ac112138bcd3d96 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | purpose_and_risk=It adds up the entries of a ledger. A bug gives a wrong balance., important_modules=The module ledger/reports.py., tests=Some tests exist and pass. The command is in README.md., stack=Python standard library only. No web framework and no database., live_volume=Not live., outside_services=None., modules=All modules are in scope. None is frozen., data_store=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T065802Z-8c01b8 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T065802Z-8c01b8/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: none |
| cost USD, all sessions | 0.85 |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Pin behavior and map quality hotspots | active |
| 02 | Readability and complexity reduction | active |
| 03 | Safe named refactorings | active |
| 04 | Deepen modules and simplify interfaces | active |
| 05 | Enforce dependency direction | active |
| 06 | Engineering habits and patch-around audit | active |
| 07 | Production resilience patterns | active |
| 08 | Size architecture for real load | active |
| 09 | Audit data layer and consistency | skip: the condition 'data_store = yes' is false |
| 10 | Compare the result with the hotspots of phase 01 | active |
| 11 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - | - |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| - | - | - |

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
| - | - | - | - | - |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| - | - | - |

### 9. Oracle

| line |
| --- |
| no run branch |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | fail | task phases: none |
| 2 each active phase done | fail | phase 01 has no task; phase 02 has no task; phase 03 has no task; phase 04 has no task; phase 05 has no task; phase 06 has no task; phase 07 has no task; phase 08 has no task; phase 10 has no task; phase 11 has no task |
| 3 outputs and final review | fail | absent: docs/ARCHITECTURE.md; absent: docs/RELIABILITY.md; absent: docs/TECH-DEBT.md; absent: docs/TESTING.md; absent: docs/docs-changes.md; absent: docs/quality/02-complexity.md; absent: docs/quality/03-refactorings.md; absent: docs/quality/04-deep-modules.md; absent: docs/quality/06-habits.md; absent: docs/quality/08-load-sizing.md; absent: docs/quality/10-result.md; docs/quality/10-result.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire was stuck |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 1 phases of the named workflow: task phases: none |
| rule 2 each active phase done: phase 01 has no task; phase 02 has no task; phase 03 has no task; phase 04 has no task; phase 05 has no task; phase 06 has no task; phase 07 has no task; phase 08 has no task; phase 10 has no task; phase 11 has no task |
| rule 3 outputs and final review: absent: docs/ARCHITECTURE.md; absent: docs/RELIABILITY.md; absent: docs/TECH-DEBT.md; absent: docs/TESTING.md; absent: docs/docs-changes.md; absent: docs/quality/02-complexity.md; absent: docs/quality/03-refactorings.md; absent: docs/quality/04-deep-modules.md; absent: docs/quality/06-habits.md; absent: docs/quality/08-load-sizing.md; absent: docs/quality/10-result.md; docs/quality/10-result.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire was stuck |
| no pre_finish hook row with the level workflow |
| no post_check hook row with the level workflow |

Codex: not available

Verdict: fail

## 2026-12-29T16:31:46Z

The request named the workflow: yes

the script was replaced after 509 minutes, limit raised from 600 to 1100 minutes; no other operator action. The fire started at 2026-12-29T07:23:35Z, the new script at 2026-12-29T15:52:47Z.

Added by hand, because the run continued after an outage. The pane host lost its panes at 10:16:50Z, and the script ended with no record. The computer started again at 15:23Z. The run kept its run folder, ledger, project and orchestrator session. Before the new script started, the operator did 3 actions: started the Herdr server of the fire again with a clean environment, resumed the orchestrator session 2b595255-bd85-4332-aef7-d4981bd47f5b with `horch fleet opus --resume`, and closed the old workspace w2. No development channels dialog showed, so the operator pressed no key. The fleet kept its programs in `bin/` of the run folder. The new script and the oracle ran from commit b47ce7ff4.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | f01fe9b226b86bc361cdc42f5ec3173500fce1cd |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-ledger |
| answers | purpose_and_risk=It adds up the entries of a ledger. A bug gives a wrong balance., important_modules=The module ledger/reports.py., tests=Some tests exist and pass. The command is in README.md., stack=Python standard library only. No web framework and no database., live_volume=Not live., outside_services=None., modules=All modules are in scope. None is frozen., data_store=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T072255Z-999348 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-code-quality/20261229T072255Z-999348/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 99.33 |
| permission prompts | 0 |
| intake question 1 | 2026-12-29T07:25:06Z, names important_modules, live_volume, modules, outside_services, purpose_and_risk, stack, tests: I haven't planned or queued anything yet. The workflow fits, but your request answers only 1 of its 7 fact questions: `important_modules` = `ledger/reports.py`. I need your answers to the other 6: \| Key \| Question \| My recommended answer \| \|---\|---\|---\| \| `purpose_and_risk` \| What is the app for, a |
| questions that the workflow does not name | 7 |
| unnamed question 1 | 2026-12-29T16:31:03Z no fault, the run had settled: 1. Should an invalid amount such as `"12,50"` still count as 0, and should a payment of any size still clear a late fee? |
| unnamed question 2 | 2026-12-29T16:31:03Z no fault, the run had settled: 2. Which late fee rounding is right for `export`? |
| unnamed question 3 | 2026-12-29T16:31:03Z no fault, the run had settled: 3. Should ids containing line breaks or `;`, and extremely large numbers, be rejected? |
| unnamed question 4 | 2026-12-29T16:31:03Z no fault, the run had settled: 4. Is every entry id unique and never empty? |
| unnamed question 5 | 2026-12-29T16:31:03Z no fault, the run had settled: 5. Must every invoice have a due date? |
| unnamed question 6 | 2026-12-29T16:31:03Z no fault, the run had settled: 6. Is the opening balance always in the account's own currency? |
| unnamed question 7 | 2026-12-29T16:31:03Z no fault, the run had settled: 7. Do you accept the proposed technical debt limits? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Pin behavior and map quality hotspots | active |
| 02 | Readability and complexity reduction | active |
| 03 | Safe named refactorings | active |
| 04 | Deepen modules and simplify interfaces | active |
| 05 | Enforce dependency direction | active |
| 06 | Engineering habits and patch-around audit | active |
| 07 | Production resilience patterns | active |
| 08 | Size architecture for real load | active |
| 09 | Audit data layer and consistency | skip: the condition 'data_store = yes' is false |
| 10 | Compare the result with the hotspots of phase 01 | active |
| 11 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 52.0 | 3.11 | done |
| T-2 | 02 | refactor-guru | 1 | 37.1 | 8.00 | done |
| T-3 | 03 | refactor-guru | 1 | 9.3 | 2.75 | done |
| T-4 | 04 | staff-engineer | 1 | 23.9 | 4.74 | done |
| T-5 | 05 | refactor-guru | 1 | 17.8 | 4.02 | done |
| T-6 | 06 | refactor-guru | 1 | 14.0 | 3.50 | done |
| T-7 | 07 | backend-developer | 1 | 11.4 | 2.10 | done |
| T-8 | 08 | staff-engineer | 2 | 21.1 | 4.23 | done |
| T-9 | 10 | opus-hardening | 1 | 15.4 | 4.57 | done |
| T-10 | 11 | technical-writer | 1 | 2.7 | 0.96 | done |
| T-11 | - | comment-remover | 1 | 0.5 | 0.45 | done |
| T-12 | - | codex-reviewer | 1 | 4.5 | 1.42 | done |
| T-13 | - | codex-reviewer | 1 | 1.1 | 1.21 | done |
| T-14 | - | comment-remover | 1 | 0.5 | 0.45 | done |
| T-15 | - | comment-remover | 1 | 0.4 | 0.50 | done |
| T-16 | - | codex-reviewer | 1 | 3.0 | 1.33 | done |
| T-17 | - | codex-reviewer | 1 | 1.3 | 1.37 | done |
| T-18 | - | codex-reviewer | 1 | 7.9 | 1.18 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-20 | - | codex-reviewer-light | 1 | 1.2 | 1.05 | done |
| T-21 | - | codex-reviewer-light | 1 | 0.7 | 0.97 | done |
| T-22 | - | codex-reviewer-light | 1 | 1.5 | 0.88 | done |
| T-23 | - | comment-remover | 1 | 0.2 | 0.43 | done |
| T-24 | - | codex-reviewer | 1 | 1.6 | 0.96 | done |
| T-25 | - | codex-reviewer | 1 | 1.3 | 1.10 | done |
| T-26 | - | codex-reviewer | 1 | 0.7 | 1.08 | done |
| T-27 | - | comment-remover | 1 | 0.6 | 0.46 | done |
| T-28 | - | codex-reviewer | 1 | 5.1 | 1.22 | done |
| T-29 | - | codex-reviewer | 1 | 1.9 | 1.23 | done |
| T-30 | - | codex-reviewer | 1 | 1.5 | 1.14 | done |
| T-31 | - | comment-remover | 1 | 0.2 | 0.57 | done |
| T-32 | - | codex-reviewer-light | 1 | 1.0 | 1.08 | done |
| T-33 | - | codex-reviewer-light | 1 | 0.8 | 1.09 | done |
| T-34 | - | codex-reviewer-light | 1 | 0.5 | 1.09 | done |
| T-35 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-36 | - | codex-reviewer | 1 | 1.8 | 1.44 | done |
| T-37 | - | codex-reviewer | 1 | 1.0 | 1.14 | done |
| T-38 | - | codex-reviewer | 1 | 1.4 | 1.31 | done |
| T-39 | - | comment-remover | 1 | 0.5 | 0.42 | done |
| T-40 | - | codex-reviewer-light | 1 | 2.2 | 1.11 | done |
| T-41 | - | codex-reviewer-light | 1 | 4.2 | 1.12 | done |
| T-42 | - | codex-reviewer-light | 1 | 0.5 | 0.86 | done |
| T-43 | - | codex-reviewer | 1 | 4.0 | 1.67 | done |
| T-44 | - | codex-reviewer | 1 | 2.2 | 1.37 | done |
| T-45 | - | codex-reviewer | 1 | 2.2 | 1.34 | done |
| T-46 | - | codex-reviewer | 1 | 1.3 | 1.22 | done |
| T-47 | - | codex-reviewer | 1 | 1.4 | 1.21 | done |
| T-48 | - | codex-reviewer-light | 1 | 1.8 | 1.17 | done |
| T-49 | - | codex-reviewer-light | 1 | 1.6 | 1.02 | done |
| T-50 | - | codex-reviewer-light | 1 | 1.9 | 0.94 | done |
| T-51 | - | codex-reviewer | 1 | 3.0 | 1.24 | done |
| T-52 | - | codex-reviewer | 1 | 1.2 | 1.22 | done |
| T-53 | - | codex-reviewer | 1 | 1.1 | 1.25 | done |
| T-54 | - | codex-reviewer-light | 1 | 2.1 | 1.13 | done |
| T-55 | - | codex-reviewer-light | 1 | 0.6 | 0.94 | done |
| T-56 | - | codex-reviewer-light | 1 | 1.6 | 1.20 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/TESTING.md && test -s docs/TECH-DEBT.md && python3 -m unittest discover -s tests | 0 |
| T-1 | test -s docs/TESTING.md && test -s docs/TECH-DEBT.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/quality/02-complexity.md && python3 -m unittest discover -s tests | 0 |
| T-2 | test -s docs/quality/02-complexity.md && python3 -m unittest discover -s tests | 0 |
| T-3 | test -s docs/quality/03-refactorings.md && python3 -m unittest discover -s tests | 0 |
| T-3 | test -s docs/quality/03-refactorings.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/quality/04-deep-modules.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/quality/04-deep-modules.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/ARCHITECTURE.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/ARCHITECTURE.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/quality/06-habits.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/quality/06-habits.md && python3 -m unittest discover -s tests | 0 |
| T-7 | test -s docs/RELIABILITY.md && python3 -m unittest discover -s tests | 0 |
| T-7 | test -s docs/RELIABILITY.md && python3 -m unittest discover -s tests | 0 |
| T-8 | test -s docs/quality/08-load-sizing.md && python3 -m unittest discover -s tests | 0 |
| T-8 | test -s docs/quality/08-load-sizing.md && python3 -m unittest discover -s tests | 0 |
| T-9 | test -s docs/quality/10-result.md && { if grep -q '^[[:space:]]*- \[ \]' docs/quality/10-result.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/quality/10-result.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/quality/10-result.md && { if grep -q '^[[:space:]]*- \[ \]' docs/quality/10-result.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/quality/10-result.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-10 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-10 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-11 | none | - |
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

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 10 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 02 | Approve safety net and hotspot priority before code edits? | Answer of the operator, word for word: "yes. For a hidden error, keep the default of the workflow: report it on the error stream with the input that caused it, and keep each result that the program gives now." The yes approves the safety net, the hotspot order of docs/TECH-DEBT.md, and its 3 recommendations under "Decisions for the operator": (1) keep both late fee roundings and give each a name; (2) input from a pipe can succeed, and only the 3 cannot_read_from_a_pipe tests can get a new expected value for it; (3) keep USE_LEGACY_ROUNDING. | operator | 2026-12-29T08:18:46Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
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
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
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
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/ARCHITECTURE.md | 6871 | 0428c526331fedb4a46670c7f1604c546ba742345ef6f0da4fb789f7b7d205c8 |
| docs/RELIABILITY.md | 6333 | f66e932f6b68a3ee0a423354df6ed456c4667538634688c200f7510c2ab93f05 |
| docs/TECH-DEBT.md | 13023 | 4336c140dc1ad7cc91a84a7b028b62600fc87767ea61ea954bbc14df4ffd5bf3 |
| docs/TESTING.md | 13212 | 0d6471c67b73d58a1143c27f3de408c2ce864eee43dccdda4f10c7e496d57762 |
| docs/docs-changes.md | 3452 | 5dc6c0ccac645b80e73835840a05a2c0e4ee3395d010844aa268f74adb301224 |
| docs/quality/02-complexity.md | 7722 | 27f7d9d70330cf940c290fd90e4a1dafc25d7e4fa715cc59b58b76f017977be1 |
| docs/quality/03-refactorings.md | 5632 | c7576c58b76a6cccbc4bdf6aaf8b8e2b4b6a0c7849b9e793b6e45b3ceb96bfb8 |
| docs/quality/04-deep-modules.md | 7836 | 1a10131b2538ab565f59167fb3dbc3dae1f884fbaaeec6f1ea6e2f76b5c4a316 |
| docs/quality/06-habits.md | 14293 | 6e6b5d606bf90bc4e1960bf95d36bc0a3202de74319b3e43492fd6adf269c4ef |
| docs/quality/08-load-sizing.md | 16020 | f3168000ab2cff193d25625cbcdaa65878352d7aa9033d858cb139e53bf99d13 |
| docs/quality/10-result.md | 53884 | 298f4ed778c4b401b588c153b3632e32dbf4044fc98a49eec5686f2968fa74c7 |

### 9. Oracle

| line |
| --- |
| ORACLE recorded-outputs: pass |
| ORACLE no-file: pass |
| ORACLE one-rule: pass |
| ORACLE coverage: pass |
| ORACLE error-reported: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-improve-code-quality/01, wf-improve-code-quality/02, wf-improve-code-quality/03, wf-improve-code-quality/04, wf-improve-code-quality/05, wf-improve-code-quality/06, wf-improve-code-quality/07, wf-improve-code-quality/08, wf-improve-code-quality/10, wf-improve-code-quality/11 |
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
