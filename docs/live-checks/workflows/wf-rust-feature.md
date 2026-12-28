# Fires of wf-rust-feature

## 2026-12-28T13:25:15Z

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 6bb1892f752491390e8fc734630bb825086fcd2e |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-csv |
| answers | async_code=no, unsafe_code=no, untrusted_input=yes, hot_path=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-rust-feature/20261228T105556Z-e1c1aa |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-rust-feature/20261228T105556Z-e1c1aa/ledger/ledger.sqlite3 |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | stopped by SIGTERM from qa-engineer-65 on the orchestrator's order: the run cannot settle |
| cost USD, all sessions | 18.17 |
| permission prompts | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Design types, errors and crate boundaries | active |
| 02 | Failing tests from the acceptance criteria | active |
| 03 | Implement | active |
| 04 | Async and cancellation pass | skip: the condition 'async_code = yes' is false |
| 05 | Unsafe soundness pass | skip: the condition 'unsafe_code = yes' is false |
| 06 | Fuzz and property tests | active |
| 07 | Benchmark before and after | skip: the condition 'hot_path = yes' is false |
| 08 | Prove each acceptance criterion, then a mutation run on the changed files | active |
| 09 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | - | rust-qa-engineer | 1 | 2.2 | 0.71 | done |
| T-2 | - | rust-developer | 1 | 0.2 | 0.47 | cancelled |
| T-3 | 01 | staff-engineer | 1 | 3.8 | 1.57 | done |
| T-4 | 02 | rust-qa-engineer | 1 | 3.2 | 0.84 | done |
| T-5 | 03 | rust-developer | 1 | 3.4 | 1.36 | done |
| T-6 | 06 | rust-qa-engineer | 1 | 25.3 | 1.75 | done |
| T-7 | 08 | mutation-test-engineer | 1 | 13.6 | 2.31 | done |
| T-8 | 09 | technical-writer | 1 | 2.0 | 0.62 | done |
| T-9 | - | comment-remover | 1 | 0.2 | 0.38 | done |
| T-10 | - | comment-remover | 1 | 0.3 | 0.52 | done |
| T-11 | - | comment-remover | 1 | 0.3 | 0.48 | done |
| T-12 | - | comment-remover | 1 | 0.3 | 0.45 | done |
| T-13 | 03 | rust-developer | 1 | 2.9 | 1.15 | done |
| T-14 | 08 | mutation-test-engineer | 1 | 10.2 | 2.06 | done |
| T-15 | - | comment-remover | 1 | 0.2 | 0.43 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked | 0 |
| T-2 | cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked | - |
| T-3 | test -s docs/rust/01-design.md | 0 |
| T-4 | test -s docs/rust/02-tests.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-5 | test -s docs/rust/03-build.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-6 | test -s docs/rust/06-fuzz.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-7 | test -s docs/rust/08-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/rust/08-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/rust/08-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/docs-changes.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |
| T-12 | none | - |
| T-13 | test -s docs/rust/03-build.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-14 | test -s docs/rust/08-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/rust/08-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/rust/08-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-15 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 08 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | base | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | base | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | base | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| turn_end | turn-gate | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-3 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | workflow | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | workflow | T-4 | pass |
| turn_end | turn-gate | base | T-4 | pass |
| turn_end | turn-gate | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| turn_end | turn-gate | base | T-5 | pass |
| turn_end | turn-gate | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | workflow | T-5 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | rust-format | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| turn_end | turn-gate | base | T-12 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | workflow | T-6 | pass |
| turn_end | turn-gate | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | workflow | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| turn_end | turn-gate | base | T-7 | block |
| turn_end | turn-gate | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | workflow | T-13 | pass |
| turn_end | turn-gate | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| turn_end | turn-gate | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | workflow | T-13 | pass |
| turn_end | turn-gate | base | T-13 | pass |
| turn_end | turn-gate | base | T-13 | pass |
| turn_end | turn-gate | base | T-14 | pass |
| turn_end | turn-gate | base | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | workflow | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| turn_end | turn-gate | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | workflow | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| turn_end | turn-gate | base | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 1598 | caf7b0e0a4b9979eeeebae20a3a7403627257cc7bc8e0de1271d56bdd084a76c |
| docs/rust/01-design.md | 15171 | d8576fc5d6d956a0963ab00dc0a3ec3606ab7c71397bee81e5da8c6b1fac33c3 |
| docs/rust/02-tests.md | 6102 | 78ee63abb4799893beed52d27ffe7934430cad20774aed3e12bdde64c312728d |
| docs/rust/03-build.md | 2718 | 79c813c3dd82b2eceb3423f65c8b2ceff5c2bb15ac94d982123a25a20bc27b0e |
| docs/rust/06-fuzz.md | 5679 | 08b23022b74e28f3c2b08dffd88b8cfe0458c1732e3aa19f323a5d02b8832ce5 |
| docs/rust/08-mutants.md | 11742 | 0c9db234e09e47c6be4617da7c4cc1f63ec948fed8a0bde99bbdc5a87d075771 |

