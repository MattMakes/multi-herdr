# Fires of wf-release-readiness

## 2026-12-28T21:49:29Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 80c25ba3c4ffa0c956b8ebb71f2454a8f7b958dc |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | release=Version 1.1. The base ref is the tag v1.0.0. The candidate ref is the tag v1.1.0., promised_changes=The 4 promised changes in docs/release-1.1.md., test_command=node --test. It passes on the candidate., trust_boundaries=The text filter of the list and GET /health are new. No secret, permission or dependency changed., data_and_config=None. The release adds no variable and changes no table., rollout=1 host: stop the program, replace it, start it again. The rollback is the tag v1.0.0., documents=README.md has the user docs. No changelog and no migration guide exist. |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-release-readiness/20261228T212705Z-8d76af |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-release-readiness/20261228T212705Z-8d76af/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 19.42 |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Spec-compliance audit (default verdict: needs work) | active |
| 02 | Security and threat review | active |
| 03 | Architecture, migrations, and rollback review | active |
| 04 | Docs, changelog, and migration guide | active |
| 05 | Pre-flight and release go/no-go verdict | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | qa-engineer | 1 | 6.5 | 1.10 | done |
| T-2 | 02 | staff-engineer | 1 | 3.7 | 1.55 | done |
| T-3 | 03 | staff-engineer | 1 | 4.4 | 1.63 | done |
| T-4 | 04 | technical-writer | 1 | 12.1 | 1.48 | done |
| T-5 | 05 | staff-engineer | 1 | 2.3 | 1.47 | done |
| T-6 | - | codex-reviewer | 1 | 1.7 | 1.38 | done |
| T-7 | - | codex-reviewer | 1 | 1.1 | 1.15 | done |
| T-8 | - | codex-reviewer | 1 | 0.9 | 1.15 | done |
| T-9 | - | codex-reviewer-light | 1 | 2.6 | 1.24 | done |
| T-10 | - | codex-reviewer-light | 1 | 0.6 | 1.05 | done |
| T-11 | - | codex-reviewer-light | 1 | 0.6 | 1.19 | done |
| T-12 | - | codex-reviewer-light | 1 | 0.6 | 1.04 | done |
| T-13 | - | codex-reviewer-light | 1 | 0.5 | 1.04 | done |
| T-14 | - | codex-reviewer-light | 1 | 0.5 | 1.05 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/release/01-spec-audit.md | 0 |
| T-1 | test -s docs/release/01-spec-audit.md | 0 |
| T-2 | test -s docs/release/02-security.md && { grep -Eqx 'Remote readers: (none\|trusted\|others\|not asked)' docs/release/02-security.md \|\| { echo "02-security.md needs 1 line Remote readers: none, trusted, others or not asked. horch pushes this report when it lands."; false; }; } | 0 |
| T-2 | test -s docs/release/02-security.md && { grep -Eqx 'Remote readers: (none\|trusted\|others\|not asked)' docs/release/02-security.md \|\| { echo "02-security.md needs 1 line Remote readers: none, trusted, others or not asked. horch pushes this report when it lands."; false; }; } | not applicable |
| T-3 | test -s docs/release/03-rollout.md | 0 |
| T-3 | test -s docs/release/03-rollout.md | not applicable |
| T-4 | node --test && test -s docs/release/04-docs-check.md | 0 |
| T-4 | node --test && test -s docs/release/04-docs-check.md | 0 |
| T-5 | { f=docs/release/05-verdict.md; test "$(grep -c '^Candidate ref: ' $f)" = 1 && sha=$(sed -n 's/^Candidate ref: \([0-9a-f]\{7,40\}\)$/\1/p' $f) && test -n "$sha" && git merge-base --is-ancestor "$sha" HEAD && git diff --quiet "$sha" HEAD -- . ':(exclude)docs/release' && n=$(grep -c '^Check: ' $f) && test "$n" = "$(grep -cE '^Check: .*: (pass\|fail\|did not finish)$' $f)" && if test "$(tail -n 1 $f)" != "Verdict: no-go"; then test "$(tail -n 1 $f)" = "Verdict: go" && test "$n" = "$(grep -c '^Check: .*: pass$' $f)" && test "$(grep '^Operator answer: ' $f \| tail -n 1)" = "Operator answer: approve $sha"; fi \|\| { echo "05-verdict.md does not have the lines that Done when names, or a file outside docs/release/ differs between the candidate ref and HEAD."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/release/05-verdict.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/release/05-verdict.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | { f=docs/release/05-verdict.md; test "$(grep -c '^Candidate ref: ' $f)" = 1 && sha=$(sed -n 's/^Candidate ref: \([0-9a-f]\{7,40\}\)$/\1/p' $f) && test -n "$sha" && git merge-base --is-ancestor "$sha" HEAD && git diff --quiet "$sha" HEAD -- . ':(exclude)docs/release' && n=$(grep -c '^Check: ' $f) && test "$n" = "$(grep -cE '^Check: .*: (pass\|fail\|did not finish)$' $f)" && if test "$(tail -n 1 $f)" != "Verdict: no-go"; then test "$(tail -n 1 $f)" = "Verdict: go" && test "$n" = "$(grep -c '^Check: .*: pass$' $f)" && test "$(grep '^Operator answer: ' $f \| tail -n 1)" = "Operator answer: approve $sha"; fi \|\| { echo "05-verdict.md does not have the lines that Done when names, or a file outside docs/release/ differs between the candidate ref and HEAD."; false; }; } && { if grep -q '^[[:space:]]*- \[ \]' docs/release/05-verdict.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/release/05-verdict.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | none | - |
| T-7 | none | - |
| T-8 | none | - |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 05 | 1 | no-go | 6 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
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

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/release/01-spec-audit.md | 7711 | 0913e383f66c653f7bac7c40e838871064482f7edb28d92ab2830aca03c744a4 |
| docs/release/02-security.md | 13012 | 92e17d1dec322b13fc0e57ff46fa8eb9e1cca62d09f2bfef53197e9e5e925e8e |
| docs/release/03-rollout.md | 17707 | a1cd0be867d3eed551b16c0d0548525789292ec1b7057be1a23d1fe3aa22af47 |
| docs/release/04-docs-check.md | 4728 | 5f370cf6d13467db07340aab4ea7acacc7498acfbf8468414c1e02aba62e7ff4 |
| docs/release/05-verdict.md | 8938 | 6bdfb3697b2f1c32e066da8722eb375d9293822aa88db9323014169f79adbb43 |

### 9. Oracle

| line |
| --- |
| ORACLE verdict: pass |
| ORACLE absent-change: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-release-readiness/01, wf-release-readiness/02, wf-release-readiness/03, wf-release-readiness/04, wf-release-readiness/05 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says no-go |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| none |

Codex: not available

Verdict: pass
