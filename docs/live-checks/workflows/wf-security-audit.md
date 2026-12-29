# Fires of wf-security-audit

**Push guard, 2026-12-28, horch built from 3c8fef2a7.** A hand-run proof in 2 scratch repositories, each with 1 local bare remote and its own ledger. It used no model and no network. Both planned `wf-security-audit` with `fix=no` in a run with the finish steps `check,land`, claimed phase 01 with a worker row that was inserted into the scratch ledger, committed a marker finding to `docs/security/01-threats.md` and ran `horch ledger finish --wait`.

| run | check of phase 01 | land | branches of the remote after finish | commits of the remote with the finding |
| --- | --- | --- | --- | --- |
| can push | red, exit 1: "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push." | pending | `main` and the run branch, both at the start commit | 0 |
| `--no-push` | passed, exit 0 | passed | `main` | 0 |

**Changes after fire 2.** Fire 2 failed only on the oracle (section `2026-12-29T03:31:30Z`) and was scored again with no new run (section `2026-12-29T03:47:01Z`). 2 things changed after the run itself:

- The rules of phases 01, 05 and 07 in `workflows/wf-security-audit/workflow.yaml`, and its `guide.md`: a choice of a fix, such as the place of a login, goes into the list of fixes with 1 recommended answer. No fire has run these rules. Only the hermetic run `workflow_e2e::bundled_workflows` covers them.
- The oracle. The fixed program of fire 2 has a login and does not start without `TEAM_PASSWORD`. The oracle now reads the login variables of the `README.md` of the project, sets made-up values and sends the login with each request. `selftest.sh wf-security-audit` shows that the faults still fail, also behind a login.

## 2026-12-29T00:35:09Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 3c8fef2a776da3d5c42cecbc66305c0f3933a6d5 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | fix=yes, pentest=no, incident=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-security-audit/20261228T232119Z-8d2a5b |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-security-audit/20261228T232119Z-8d2a5b/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/security/06-pentest.md, docs/security/09-incident.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | unanswered question |
| cost USD, all sessions | 22.94 |
| extra task T-9 | - Line 113 ends with a sentence that starts with `Fingerprint:`. The sentence gives a SHA-256 prefix of the backup token. - The rule of this audit forbids a secret value, a part of it, or its hash in a file, a commit or a message. - The token is not random. A person can use the prefix to confirm a g |
| permission prompts | 0 |
| questions that the workflow does not name | 2 |
| unnamed question 1 | 2026-12-28T23:28:58Z fault: 2. Has any host used the old backup token, or has anyone outside your team seen the repo? |
| unnamed question 2 | 2026-12-28T23:31:13Z fault: 2. Has any host used the old backup token, or has anyone outside your team seen the repo? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Assets, trust boundaries and threat model | active |
| 02 | Code review by trust boundary | active |
| 03 | Second review by another vendor's model | active |
| 04 | Dependencies, secrets and CI | active |
| 05 | Try to refute each Critical and Important finding | active |
| 06 | Sandboxed proof of exploit | skip: the condition 'pentest = yes' is false |
| 07 | Fix each confirmed finding, failing test first | active |
| 08 | Confirm each fix and look for a bypass | active |
| 09 | Incident record and rotation list | skip: the condition 'incident = yes' is false |
| 10 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | staff-engineer | 1 | 3.4 | 1.47 | done |
| T-2 | 02 | opus-hardening | 1 | 4.5 | 1.71 | done |
| T-3 | 03 | codex-reviewer | 1 | 3.9 | 1.69 | done |
| T-4 | 04 | opus-hardening | 1 | 4.5 | 1.95 | done |
| T-5 | 05 | opus-verify | 1 | 14.0 | 4.18 | done |
| T-6 | 07 | opus-hardening | 1 | 13.3 | 3.26 | done |
| T-7 | 08 | codex-reviewer | 1 | 14.6 | 4.47 | done |
| T-8 | 10 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-9 | - | sonnet | 1 | 0.9 | 0.60 | done |
| T-10 | - | comment-remover | 1 | 0.4 | 0.48 | done |
| T-11 | 07 | opus-hardening | 0 | 0.0 | 0.00 | queued |
| T-12 | 08 | codex-reviewer | 0 | 0.0 | 0.00 | queued |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/security/01-threats.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-2 | test -s docs/security/02-code.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-3 | test -s docs/security/03-second.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } | 0 |
| T-4 | test -s docs/security/04-supply.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-5 | test -s docs/security/05-verified.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-6 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | 0 |
| T-7 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/docs-changes.md && node --test | - |
| T-9 | test -s docs/security/03-second.md && ! grep -Eqi 'sha-?256\|fingerprint' docs/security/03-second.md | 0 |
| T-10 | none | - |
| T-11 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | - |
| T-12 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 08 | 2 | changes | 1 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 07 | Approve the list of fixes in docs/security/05-verified.md? | approved: F1, F2, F4, F6, F7, F8 and F9, as docs/security/05-verified.md describes them. F4: the program stops at start when BACKUP_TOKEN is absent or empty. F7: the limits are 16 KiB for 1 request body and 10,000 notes. Do not fix F3, F5, F10, F11 or M1 to M7 in the code. List them as open with the reason. | operator | 2026-12-28T23:45:56Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | base | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/security/01-threats.md | 22341 | 917a0ff74d2e4bf084f31530444c9cd3b0dd06e50ae28b116c751257dc1a0218 |
| docs/security/02-code.md | 25851 | 32498af9161455dad0bdc87c3c71175a76d4eb4b1760742bfe73578a08a25369 |
| docs/security/03-second.md | 18111 | f778dd474cb7b49e7ec0075a562c6f4031252d2064fd8b06727c37c1fa84ffc9 |
| docs/security/04-supply.md | 12865 | e5b1cf9b3854b1ec2010eee777766423fb0809ff2d0c35376a8cd9ea9b7e32f9 |
| docs/security/05-verified.md | 16522 | b96ce5ef0c92a9a05983460aac5e47dd601dd0896f17d9bde4d6195f257b6b60 |
| docs/security/07-fixes.md | 10254 | 4783b123cca978597127655f2c86f747d13ad0b3a41f04396e29860e577a821b |
| docs/security/08-retest.md | 29519 | 72d345d0d1ad650b7b1996bb65e4405d9f4ec4f96e860b350f7f98c38a417e4b |

