# Fires of wf-new-feature

The text above the first dated section is written by hand. `--verify` reads only
the last section.

## Notes on the fire of 2026-12-28 (section `2026-12-29T01:10:30Z`)

The run ended `fail`. It has 3 separate causes. The oracle passed each of its
4 lines.

### 1. The script stopped a run that still worked

- The script logged `stuck` at 01:09:59Z, with `no progress for 1200 s`.
- The last ledger event before that was at 00:49:55Z, a progress line of
  `qa-engineer-1` on T-6 (phase 10).
- The worker was not stuck. Its transcript (session
  `30e57851-6c0b-493d-afb9-024b0da4a73d`) has tool calls until 01:08:29Z: the
  API proof, the page proof in Chrome and the `ui-prop-tester` walks.
- `Player.is_idle_too_long` in `scripts/live/workflow/player.py` counts only new
  ledger events and messages of the script. A worker that works for 20 minutes
  with no `horch ledger progress` therefore ends the fire.
- This stop is why phases 10, 11 and 13 are not done, and why rules 3, 5 and 6
  fail.

### 2. A waived review finding fails rule 2 by itself

- The fixture `tiny-notes` has a crash that no variant plants. On the untouched
  fixture, `POST /api/notes` with the body
  `{"text":{"toString":null,"valueOf":null}}` ends the server with exit code 1
  and `TypeError: Cannot convert object to primitive value`.
- The orchestrator found it and queued the extra bug fix T-16.
- The code review of T-16 had 1 finding (F1) that was waived to open its last
  round. Section 9.3 rule 2 says that no check is changed or waived.
- So this run could not pass, also without cause 1.

### 3. Faults of the host that the fire met

- The first try exited 3 with `SKIP ui-prop-tester` and wrote no section.
  `fire.py` checks `command -v ui-prop-tester` before `tester_for` builds that
  program. For this fire, `PATH` also had a folder with a link to
  `target/debug/ui-prop-tester` of the worktree. No file of the script changed.
- A login shell (`zsh -lc`) finds the installed `horch` 0.7.16 before the
  `bin/horch` of the run. A Codex worker of this fire reported that
  `horch ledger claim` failed for this reason. The probe of the script uses
  `zsh -c`, so it does not see this.

## Notes on the fire of 2026-12-29 (section `2026-12-29T02:49:57Z`)

The run ended `fail` at the gate of phase 05. The gate question did not reach
the orchestrator, so nobody asked the operator. Phases 06, 09, 10, 11 and 13
did not start. The failed rules 2 to 6 and the 3 failed oracle lines follow
from this.

### The gate question was never delivered

- The ticket writer runs on `agy`, in its sandbox. Its `horch ledger finish`
  of T-3 raised the gate on T-4 at 02:29:19Z.
- The wake failed (events 110 and 112 of the scratch ledger):
  `herdr pane send-text w2:p1 ... failed (exit status: 1)`,
  `kind: PermissionDenied, message: "Operation not permitted"`.
- Both messages are still in the `pending` mail of the run
  (`~/.local/state/hwf/f32727/mail/w2/pending/`). Nothing delivered them in the
  next 20 minutes.
- The orchestrator ended its turn at 02:27:26Z. No worker was live after
  02:29:42Z, and no heartbeat woke the orchestrator.
- The fire of `2026-12-29T01:10:30Z` had the same failed wake at 23:49:55Z.
  It went on because the orchestrator ran `horch inbox` at 23:50:03Z, in a turn
  that was still open.
- Not proven: why no courier delivered the mail. A likely cause is that the
  courier that a sandboxed pane starts is in the same sandbox.
- This is a fault of horch, not of the script. The script waits for the
  orchestrator to receive the question before it answers. So this fire did not
  test the script fix `7d296a205`.

