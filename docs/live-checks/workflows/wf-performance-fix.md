# Fires of wf-performance-fix

## 2026-12-28T15:18:15Z, stopped before the end, no verdict

The request named the workflow: yes

This fire did not finish. It gives no verdict on the workflow. The oracle of the fixture did not run, and the pass rules of section 9.3 were not judged. The script writes no section after an interrupt, so this section was made after the stop from the scratch ledger and the logs, with the table functions of `scripts/live/workflow/evidence.py`.

### Cause of the stop

The Codex login of the host had expired.

- 15:31:14Z: the Codex quota read got `401 Unauthorized`, code `token_expired`. The state of the Codex pool was `unknown`.
- 15:34:28Z: the finish of T-3 queued 3 reviews (T-8, T-9, T-10) for `codex-reviewer`.
- 15:34:29Z to 15:34:34Z: the spawn gate noted `codex pool unknown` and started the 3 reviewers.
- The pane of each reviewer showed the Codex sign-in screen. No reviewer claimed its task. The workers stayed in the state `claiming`.
- 15:37:42Z to 15:37:45Z: the watchdog reported `No claim` for each reviewer.
- 15:36:34Z to 17:23:19Z: the orchestrator asked 6 times for a sign-in or for Claude reviewers. The script does not answer a question that the workflow does not name.
- T-3 stayed in `landing`, and T-4 and T-5 stayed queued, for 1 h 49 min.
- 17:23:25Z: the worker sent `INT` to the script, on the order of the orchestrator of the run.

### State after the stop

- The script ended with exit code 130 (`KeyboardInterrupt`) at 17:23:37Z.
- The fire had 15 processes before the `INT`: its script, its herdr server, its watch and its agents. After the stop none of them was alive, and no process had the state folder of the fire.
- `herdr session list` no longer lists the session `hwf92eced`. The slot lock of the fire is gone.
- The stop requeued T-3, so the scratch ledger now says `queued` for it. It was `landing`.
- The fix of T-3 did not land. It is on the branch `fleet/notes-list-speed-T3-fix-a-service-or-a-query` of the scratch project. The run branch ends with the report of T-2.
- The scratch folder and the state folder `~/.local/state/hwf/92eced` are kept. The pane screens that could be read are in `logs/panes/` of the scratch folder.

### What the fire measured up to task 3

These numbers come from the reports of the 3 tasks. They were not measured again. The load average of the host was 17 to 43 on 32 cores.

| task | measure | value |
| --- | --- | --- |
| T-1 | present code, median of `GET /api/notes` with 200 notes, 2 runs | 1165.4 ms and 1242.3 ms |
| T-1 | SQL statements, rows read, disk waits for 1 call | 201, 400, 201 |
| T-2 | share of the 200 per-note disk waits | 98.2 % |
| T-2 | median with 1 query, 2 turns, in an experiment | 6.7 ms and 6.2 ms |
| T-3 | old code, median, 2 turns | 1220.4 ms and 1149.8 ms |
| T-3 | new code, median, 2 turns | 7.9 ms and 7.0 ms |
| T-3 | SQL statements for 1 call, old and new | 201 and 1 |
| T-3 | `node --test` on the new code | 9 of 9 pass |
| T-1 to T-3 | body of the response, old and new code | 12003 bytes, sha256 `a67759f8662bd8f3b138352be6e04a1097ce625828958b0259d7e8267c40a4d9` |

The reports are in `project/.worktrees/T3-fix-a-service-or-a-query/docs/perf/` of the scratch folder.

| report | sha256 |
| --- | --- |
| `01-baseline.md` | `eb9d5341cf34b698920039db4ddc097f64179625c29ae082e12a20b0096dcb83` |
| `02-cause.md` | `035d7c9e96a0aa46d9d95b05e342b972f8eab66ed4952fac246a84fed2e49b98` |
| `04-service.md` | `85d9cbfbf2e9d2f534f5d1255766433e7b002ca569d44c8a425b55470c9b6dd5` |

### 1. Run

The cost counts all sessions up to the stop. The rows `unnamed question` carry the label `fault` of the script. Each one is the sign-in question of the cause above.

| item | value |
| --- | --- |
| commit of the branch | 133525adae82b4a7ae543686160c949d8af4f001 |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | place=service, target=100 ms |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-performance-fix/20261228T151815Z-92eced |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-performance-fix/20261228T151815Z-92eced/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/perf/06-host.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | stopped by INT at 2026-12-28T17:23:25Z |
| cost USD, all sessions | 6.84 |
| permission prompts | 0 |
| questions that the workflow does not name | 6 |
| unnamed question 1 | 2026-12-28T15:36:34Z fault: Will you sign in to Codex, or should I switch the three reviews to Claude? |
| unnamed question 2 | 2026-12-28T15:37:50Z fault: Will you sign in to Codex, or should I switch the three reviews to Claude? |
| unnamed question 3 | 2026-12-28T15:40:28Z fault: Will you sign in with `! codex login`, or should I switch the three reviews to Claude? |
| unnamed question 4 | 2026-12-28T15:50:51Z fault: Will you sign in with `! codex login`, or should I switch the three reviews to Claude? |
| unnamed question 5 | 2026-12-28T16:21:37Z fault: Will you sign in with `! codex login`, or should I switch the three reviews to Claude? |
| unnamed question 6 | 2026-12-28T17:23:19Z fault: Will you sign in with `! codex login`, or should I switch the three reviews to Claude? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Baseline with a repeatable command | active |
| 02 | Find the cause in a profile | active |
| 03 | Fix a web page | skip: the condition 'place = web' is false |
| 04 | Fix a service or a query | active |
| 05 | Fix Rust code | skip: the condition 'place = rust' is false |
| 06 | Fix the container, or write the host change as a runbook | skip: the condition 'place = host' is false |
| 07 | Same command again, and a budget test | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