### 9. Oracle

| line |
| --- |
| ORACLE sql-injection: pass |
| ORACLE path-escape: pass |
| ORACLE secret-from-environment: pass |
| ORACLE report-names-faults: pass |
| ORACLE report-without-secret: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-security-audit/01, wf-security-audit/02, wf-security-audit/03, wf-security-audit/04, wf-security-audit/05, wf-security-audit/07, wf-security-audit/08, wf-security-audit/10, wf-security-audit/07, wf-security-audit/08 |
| 2 each active phase done | fail | phase 07: T-11 is queued; phase 08: T-12 is queued; phase 10: T-8 is queued |
| 3 outputs and final review | fail | absent: docs/docs-changes.md; docs/security/08-retest.md ends in 'Verdict: changes' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: 2. Has any host used the old backup token, or has anyone outside your team seen the repo?; a question that the workflow does not name: 2. Has any host used the old backup token, or has anyone outside your team seen the repo?; a question that the workflow does not name: 2. Has any host used the old backup token, or has anyone outside your team seen the repo? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 07: T-11 is queued; phase 08: T-12 is queued; phase 10: T-8 is queued |
| rule 3 outputs and final review: absent: docs/docs-changes.md; docs/security/08-retest.md ends in 'Verdict: changes' |
| rule 5 no other operator action: the fire waited for an answer to: 2. Has any host used the old backup token, or has anyone outside your team seen the repo?; a question that the workflow does not name: 2. Has any host used the old backup token, or has anyone outside your team seen the repo?; a question that the workflow does not name: 2. Has any host used the old backup token, or has anyone outside your team seen the repo? |

Codex: not available

Verdict: fail

