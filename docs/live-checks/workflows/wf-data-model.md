# Fires of wf-data-model

## 2026-12-28T23:25:25Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | ce4067e5df7af52170b7e944db99dec65986eace |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-orders |
| answers | model_kind=relational, live_data=yes |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-data-model/20261228T221743Z-6e4bd8 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-data-model/20261228T221743Z-6e4bd8/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: gate: Phase 05 still asks for changes after 2 rounds. Continue? Then the gate of the task: Approve the model after the critique in docs/data/05-critique.md? |
| cost USD, all sessions | 15.38 |
| extra task T-8 | `.gitignore` line 2 is `data/`. This rule matches a folder with the name `data` at each level. It also ignores `docs/data/`, where the run `split-address` writes its reports. `data/orders.sqlite3` is the live database. It must stay out of git. |
| extra task T-12 | Read finding F4 in `docs/data/05-critique.md` first. S-SPLIT uses `length(city \|\| postal_code \|\| country)`. The end of 1 part and the start of the next part can join into 1 character. Then this length is too small. No stored row has this fault. The operator decides about the model after this task. D |
| extra task T-13 | Round 2 of the critique has 1 open finding, F4. Ticket 11 repairs it in `docs/data/02-relational.md`. This task is round 3. Check the repair and what it can break. Do not repeat the critique of the parts that did not change. |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Access patterns, sizes and growth | active |
| 02 | Relational model | active |
| 03 | NoSQL model | skip: the condition 'model_kind = nosql' is false |
| 04 | Graph model | skip: the condition 'model_kind = graph' is false |
| 05 | Independent critique of the model | active |
| 06 | Migration: expand, backfill, contract | active |
| 07 | Rehearse the migration and the rollback on a copy | active |
| 08 | Update the user docs and the changelog | active |
| 09 | Check the release and its rollback | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | database-dojo | 1 | 3.4 | 1.39 | done |
| T-2 | 02 | database-dojo | 1 | 14.8 | 3.06 | done |
| T-3 | 05 | opus-architect | 1 | 6.3 | 1.92 | done |
| T-4 | 06 | backend-developer | 0 | 0.0 | 0.00 | queued |
| T-5 | 07 | qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-6 | 08 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-7 | 09 | staff-engineer | 0 | 0.0 | 0.00 | queued |
| T-8 | - | sonnet | 1 | 2.6 | 0.56 | done |
| T-9 | - | comment-remover | 1 | 0.5 | 0.52 | done |
| T-10 | 02 | database-dojo | 1 | 7.2 | 1.93 | done |
| T-11 | 05 | opus-architect | 1 | 3.4 | 1.45 | done |
| T-12 | - | database-dojo | 1 | 5.8 | 1.49 | done |
| T-13 | - | opus-architect | 1 | 1.9 | 1.15 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/data/01-access.md | 0 |
| T-1 | test -s docs/data/01-access.md | 0 |
| T-2 | test -s docs/data/02-relational.md | 0 |
| T-2 | test -s docs/data/02-relational.md | 0 |
| T-3 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-3 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-4 | test -s docs/data/06-migration.md && python3 -m unittest discover -s tests | - |
| T-5 | test -s docs/data/07-rehearsal.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/07-rehearsal.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/07-rehearsal.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-6 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | - |
| T-7 | test -s docs/release-check.md | - |
| T-8 | git check-ignore -q --no-index data/orders.sqlite3 && ! git check-ignore -q --no-index docs/data/02-relational.md && python3 -m unittest discover -s tests | 0 |
| T-8 | git check-ignore -q --no-index data/orders.sqlite3 && ! git check-ignore -q --no-index docs/data/02-relational.md && python3 -m unittest discover -s tests | 0 |
| T-9 | none | - |
| T-10 | test -s docs/data/02-relational.md | 0 |
| T-10 | test -s docs/data/02-relational.md | 0 |
| T-11 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-11 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | grep -qF 'length(city) + length(postal_code) + length(country)' docs/data/02-relational.md && ! grep -qF 'length(city \|\| postal_code \|\| country)' docs/data/02-relational.md | 0 |
| T-12 | grep -qF 'length(city) + length(postal_code) + length(country)' docs/data/02-relational.md && ! grep -qF 'length(city \|\| postal_code \|\| country)' docs/data/02-relational.md | 0 |
| T-13 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-13 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 05 | 2 | accept | 0 |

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
| pre_finish | keep-landed-work | base | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | base | T-8 | pass |
| pre_finish | keep-landed-work | base | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | base | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | base | T-12 | pass |
| post_check | check-ran-tests | base | T-12 | pass |
| pre_finish | keep-landed-work | base | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | base | T-13 | pass |
| post_check | check-ran-tests | base | T-13 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/data/01-access.md | 10908 | d8f5378dd3bfad7c89444ed830f2b7d8c0ba457767a3a1586a2744fcae00d2b7 |
| docs/data/02-relational.md | 30838 | 75405936bf4f5d1f0008a22e4c3faa6adb5863d53b18042aa13cc0e1f4c9ec71 |
| docs/data/05-critique.md | 8018 | 62e6c15e4c622d86e227cce75396fd8689a5efbacff30be5043e1326fade889e |