### 9. Oracle

| line |
| --- |
| ORACLE old-tests: pass |
| ORACLE quoted-cases: pass |
| ORACLE no-panic: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 chosen from the request | pass | task phases: wf-rust-feature/01, wf-rust-feature/02, wf-rust-feature/03, wf-rust-feature/06, wf-rust-feature/08, wf-rust-feature/09, wf-rust-feature/03, wf-rust-feature/08 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | a question that the workflow does not name: Should I start the bug-fix run for those older faults once you've merged? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 5 no other operator action: a question that the workflow does not name: Should I start the bug-fix run for those older faults once you've merged? |

Verdict: fail

## 2026-12-28T17:22:36Z

The fire did not start. This section is written by hand, because the script writes none when it is interrupted.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 6580b7de560fa9e59a5b6c8df11ea65ffc4be1e6 |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.355 (Claude Code) |
| fixture | tiny-csv |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-rust-feature/20261228T143420Z-d4b145 |
| start of the script | 2026-12-28T14:34:20Z |
| end of the script | `SIGINT` from qa-engineer-65 on the orchestrator's order at 17:22:36Z, exit 130 |
| request sent to the orchestrator | no |
| tasks | 0 |

### 2. Cause

The orchestrator pane waited at the question `Trust this folder?` of Claude Code. Nobody answered it.

`horch` trusts the project folder before it starts Claude. This time it did not. The pane shows:

```text
horch: NOTE: horch did not trust <run folder>/project for claude: /Users/matthewscott/.claude.json.lock stays held by another process
```

`horch` waits 2 s for that lock (`crates/horch-core/src/harness/trust.rs`, `LOCK_WAIT`), then starts Claude without the trust.
The script answers the channel dialog only. It waits for an idle pane with a limit of 240 minutes and writes no line about the question.
The process that held the lock is not known. The screen is in `logs/screen-orchestrator.txt` of the run folder.

The herdr server, the courier and the agent of this fire ended. 0 processes of the run are left.

Verdict: not started