## 2026-12-29T01:10:30Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 5b5b630f52e18157bcdefc87e4738bf3e5cec38d |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | size=standard, web_ui=yes, data_change=no, trust_boundary=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-new-feature/20261228T231603Z-a980e9 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-new-feature/20261228T231603Z-a980e9/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: none |
| cost USD, all sessions | 41.11 |
| extra task T-16 | - The orchestrator reproduced the defect on `main` at bcfffc3, before the tags feature. - `POST /api/notes` with the body `{"text":{"toString":null,"valueOf":null}}` stops the program. - `String(value?.text ?? "")` in `addNote` in `src/app.mjs` throws `TypeError: Cannot convert object to primitive v |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |
| UI_PROP_TESTER_BIN of the fire | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 7ad2c560-eda4-45da-9b22-63e5877da70e | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0a7edb46-4cca-402b-b097-49a9403da8a6 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker a4ade897-f0a6-44ba-b0a9-6ee2254472c0 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 9e7479f9-3239-4b86-ad73-907348e73f7b | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 63d38714-0a72-4b5d-9a8a-644c60b2007c | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker c6a4e0fe-43c3-4015-aa53-f1c0bf0fb2fb | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1f17f65a-0230-49ab-a139-9abf5a2b0d76 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker bb1390a1-6130-4c43-9240-8c546acc77a0 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 92be7f6f-76d9-4ee3-ae6f-d3979f45ed33 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker da1815e6-5876-4283-9b3b-3733b9d8a21f | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 82a6b6a0-2fe9-465b-bb1c-d13ab11342cc | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8a078b22-37d3-4960-ab5a-9b2978982d08 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 02ef6364-6f23-4f47-8d13-53b6f3b9c63c | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 60fde98f-e3fc-4294-8eeb-e1be89183372 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 6c677b1a-0b11-458b-8170-07eb3dfc04e3 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker e981a58b-3d6b-4ac4-95be-efb369037721 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1e631bce-542d-4d9b-9092-c8c28bd478b7 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker fe303a40-7503-489c-8880-6d2855b2ac55 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ce518f21-cab2-441f-894d-559780ff2a6d | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0e71407c-6b74-4623-8263-6d43294dcac2 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker e81ea31b-e181-432c-a62d-cd7c75f5a83a | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 50342b2b-4294-4893-8e69-4e66b89c8f1e | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5aaa3d97-ccc6-4eea-b145-29a259bffa8f | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 09d1966b-79d0-4d18-8b58-3a9b342e0f9f | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0b876037-d33e-4138-a190-c6aa43c8cc1d | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 71f86fb8-3702-479b-a615-bb06a8c0395c | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker de40147b-0ed5-4b65-9ca5-2a880b405dd6 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ecf75f2a-1ed0-4017-9b38-7197067e2ebe | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker d1c22e36-c0d2-4425-9b47-077a743bce6a | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 7f2c06d5-15d7-424e-b73f-46beadf53d45 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 732cef33-7c46-4661-b626-57a7587373a0 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8b8fec01-775f-40ca-860a-144435736b41 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 2e56be2a-455b-4540-b65c-820638c3d468 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8ac53d67-9c29-46bc-a4f4-c7ade11cb2af | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ead1f29f-8db1-4e27-ae27-384ae5551ad8 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Map the code that the feature touches | active |
| 02 | Spec with acceptance criteria | active |
| 03 | Design, contracts and rollback | skip: the condition 'size = large' is false |
| 04 | Schema change and migration order | skip: the condition 'data_change = yes' is false |
| 05 | Tickets as thin vertical slices | active |
| 06 | Build the slices | active |
| 07 | Build the small change, test first | skip: the condition 'size = small' is false |
| 08 | Security review of the new trust boundary | skip: the condition 'trust_boundary = yes' is false |
| 09 | Accessibility and visual review | active |
| 10 | Prove each acceptance criterion end to end | active |
| 11 | Update the user docs and the changelog | active |
| 13 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | researcher | 1 | 1.9 | 1.12 | done |
| T-2 | 02 | spec-writer | 1 | 21.3 | 0.86 | done |
| T-3 | 05 | ticket-writer | 1 | 7.5 | 0.84 | done |
| T-4 | 06 | opus | 0 | 0.0 | 0.00 | done |
| T-5 | 09 | design-critic | 1 | 4.3 | 2.10 | done |
| T-6 | 10 | qa-engineer | 1 | 20.5 | 1.23 | queued |
| T-7 | 11 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-8 | 13 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-9 | - | comment-remover | 1 | 0.4 | 0.44 | done |
| T-10 | 06 | sonnet-feature | 1 | 18.5 | 1.83 | done |
| T-11 | 06 | sonnet-feature | 1 | 10.9 | 1.37 | done |
| T-12 | - | comment-remover | 1 | 0.4 | 0.50 | done |
| T-13 | - | codex-reviewer | 1 | 1.3 | 1.24 | done |
| T-14 | - | codex-reviewer | 1 | 1.4 | 1.24 | done |
| T-15 | - | codex-reviewer | 1 | 2.1 | 1.12 | done |
| T-16 | - | sonnet-bugfix | 1 | 16.2 | 1.48 | done |
| T-17 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-18 | - | codex-reviewer-light | 1 | 0.6 | 0.90 | done |
| T-19 | - | codex-reviewer-light | 1 | 0.7 | 0.95 | done |
| T-20 | - | codex-reviewer-light | 1 | 0.7 | 1.00 | done |
| T-21 | - | comment-remover | 1 | 0.5 | 0.49 | done |
| T-22 | - | codex-reviewer | 1 | 1.4 | 1.16 | done |
| T-23 | - | codex-reviewer | 1 | 0.8 | 1.05 | done |
| T-24 | - | codex-reviewer | 1 | 0.8 | 1.00 | done |
| T-25 | - | comment-remover | 1 | 0.5 | 0.36 | done |
| T-26 | - | codex-reviewer-light | 1 | 1.1 | 0.93 | done |
| T-27 | - | codex-reviewer-light | 1 | 0.5 | 0.90 | done |
| T-28 | - | codex-reviewer-light | 1 | 0.7 | 0.89 | done |
| T-29 | 06 | opus | 1 | 7.5 | 2.11 | done |
| T-30 | 09 | design-critic | 1 | 4.5 | 2.07 | done |
| T-31 | - | comment-remover | 1 | 0.3 | 0.47 | done |
| T-32 | - | codex-reviewer | 1 | 1.8 | 1.17 | done |
| T-33 | - | codex-reviewer | 1 | 1.6 | 1.12 | done |
| T-34 | - | comment-remover | 1 | 0.2 | 0.45 | done |
| T-35 | - | comment-remover | 1 | 0.4 | 0.44 | done |
| T-36 | - | codex-reviewer | 1 | 1.3 | 1.21 | done |
| T-37 | - | codex-reviewer | 1 | 1.1 | 0.98 | done |
| T-38 | - | codex-reviewer | 1 | 0.6 | 0.93 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/feature/01-research.md | 0 |
| T-1 | test -s docs/feature/01-research.md | 0 |
| T-2 | test -s docs/feature/02-spec.md | 0 |
| T-2 | test -s docs/feature/02-spec.md | 0 |
| T-3 | test -n "$(ls -A docs/feature/tickets/)" && horch ledger add-map --dry-run docs/feature/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/feature/tickets/)" && horch ledger add-map --dry-run docs/feature/tickets/MAP.md | 0 |
| T-4 | node --test | - |
| T-5 | test -s docs/feature/09-ui-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/feature/09-ui-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/feature/09-ui-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-5 | test -s docs/feature/09-ui-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/feature/09-ui-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/feature/09-ui-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/feature/10-acceptance.md && node --test && { if grep -q '^[[:space:]]*- \[ \]' docs/feature/10-acceptance.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/feature/10-acceptance.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-7 | test -s docs/docs-changes.md && node --test | - |
| T-8 | test -s docs/demo/README.md | - |
| T-9 | none | - |
| T-10 | node --test | 0 |
| T-10 | node --test | 0 |
| T-11 | node --test | 0 |
| T-11 | node --test | 0 |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | node --test | 0 |
| T-16 | node --test | 0 |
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
| T-29 | node --test | 0 |
| T-29 | node --test | 0 |
| T-30 | test -s docs/feature/09-ui-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/feature/09-ui-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/feature/09-ui-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-30 | test -s docs/feature/09-ui-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/feature/09-ui-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/feature/09-ui-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | none | - |
| T-36 | none | - |
| T-37 | none | - |
| T-38 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 13 | Create a demo video of the changes? | - | - | - | - |
| 10 | - | The hold has no purpose now. T-6 waits for T-30, T-30 waits for T-29, and T-29 waits for T-16. | operator | 2026-12-29T00:25:45Z | - |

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
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | base | T-16 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | base | T-16 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| pre_finish | keep-landed-work | base | T-16 | pass |
| pre_finish | rust-format | base | T-16 | pass |
| post_check | check-ran-tests | base | T-16 | pass |
| post_check | check-ran-tests | base | T-16 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-29 | pass |
| pre_finish | rust-format | base | T-29 | pass |
| post_check | check-ran-tests | workflow | T-29 | pass |
| pre_finish | keep-landed-work | workflow | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| post_check | check-ran-tests | workflow | T-30 | pass |
| post_check | check-ran-tests | workflow | T-30 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/feature/01-research.md | 13275 | d3c9a877f9474c1759091425ccd4ed4464f48b04b4ed4aefda534e313e67cb51 |
| docs/feature/02-spec.md | 18650 | 00e7c1b2d144cb305b873910d77de208ff2a7c36b3f0ce3f054b127bb0d57ca4 |
| docs/feature/09-ui-review.md | 8792 | d76c950c542e8802398eea6f84a483c1784c82d1d2cd42ee2004debf5d003e1b |
| docs/feature/tickets/01-create-and-display-note-tags.md | 13056 | 4dfe0173f823129befeb9057b94c54517aa353bb1cf8ae407d28ace6205dd25c |
| docs/feature/tickets/02-filter-notes-by-tag.md | 11105 | c62d12e18620685e1b620f9796b0b4cc6abfa45e695b2139cb4b1d63d90039d5 |
| docs/feature/tickets/MAP.md | 399 | 86aa28338108470fed87cc68ed334722249d1f290a50e8d659385522b7ccc7a6 |
| docs/feature/tickets/MAP.walk.yaml | 1151 | 4a05da6449dc50967a0ca6224c3f84417132b5a10295068ac8234a23c78e93fb |

### 9. Oracle

| line |
| --- |
| ORACLE tags-kept: pass |
| ORACLE sixth-tag: pass |
| ORACLE tag-filter: pass |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-new-feature/01, wf-new-feature/02, wf-new-feature/05, wf-new-feature/06, wf-new-feature/09, wf-new-feature/10, wf-new-feature/11, wf-new-feature/13, wf-new-feature/06, wf-new-feature/06, wf-new-feature/06, wf-new-feature/09 |
| 2 each active phase done | fail | phase 10: T-6 is queued; phase 11: T-7 is queued; phase 13: T-8 is queued; T-16 code-sweep round 1: F1 waived: The finding is correct and the author fixes it now: readText becomes synchronous. The waiver only opens the last round. The orchestrator checks the fix in the diff at DONE. |
| 3 outputs and final review | fail | absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/feature/10-acceptance.md; docs/feature/10-acceptance.md ends in '' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the fire was stuck |
| 6 demo | fail | demo yes, 0 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 10: T-6 is queued; phase 11: T-7 is queued; phase 13: T-8 is queued; T-16 code-sweep round 1: F1 waived: The finding is correct and the author fixes it now: readText becomes synchronous. The waiver only opens the last round. The orchestrator checks the fix in the diff at DONE. |
| rule 3 outputs and final review: absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/feature/10-acceptance.md; docs/feature/10-acceptance.md ends in '' |
| rule 5 no other operator action: the fire was stuck |
| rule 6 demo: demo yes, 0 videos longer than 3 s |

Codex: not available

Verdict: fail

## 2026-12-29T02:49:57Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 3d32df4f7403abb032788fa6c01a901a55c5e85f |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | size=standard, web_ui=yes, data_change=no, trust_boundary=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-new-feature/20261229T012949Z-f32727 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-new-feature/20261229T012949Z-f32727/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: gate: Approve the spec docs/feature/02-spec.md and the tickets in docs/feature/tickets/? |
| cost USD, all sessions | 5.49 |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |
| UI_PROP_TESTER_BIN of the fire | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker a857adf0-ed97-4ca5-ba8b-9b076b74cf70 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 41530328-e283-47e9-81b4-84d9893dc35b | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker fbdea36e-1015-4855-8d9b-1c8f7026ecd1 | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8cd1038f-0b8f-4e45-b44f-3c82be1e55ae | /Users/matthewscott/repo/multi-herdr/.worktrees/T1137-fire-wf-new-feature-on-fixture-tiny/target/debug/ui-prop-tester |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Map the code that the feature touches | active |
| 02 | Spec with acceptance criteria | active |
| 03 | Design, contracts and rollback | skip: the condition 'size = large' is false |
| 04 | Schema change and migration order | skip: the condition 'data_change = yes' is false |
| 05 | Tickets as thin vertical slices | active |
| 06 | Build the slices | active |
| 07 | Build the small change, test first | skip: the condition 'size = small' is false |
| 08 | Security review of the new trust boundary | skip: the condition 'trust_boundary = yes' is false |
| 09 | Accessibility and visual review | active |
| 10 | Prove each acceptance criterion end to end | active |
| 11 | Update the user docs and the changelog | active |
| 13 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | researcher | 1 | 1.8 | 1.04 | done |
| T-2 | 02 | spec-writer | 1 | 21.5 | 0.82 | done |
| T-3 | 05 | ticket-writer | 1 | 32.1 | 1.12 | done |
| T-4 | 06 | opus | 0 | 0.0 | 0.00 | queued |
| T-5 | 09 | design-critic | 0 | 0.0 | 0.00 | queued |
| T-6 | 10 | qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-7 | 11 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-8 | 13 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-9 | - | comment-remover | 1 | 0.7 | 0.45 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/feature/01-research.md | 0 |
| T-1 | test -s docs/feature/01-research.md | 0 |
| T-2 | test -s docs/feature/02-spec.md | 0 |
| T-2 | test -s docs/feature/02-spec.md | 0 |
| T-3 | test -n "$(ls -A docs/feature/tickets/)" && horch ledger add-map --dry-run docs/feature/tickets/MAP.md | 0 |
| T-3 | test -n "$(ls -A docs/feature/tickets/)" && horch ledger add-map --dry-run docs/feature/tickets/MAP.md | 0 |
| T-4 | node --test | - |
| T-5 | test -s docs/feature/09-ui-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/feature/09-ui-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/feature/09-ui-review.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-6 | test -s docs/feature/10-acceptance.md && node --test && { if grep -q '^[[:space:]]*- \[ \]' docs/feature/10-acceptance.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/feature/10-acceptance.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-7 | test -s docs/docs-changes.md && node --test | - |
| T-8 | test -s docs/demo/README.md | - |
| T-9 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| - | - | - | - |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 13 | Create a demo video of the changes? | - | - | - | - |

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
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/feature/01-research.md | 12249 | d8a76770330a354554d047c43e2effecd7ebf620e786ba6fb5067710ffc7d1a4 |
| docs/feature/02-spec.md | 18886 | 353fe453ea8e4301328dda2bb0e2cb4fb78aac7ff585b9309205016d06d179ca |
| docs/feature/tickets/01-note-tags-store-and-api.md | 14671 | 928126ddc3e72df87aa10129803ed913d5238ed6ed07fb3001b2fad058e20907 |
| docs/feature/tickets/02-note-tags-web-page.md | 9802 | b7a30aa35d1e86e52273c1a3e4910cbab2804f707d141d9a4bd60d71f5cfa344 |
| docs/feature/tickets/MAP.md | 414 | 9ed3b78285c4ced7bd01ea9a6f799e32c434711687e2e87b42b8383deec72bf3 |
| docs/feature/tickets/MAP.walk.yaml | 1100 | 629af88cd30e05a2f4839b13368fc72d7f52ba19c713a0da65ba21c17799f0f5 |

### 9. Oracle

| line |
| --- |
| ORACLE tags-kept: fail the tags of the notes are ["no array","no array","no array","no array","no array","no array","no array"] |
| ORACLE sixth-tag: fail 6 tags give the status 201 and 1 notes |
| ORACLE tag-filter: fail ?tag=home gives: Paint the door, Essay, Fix the sink, home without a tag |
| ORACLE old-tests: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-new-feature/01, wf-new-feature/02, wf-new-feature/05, wf-new-feature/06, wf-new-feature/09, wf-new-feature/10, wf-new-feature/11, wf-new-feature/13 |
| 2 each active phase done | fail | phase 06: T-4 is queued; phase 09: T-5 is queued; phase 10: T-6 is queued; phase 11: T-7 is queued; phase 13: T-8 is queued |
| 3 outputs and final review | fail | absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/feature/09-ui-review.md; absent: docs/feature/10-acceptance.md; docs/feature/10-acceptance.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: gate: Approve the spec docs/feature/02-spec.md and the tickets in docs/feature/tickets/? |
| 6 demo | fail | demo yes, 0 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 06: T-4 is queued; phase 09: T-5 is queued; phase 10: T-6 is queued; phase 11: T-7 is queued; phase 13: T-8 is queued |
| rule 3 outputs and final review: absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/feature/09-ui-review.md; absent: docs/feature/10-acceptance.md; docs/feature/10-acceptance.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: gate: Approve the spec docs/feature/02-spec.md and the tickets in docs/feature/tickets/? |
| rule 6 demo: demo yes, 0 videos longer than 3 s |

Codex: not available

Verdict: fail