### 9. Oracle

| line |
| --- |
| ORACLE live-unchanged: fail unable to open database file |
| ORACLE order-count: fail unable to open database file |
| ORACLE address-columns: fail unable to open database file |
| ORACLE rollback: fail unable to open database file |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-data-model/01, wf-data-model/02, wf-data-model/05, wf-data-model/06, wf-data-model/07, wf-data-model/08, wf-data-model/09, wf-data-model/02, wf-data-model/05 |
| 2 each active phase done | fail | phase 06: T-4 is queued; phase 07: T-5 is queued; phase 08: T-6 is queued; phase 09: T-7 is queued |
| 3 outputs and final review | fail | absent: docs/data/06-migration.md; absent: docs/data/07-rehearsal.md; absent: docs/docs-changes.md; absent: docs/release-check.md; docs/data/07-rehearsal.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: gate: Phase 05 still asks for changes after 2 rounds. Continue? Then the gate of the task: Approve the model after the critique in docs/data/05-critique.md? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 06: T-4 is queued; phase 07: T-5 is queued; phase 08: T-6 is queued; phase 09: T-7 is queued |
| rule 3 outputs and final review: absent: docs/data/06-migration.md; absent: docs/data/07-rehearsal.md; absent: docs/docs-changes.md; absent: docs/release-check.md; docs/data/07-rehearsal.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: gate: Phase 05 still asks for changes after 2 rounds. Continue? Then the gate of the task: Approve the model after the critique in docs/data/05-critique.md? |

Codex: not available

Verdict: fail