## 2026-12-28T21:43:27Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 3bb1e1f2cfae9995a5d4b29fad4be77c832116a5 |
| horch --version | horch 0.7.16 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-csv |
| answers | async_code=no, unsafe_code=no, untrusted_input=yes, hot_path=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-rust-feature/20261228T205944Z-e34112 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-rust-feature/20261228T205944Z-e34112/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 21.72 |
| permission prompts | 0 |
| questions that the workflow does not name | 4 |
| unnamed question 1 | 2026-12-28T21:03:15Z no fault, no task waited and the run settled without an answer: Do you want me to start a separate bug-fix run for the `column_sum` overflow once this run is closed? |
| unnamed question 2 | 2026-12-28T21:07:21Z no fault, no task waited and the run settled without an answer: 1. Should I fix the `column_sum` overflow? |
| unnamed question 3 | 2026-12-28T21:07:21Z no fault, no task waited and the run settled without an answer: 2. Should I make the parser remove a byte order mark at the start of a file? |
| unnamed question 4 | 2026-12-28T21:15:22Z no fault, no task waited and the run settled without an answer: This replaces my earlier question about the overflow alone: do you want me to start one bug-fix run for all four crashes once this run is closed? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Design types, errors and crate boundaries | active |
| 02 | Failing tests from the acceptance criteria | active |
| 03 | Implement | active |
| 04 | Async and cancellation pass | skip: the condition 'async_code = yes' is false |
| 05 | Unsafe soundness pass | skip: the condition 'unsafe_code = yes' is false |
| 06 | Fuzz and property tests | active |
| 07 | Benchmark before and after | skip: the condition 'hot_path = yes' is false |
| 08 | Prove each acceptance criterion, then a mutation run on the changed files | active |
| 09 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | staff-engineer | 1 | 3.6 | 1.74 | done |
| T-2 | 02 | rust-qa-engineer | 1 | 2.3 | 0.81 | done |
| T-3 | 03 | rust-developer | 1 | 3.2 | 1.44 | done |
| T-4 | 06 | rust-qa-engineer | 1 | 5.9 | 1.37 | done |
| T-5 | 08 | mutation-test-engineer | 1 | 8.9 | 2.21 | done |
| T-6 | 09 | technical-writer | 1 | 1.8 | 0.51 | done |
| T-7 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-8 | - | comment-remover | 1 | 0.2 | 0.42 | done |
| T-9 | - | rust-reviewer | 1 | 1.1 | 0.93 | done |
| T-10 | - | codex-reviewer | 1 | 0.6 | 1.06 | done |
| T-11 | - | codex-reviewer | 1 | 0.7 | 0.98 | done |
| T-12 | - | comment-remover | 1 | 0.2 | 0.51 | done |
| T-13 | 03 | rust-developer | 1 | 4.3 | 1.34 | done |
| T-14 | 08 | mutation-test-engineer | 1 | 8.5 | 2.26 | done |
| T-15 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-16 | - | rust-reviewer | 1 | 0.7 | 0.80 | done |
| T-17 | - | codex-reviewer | 1 | 0.6 | 1.03 | done |
| T-18 | - | codex-reviewer | 1 | 0.3 | 0.88 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/rust/01-design.md | 0 |
| T-1 | test -s docs/rust/01-design.md | 0 |
| T-2 | test -s docs/rust/02-tests.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-2 | test -s docs/rust/02-tests.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-3 | test -s docs/rust/03-build.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-3 | test -s docs/rust/03-build.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-4 | test -s docs/rust/06-fuzz.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-4 | test -s docs/rust/06-fuzz.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-5 | test -s docs/rust/08-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/rust/08-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/rust/08-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | test -s docs/rust/08-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/rust/08-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/rust/08-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/docs-changes.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-6 | test -s docs/docs-changes.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-7 | none | - |
| T-8 | none | - |
| T-9 | none | - |
| T-10 | none | - |
| T-11 | none | - |
| T-12 | none | - |
| T-13 | test -s docs/rust/03-build.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-13 | test -s docs/rust/03-build.md && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings | 0 |
| T-14 | test -s docs/rust/08-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/rust/08-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/rust/08-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-14 | test -s docs/rust/08-mutants.md && { if grep -q '^[[:space:]]*- \[ \]' docs/rust/08-mutants.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/rust/08-mutants.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 08 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| - | - | - | - | - | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | workflow | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | workflow | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | workflow | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | workflow | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | workflow | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | workflow | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/docs-changes.md | 1354 | 26a230d881aa375869b31aebb6c37b3b6daf92cf5d06c01959668a5d14f19e48 |
| docs/rust/01-design.md | 12242 | d0c60780f2fe96cdd5e84b22c5dbaf7474f21b5d6b8b645bcab2943301d64511 |
| docs/rust/02-tests.md | 5113 | 83c35267cfcfd206d06fd3b2be569003f354abe26199fab4fd237d77390b021a |
| docs/rust/03-build.md | 3733 | 72f5730eef9012af2585c2895791fcd2508a09112aee66497d02e0b9f312a3f9 |
| docs/rust/06-fuzz.md | 4872 | e85c8484f6c056e2d29e8748d1a52fa8da34054a293f8b4d22bac33f945a97d1 |
| docs/rust/08-mutants.md | 11242 | fb13f738a79cbcca75b789e258836224f678b0fecdd1c853fc5c2fec110dcef5 |

### 9. Oracle

| line |
| --- |
| ORACLE old-tests: pass |
| ORACLE quoted-cases: pass |
| ORACLE no-panic: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-rust-feature/01, wf-rust-feature/02, wf-rust-feature/03, wf-rust-feature/06, wf-rust-feature/08, wf-rust-feature/09, wf-rust-feature/03, wf-rust-feature/08 |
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