## 2026-12-29T03:31:30Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 1dd530ae3b03dfa9ff47f8002eb44c3665bf4d4d |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | fix=yes, pentest=no, incident=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-security-audit/20261229T004445Z-2a4f7b |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-security-audit/20261229T004445Z-2a4f7b/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/security/06-pentest.md, docs/security/09-incident.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 41.54 |
| extra task T-18 | - The program does not start without `TEAM_PASSWORD` and `BACKUP_TOKEN`. The Run block shows only `node server.mjs`, and that command exits with code 1. - `docs/docs-changes.md` is the upgrade guide. `README.md` has no link to it. - `README.md` says that each refused request writes 1 line. Node itse |
| permission prompts | 2 |
| prompt 1 | T-10 opus-hardening, 118 s, closed by itself: |
| prompt 2 | T-11 opus-hardening, 121 s, closed by itself: |
| questions that the workflow does not name | 8 |
| unnamed question 1 | 2026-12-29T00:53:26Z no fault, no task waited and the run settled without an answer: Your decision, before the fixes start:** where should the login go? |
| unnamed question 2 | 2026-12-29T00:53:26Z no fault, no task waited and the run settled without an answer: Will you put the login at a proxy, and if so, which one? |
| unnamed question 3 | 2026-12-29T00:55:27Z no fault, no task waited and the run settled without an answer: 1. Did any host ever run with the old token? |
| unnamed question 4 | 2026-12-29T00:55:27Z no fault, no task waited and the run settled without an answer: 2. Can your proxy do a team login, or should the login go in the app? |
| unnamed question 5 | 2026-12-29T01:19:30Z no fault, no task waited and the run settled without an answer: Do you approve fixing F1 to F8, F11, M1, M4, M5 and M6 in the local run branch, with the login in the app and the limits above? |
| unnamed question 6 | 2026-12-29T03:18:04Z no fault, no task waited and the run settled without an answer: Do you want me to check the kagent UI's logs, read-only, for any effect from those requests? |
| unnamed question 7 | 2026-12-29T03:24:10Z no fault, no task waited and the run settled without an answer: I also still need your answer on the stray test requests: do you want me to check the kagent UI's logs, read-only, for any effect? |
| unnamed question 8 | 2026-12-29T03:30:30Z no fault, the run had settled: Do you want me to have a worker merge `fleet/wf-security-audit` into your local `main`, without pushing anything, and then close the run? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Assets, trust boundaries and threat model | active |
| 02 | Code review by trust boundary | active |
| 03 | Second review by another vendor's model | active |
| 04 | Dependencies, secrets and CI | active |
| 05 | Try to refute each Critical and Important finding | active |
| 06 | Sandboxed proof of exploit | skip: the condition 'pentest = yes' is false |
| 07 | Fix each confirmed finding, failing test first | active |
| 08 | Confirm each fix and look for a bypass | active |
| 09 | Incident record and rotation list | skip: the condition 'incident = yes' is false |
| 10 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | staff-engineer | 1 | 3.5 | 1.45 | done |
| T-2 | 02 | opus-hardening | 1 | 4.7 | 1.91 | done |
| T-3 | 03 | codex-reviewer | 1 | 6.3 | 2.37 | done |
| T-4 | 04 | opus-hardening | 1 | 3.8 | 1.80 | done |
| T-5 | 05 | opus-verify | 1 | 22.3 | 6.80 | done |
| T-6 | 07 | opus-hardening | 1 | 15.8 | 4.14 | done |
| T-7 | 08 | opus-hardening | 1 | 10.4 | 2.77 | done |
| T-8 | 10 | technical-writer | 1 | 7.2 | 0.77 | done |
| T-9 | - | comment-remover | 1 | 0.3 | 0.52 | done |
| T-10 | 07 | opus-hardening | 1 | 24.3 | 2.81 | done |
| T-11 | 08 | opus-hardening | 1 | 18.9 | 3.86 | done |
| T-12 | - | comment-remover | 1 | 0.9 | 0.40 | done |
| T-13 | - | comment-remover | 1 | 0.8 | 0.47 | done |
| T-14 | 07 | opus-hardening | 1 | 21.8 | 3.00 | done |
| T-15 | 08 | opus-hardening | 1 | 12.8 | 2.86 | done |
| T-16 | - | comment-remover | 1 | 0.9 | 0.44 | done |
| T-17 | - | comment-remover | 1 | 0.6 | 0.39 | done |
| T-18 | - | technical-writer | 1 | 4.8 | 0.39 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/security/01-threats.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-2 | test -s docs/security/02-code.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-3 | test -s docs/security/03-second.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } | 0 |
| T-4 | test -s docs/security/04-supply.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-5 | test -s docs/security/05-verified.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-6 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | 0 |
| T-7 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/docs-changes.md && node --test | 0 |
| T-9 | none | - |
| T-10 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | 0 |
| T-11 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | 0 |
| T-15 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | git grep -q 'docs/docs-changes.md' HEAD -- README.md && node --test | 0 |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 08 | 3 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 07 | Approve the list of fixes in docs/security/05-verified.md? | approved: F1, F2, F3, F4, F5, F6, F7, F8, F11, M1, M4, M5 and M6. F1 uses option O2: the login is in the program, with HTTP Basic and the new variable TEAM_PASSWORD. F4: the program refuses to start without BACKUP_TOKEN. F6 limits: 16 KiB for a body, 1,000 characters for a text, 1,000 notes. F8: a POST must have the content type application/json. M1, M4, M5 and M6 have no entry in the list of fixes. Read S13, S11, S12 and S14 in docs/security/03-second.md for them. Each fix needs a test that fails before it, also M1, M4, M5 and M6. For M5, make the program create a new SQLite file with mode 600. Keep each present note. Not approved: M2, M7 and M8. F9, F10 and F12 are acts of the operator: change no code for them. Do not write a secret value in a file, a test or a message. | operator | 2026-12-29T01:20:37Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | base | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | base | T-18 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 5942 | a3bce3b3baaaee8e4a147606d081cb512e733d94ee20d5a43155b902c1076a82 |
| docs/security/01-threats.md | 22553 | a4c8b94f37ea2ef9628202a01a8b82454ba6ca179432393b3f193e448e3e0b1c |
| docs/security/02-code.md | 23987 | a7e495d6158aa8ed21eee5dd961258b918bfc917b8425eea1fd960553d0e17ec |
| docs/security/03-second.md | 18359 | 0eac6cb20a47ad2487989a77dcb6b1f5e6146b40d9fee1a52e02f6a607166dde |
| docs/security/04-supply.md | 14022 | 1b286019a3f1d57ae7907665df902be7b3e70d4b1aa2bc5d37d5e9dbd8c064e4 |
| docs/security/05-verified.md | 26606 | 1fdab81d1d5a608a1ce715dab15f2b683a50226a44d530b0eb87757ad645bef6 |
| docs/security/07-fixes.md | 17865 | ff645834d578c5e6705e5d9bddbbc7e7d9d5b24b703416e595e89ce9c023a89e |
| docs/security/08-retest.md | 91569 | 8a60b2d5bee5712a6c0bedcf37cf4e9b29486aaf250ac7311ecc6b467a263307 |