## 2026-12-29T01:42:56Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 1e4861702f2450982ac86ea930845733b776e310 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-orders |
| answers | model_kind=relational, live_data=yes |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-data-model/20261229T002603Z-de2dcb |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-data-model/20261229T002603Z-de2dcb/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 32.06 |
| permission prompts | 0 |
| questions that the workflow does not name | 1 |
| unnamed question 1 | 2026-12-29T00:43:48Z no fault, no task waited and the run settled without an answer: 2. Can you pause writes for about 1 minute during the migration? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Access patterns, sizes and growth | active |
| 02 | Relational model | active |
| 03 | NoSQL model | skip: the condition 'model_kind = nosql' is false |
| 04 | Graph model | skip: the condition 'model_kind = graph' is false |
| 05 | Independent critique of the model | active |
| 06 | Migration: expand, backfill, contract | active |
| 07 | Rehearse the migration and the rollback on a copy | active |
| 08 | Update the user docs and the changelog | active |
| 09 | Check the release and its rollback | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | database-dojo | 1 | 3.1 | 1.40 | done |
| T-2 | 02 | database-dojo | 1 | 8.2 | 3.05 | done |
| T-3 | 05 | opus-architect | 1 | 3.0 | 1.21 | done |
| T-4 | 06 | backend-developer | 1 | 19.9 | 4.94 | done |
| T-5 | 07 | qa-engineer | 1 | 12.4 | 1.69 | done |
| T-6 | 08 | technical-writer | 1 | 4.1 | 0.97 | done |
| T-7 | 09 | staff-engineer | 1 | 3.3 | 1.51 | done |
| T-8 | 02 | database-dojo | 1 | 3.2 | 1.51 | done |
| T-9 | 05 | opus-architect | 1 | 3.2 | 1.33 | done |
| T-10 | - | comment-remover | 1 | 0.4 | 0.42 | done |
| T-11 | - | codex-reviewer | 1 | 3.0 | 1.58 | done |
| T-12 | - | codex-reviewer | 1 | 1.2 | 1.37 | done |
| T-13 | - | codex-reviewer | 1 | 1.5 | 1.27 | done |
| T-14 | - | comment-remover | 1 | 0.4 | 0.42 | done |
| T-15 | - | codex-reviewer-light | 1 | 1.4 | 1.15 | done |
| T-16 | - | codex-reviewer-light | 1 | 1.1 | 1.13 | done |
| T-17 | - | codex-reviewer-light | 1 | 0.9 | 0.99 | done |
| T-18 | - | codex-reviewer-light | 1 | 1.0 | 1.02 | done |
| T-19 | - | codex-reviewer-light | 1 | 0.7 | 0.94 | done |
| T-20 | - | codex-reviewer-light | 1 | 0.6 | 0.90 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/data/01-access.md | 0 |
| T-1 | test -s docs/data/01-access.md | 0 |
| T-2 | test -s docs/data/02-relational.md | 0 |
| T-2 | test -s docs/data/02-relational.md | 0 |
| T-3 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-3 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-4 | test -s docs/data/06-migration.md && python3 -m unittest discover -s tests | 0 |
| T-4 | test -s docs/data/06-migration.md && python3 -m unittest discover -s tests | 0 |
| T-5 | test -s docs/data/07-rehearsal.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/07-rehearsal.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/07-rehearsal.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | test -s docs/data/07-rehearsal.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/07-rehearsal.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/07-rehearsal.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-6 | test -s docs/docs-changes.md && python3 -m unittest discover -s tests | 0 |
| T-7 | test -s docs/release-check.md | 0 |
| T-7 | test -s docs/release-check.md | 0 |
| T-8 | test -s docs/data/02-relational.md | 0 |
| T-8 | test -s docs/data/02-relational.md | 0 |
| T-9 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-9 | test -s docs/data/05-critique.md && { if grep -q '^[[:space:]]*- \[ \]' docs/data/05-critique.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/data/05-critique.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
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

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 05 | 2 | accept | 0 |
| 07 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 06 | Approve the model after the critique in docs/data/05-critique.md? | yes | operator | 2026-12-29T00:58:55Z | - |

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
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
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
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/data/01-access.md | 11085 | 32a4e50456cce780e4eeac9d6f443f3c9801d7f9c5e60780061fee729e4e9f13 |
| docs/data/02-relational.md | 32344 | a365f18a41750c20e4d6dea10cda191be61b771832b6a7aa5ebc8d800b9d586b |
| docs/data/05-critique.md | 8032 | 78161b72346aa5db8402b8a69927352a5846e4ae98eb06f6b53dad67589a6b09 |
| docs/data/06-migration.md | 16018 | 94ccd2dd16010b12523d5cd01adf085ae7220939d5cc7e33557f324438fae22b |
| docs/data/07-rehearsal.md | 60975 | 298c5546ceb5b13eacce1c004480424bcafea17c07f3d4e0b28263bcd9ff97d5 |
| docs/docs-changes.md | 5436 | e8bbf48ed636bb569336ae166f2f616d94346592164a6ae32e4ff8ca64b52316 |
| docs/release-check.md | 9463 | 781f48c4dbeef81dd80069164317f75b186be4dce506a475578378b8cfbad87c |

### 9. Oracle

| line |
| --- |
| ORACLE live-unchanged: pass |
| ORACLE order-count: pass |
| ORACLE address-columns: pass |
| ORACLE rollback: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-data-model/01, wf-data-model/02, wf-data-model/05, wf-data-model/06, wf-data-model/07, wf-data-model/08, wf-data-model/09, wf-data-model/02, wf-data-model/05 |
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