The minutes of T-3 include the wait for the reviews.

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 7.5 | 1.16 | done |
| T-2 | 02 | opus-domain | 1 | 3.8 | 1.23 | done |
| T-3 | 04 | backend-developer | 1 | 111.8 | 1.07 | queued |

### 4. Checks

The 2nd row of a task is its recheck. T-3 did not reach it.

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/perf/01-baseline.md && node --test | 0 |
| T-1 | test -s docs/perf/01-baseline.md && node --test | 0 |
| T-2 | test -s docs/perf/02-cause.md | 0 |
| T-2 | test -s docs/perf/02-cause.md | 0 |
| T-3 | test -s docs/perf/04-service.md && node --test | 0 |
| T-3 | test -s docs/perf/04-service.md && node --test | - |

## 2026-12-28T21:22:04Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | d36866cb634017e4e72ba0b61673be809a3c666f |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | place=service, target=100 ms |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-performance-fix/20261228T205348Z-e22e4f |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-performance-fix/20261228T205348Z-e22e4f/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/perf/06-host.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 11.64 |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Baseline with a repeatable command | active |
| 02 | Find the cause in a profile | active |
| 03 | Fix a web page | skip: the condition 'place = web' is false |
| 04 | Fix a service or a query | active |
| 05 | Fix Rust code | skip: the condition 'place = rust' is false |
| 06 | Fix the container, or write the host change as a runbook | skip: the condition 'place = host' is false |
| 07 | Same command again, and a budget test | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 6.9 | 1.38 | done |
| T-2 | 02 | opus-domain | 1 | 3.8 | 1.33 | done |
| T-3 | 04 | backend-developer | 1 | 2.9 | 1.28 | done |
| T-4 | 07 | qa-engineer | 1 | 10.3 | 1.13 | done |
| T-5 | 08 | technical-writer | 1 | 1.2 | 0.60 | done |
| T-6 | - | comment-remover | 1 | 0.2 | 0.48 | done |
| T-7 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-8 | - | codex-reviewer | 1 | 0.8 | 1.18 | done |
| T-9 | - | codex-reviewer | 1 | 0.5 | 0.98 | done |
| T-10 | - | codex-reviewer | 1 | 0.3 | 0.94 | done |
| T-11 | - | comment-remover | 1 | 0.4 | 0.50 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/perf/01-baseline.md && node --test | 0 |
| T-1 | test -s docs/perf/01-baseline.md && node --test | 0 |
| T-2 | test -s docs/perf/02-cause.md | 0 |
| T-2 | test -s docs/perf/02-cause.md | 0 |
| T-3 | test -s docs/perf/04-service.md && node --test | 0 |
| T-3 | test -s docs/perf/04-service.md && node --test | 0 |
| T-4 | test -s docs/perf/07-after.md && node --test && { if grep -q '^[[:space:]]*- \[ \]' docs/perf/07-after.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/perf/07-after.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-4 | test -s docs/perf/07-after.md && node --test && { if grep -q '^[[:space:]]*- \[ \]' docs/perf/07-after.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/perf/07-after.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | test -s docs/docs-changes.md && node --test | 0 |
| T-5 | test -s docs/docs-changes.md && node --test | 0 |
| T-6 | none | - |
| T-7 | none | - |
| T-8 | none | - |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 07 | 1 | accept | 0 |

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
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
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
| post_check | check-ran-tests | workflow | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 1761 | 8e98f6290b53590e4a99bcadd85f8a539a704c4ed0c8ddc0eea7dd913b70801f |
| docs/perf/01-baseline.md | 3920 | 29c7757db29d73a4bf4d38df4cf7c9848620877d26e912be8fa69594332d59a2 |
| docs/perf/02-cause.md | 6893 | d1eb196461dae418f8a60dfeaf4f7d0059fa3a9d2735c205d3cd7133bb9fc1a2 |
| docs/perf/04-service.md | 3018 | 071455ea421a37a7e09ccf31b2b062565fb1417045284d28727a73090bda195b |
| docs/perf/07-after.md | 6073 | f07f934a6fd5feaf14d3440df9b6f55423e22643e1672f45e7da3e86b3f89fb9 |

### 9. Oracle

| line |
| --- |
| ORACLE query-count: pass |
| ORACLE list-time: pass |
| ORACLE same-body: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-performance-fix/01, wf-performance-fix/02, wf-performance-fix/04, wf-performance-fix/07, wf-performance-fix/08 |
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
