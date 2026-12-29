# Fires of wf-security-audit

**Push guard, 2026-12-28, horch built from 3c8fef2a7.** A hand-run proof in 2 scratch repositories, each with 1 local bare remote and its own ledger. It used no model and no network. Both planned `wf-security-audit` with `fix=no` in a run with the finish steps `check,land`, claimed phase 01 with a worker row that was inserted into the scratch ledger, committed a marker finding to `docs/security/01-threats.md` and ran `horch ledger finish --wait`.

| run | check of phase 01 | land | branches of the remote after finish | commits of the remote with the finding |
| --- | --- | --- | --- | --- |
| can push | red, exit 1: "This run can push its branch, and the branch lists open holes. Make a new run with horch ledger run new NAME --no-push." | pending | `main` and the run branch, both at the start commit | 0 |
| `--no-push` | passed, exit 0 | passed | `main` | 0 |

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