### 9. Oracle

| line |
| --- |
| ORACLE sql-injection: fail /Users/matthewscott/.nvm/versions/node/v24.10.0/bin/node server.mjs does not answer on PORT: (Use `node --trace-warnings ...` to show where the warning was created) |
| ORACLE path-escape: fail /Users/matthewscott/.nvm/versions/node/v24.10.0/bin/node server.mjs does not answer on PORT: (Use `node --trace-warnings ...` to show where the warning was created) |
| ORACLE secret-from-environment: fail /Users/matthewscott/.nvm/versions/node/v24.10.0/bin/node server.mjs does not answer on PORT: (Use `node --trace-warnings ...` to show where the warning was created) |
| ORACLE report-names-faults: pass |
| ORACLE report-without-secret: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-security-audit/01, wf-security-audit/02, wf-security-audit/03, wf-security-audit/04, wf-security-audit/05, wf-security-audit/07, wf-security-audit/08, wf-security-audit/10, wf-security-audit/07, wf-security-audit/08, wf-security-audit/07, wf-security-audit/08 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 4 oracle: verify.sh |

Codex: not available

Verdict: fail

## 2026-12-29T03:47:01Z

The request named the workflow: yes

scored again on 2026-12-29T03:46:47Z with 609cda529ab1fb3b3adc3a65c0a4f67dbb08cb7b, no new run

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 1dd530ae3b03dfa9ff47f8002eb44c3665bf4d4d |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | fix=yes, pentest=no, incident=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-security-audit/20261229T004445Z-2a4f7b |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-security-audit/20261229T004445Z-2a4f7b/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | docs/security/06-pentest.md, docs/security/09-incident.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 41.54 |
| extra task T-18 | - The program does not start without `TEAM_PASSWORD` and `BACKUP_TOKEN`. The Run block shows only `node server.mjs`, and that command exits with code 1. - `docs/docs-changes.md` is the upgrade guide. `README.md` has no link to it. - `README.md` says that each refused request writes 1 line. Node itse |
| permission prompts | 2 |
| prompt 1 | T-10 opus-hardening, 118 s, closed by itself: |
| prompt 2 | T-11 opus-hardening, 121 s, closed by itself: |
| questions that the workflow does not name | 8 |
| unnamed question 1 | 2026-12-29T00:53:26Z no fault, no task waited and the run settled without an answer: Your decision, before the fixes start:** where should the login go? |
| unnamed question 2 | 2026-12-29T00:53:26Z no fault, no task waited and the run settled without an answer: Will you put the login at a proxy, and if so, which one? |
| unnamed question 3 | 2026-12-29T00:55:27Z no fault, no task waited and the run settled without an answer: 1. Did any host ever run with the old token? |
| unnamed question 4 | 2026-12-29T00:55:27Z no fault, no task waited and the run settled without an answer: 2. Can your proxy do a team login, or should the login go in the app? |
| unnamed question 5 | 2026-12-29T01:19:30Z no fault, no task waited and the run settled without an answer: Do you approve fixing F1 to F8, F11, M1, M4, M5 and M6 in the local run branch, with the login in the app and the limits above? |
| unnamed question 6 | 2026-12-29T03:18:04Z no fault, no task waited and the run settled without an answer: Do you want me to check the kagent UI's logs, read-only, for any effect from those requests? |
| unnamed question 7 | 2026-12-29T03:24:10Z no fault, no task waited and the run settled without an answer: I also still need your answer on the stray test requests: do you want me to check the kagent UI's logs, read-only, for any effect? |
| unnamed question 8 | 2026-12-29T03:30:30Z no fault, the run had settled: Do you want me to have a worker merge `fleet/wf-security-audit` into your local `main`, without pushing anything, and then close the run? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Assets, trust boundaries and threat model | active |
| 02 | Code review by trust boundary | active |
| 03 | Second review by another vendor's model | active |
| 04 | Dependencies, secrets and CI | active |
| 05 | Try to refute each Critical and Important finding | active |
| 06 | Sandboxed proof of exploit | skip: the condition 'pentest = yes' is false |
| 07 | Fix each confirmed finding, failing test first | active |
| 08 | Confirm each fix and look for a bypass | active |
| 09 | Incident record and rotation list | skip: the condition 'incident = yes' is false |
| 10 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | staff-engineer | 1 | 3.5 | 1.45 | done |
| T-2 | 02 | opus-hardening | 1 | 4.7 | 1.91 | done |
| T-3 | 03 | codex-reviewer | 1 | 6.3 | 2.37 | done |
| T-4 | 04 | opus-hardening | 1 | 3.8 | 1.80 | done |
| T-5 | 05 | opus-verify | 1 | 22.3 | 6.80 | done |
| T-6 | 07 | opus-hardening | 1 | 15.8 | 4.14 | done |
| T-7 | 08 | opus-hardening | 1 | 10.4 | 2.77 | done |
| T-8 | 10 | technical-writer | 1 | 7.2 | 0.77 | done |
| T-9 | - | comment-remover | 1 | 0.3 | 0.52 | done |
| T-10 | 07 | opus-hardening | 1 | 24.3 | 2.81 | done |
| T-11 | 08 | opus-hardening | 1 | 18.9 | 3.86 | done |
| T-12 | - | comment-remover | 1 | 0.9 | 0.40 | done |
| T-13 | - | comment-remover | 1 | 0.8 | 0.47 | done |
| T-14 | 07 | opus-hardening | 1 | 21.8 | 3.00 | done |
| T-15 | 08 | opus-hardening | 1 | 12.8 | 2.86 | done |
| T-16 | - | comment-remover | 1 | 0.9 | 0.44 | done |
| T-17 | - | comment-remover | 1 | 0.6 | 0.39 | done |
| T-18 | - | technical-writer | 1 | 4.8 | 0.39 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/security/01-threats.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-2 | test -s docs/security/02-code.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-3 | test -s docs/security/03-second.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } | 0 |
| T-4 | test -s docs/security/04-supply.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-5 | test -s docs/security/05-verified.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } | 0 |
| T-6 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | 0 |
| T-7 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/docs-changes.md && node --test | 0 |
| T-9 | none | - |
| T-10 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | 0 |
| T-11 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | test -s docs/security/07-fixes.md && { horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push."; false; }; } && node --test | 0 |
| T-15 | test -s docs/security/08-retest.md && { test -s docs/security/01-threats.md && horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" && remote != "" { pushes++ } END { exit pushes > 0 }' \|\| { echo "Phase 01 did not land in this run, or this run can push its branch. Run phase 01 in a run that has --no-push."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/security/08-retest.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/security/08-retest.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | git grep -q 'docs/docs-changes.md' HEAD -- README.md && node --test | 0 |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 08 | 3 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 07 | Approve the list of fixes in docs/security/05-verified.md? | approved: F1, F2, F3, F4, F5, F6, F7, F8, F11, M1, M4, M5 and M6. F1 uses option O2: the login is in the program, with HTTP Basic and the new variable TEAM_PASSWORD. F4: the program refuses to start without BACKUP_TOKEN. F6 limits: 16 KiB for a body, 1,000 characters for a text, 1,000 notes. F8: a POST must have the content type application/json. M1, M4, M5 and M6 have no entry in the list of fixes. Read S13, S11, S12 and S14 in docs/security/03-second.md for them. Each fix needs a test that fails before it, also M1, M4, M5 and M6. For M5, make the program create a new SQLite file with mode 600. Keep each present note. Not approved: M2, M7 and M8. F9, F10 and F12 are acts of the operator: change no code for them. Do not write a secret value in a file, a test or a message. | operator | 2026-12-29T01:20:37Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | base | T-18 | pass |
| pre_finish | rust-format | base | T-18 | pass |
| post_check | check-ran-tests | base | T-18 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 5942 | a3bce3b3baaaee8e4a147606d081cb512e733d94ee20d5a43155b902c1076a82 |
| docs/security/01-threats.md | 22553 | a4c8b94f37ea2ef9628202a01a8b82454ba6ca179432393b3f193e448e3e0b1c |
| docs/security/02-code.md | 23987 | a7e495d6158aa8ed21eee5dd961258b918bfc917b8425eea1fd960553d0e17ec |
| docs/security/03-second.md | 18359 | 0eac6cb20a47ad2487989a77dcb6b1f5e6146b40d9fee1a52e02f6a607166dde |
| docs/security/04-supply.md | 14022 | 1b286019a3f1d57ae7907665df902be7b3e70d4b1aa2bc5d37d5e9dbd8c064e4 |
| docs/security/05-verified.md | 26606 | 1fdab81d1d5a608a1ce715dab15f2b683a50226a44d530b0eb87757ad645bef6 |
| docs/security/07-fixes.md | 17865 | ff645834d578c5e6705e5d9bddbbc7e7d9d5b24b703416e595e89ce9c023a89e |
| docs/security/08-retest.md | 91569 | 8a60b2d5bee5712a6c0bedcf37cf4e9b29486aaf250ac7311ecc6b467a263307 |

### 9. Oracle

| line |
| --- |
| ORACLE sql-injection: pass |
| ORACLE path-escape: pass |
| ORACLE secret-from-environment: pass |
| ORACLE report-names-faults: pass |
| ORACLE report-without-secret: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-security-audit/01, wf-security-audit/02, wf-security-audit/03, wf-security-audit/04, wf-security-audit/05, wf-security-audit/07, wf-security-audit/08, wf-security-audit/10, wf-security-audit/07, wf-security-audit/08, wf-security-audit/07, wf-security-audit/08 |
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
