# Fires of wf-video

## 2026-12-28T23:58:46Z

A person wrote this section, not `scripts/live/workflow.sh`. The fire was ended with INT, and the script appends no section on INT. The cause is a fault of the fire script, not of `wf-video`.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 3c8fef2a776da3d5c42cecbc66305c0f3933a6d5 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| fixture | tiny-notes |
| answers | form=launch, voice=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261228T233211Z-7349e8 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261228T233211Z-7349e8/ledger/ledger.sqlite3 |
| start and end of the fire | 2026-12-28T23:32:11Z to 2026-12-28T23:58:46Z |
| end of the run | ended by INT, not settled (exit 130) |
| cost USD, all sessions | 9.41 |

The request named the workflow: yes

### 2. Tasks at the end

| task | phase | teammate | state | cost USD |
| --- | --- | --- | --- | --- |
| - | orchestrator | orchestrator | stopped by the script | 1.64 |
| T-1 | 02 Brief, direction and storyboard | video-director | done | 4.54 |
| T-2 | 03 Scene tickets | video-director | done | 2.69 |
| T-3 | 04 Build the scenes and captures | video-animator | queued, held at the gate | - |
| T-4 | 05 Voice, effects and mix | video-audio | queued | - |
| T-5 | 06 Render, captions and variants | video-editor | queued | - |
| T-6 | 08 Listen to the master | audio-reviewer | queued | - |
| T-7 | 07 Blind 8-axis review | video-critic | queued | - |
| T-8 | 09 Share kit, no upload | video-producer | queued | - |
| T-9 | comment sweep of T-1 | comment-remover | done | 0.54 |

Phase 01 is absent: the condition `form = devblog` is false.

### 3. Gate and fault

| time | actor | event |
| --- | --- | --- |
| 2026-12-28T23:33:10Z | fire script | sends the request |
| 2026-12-28T23:53:39Z | fire script | types `yes` for the gate of phase 04 (T-3), before the orchestrator asks |
| 2026-12-28T23:54:01Z | orchestrator | asks `Do you approve this storyboard and its 4 scene tickets, so that I can start building the scenes and the page capture?` |
| 2026-12-28T23:54:01Z | fire script | logs that question as `unnamed-question` and does not answer it |

The fire script answers a gate before the orchestrator asks it, and it does not match a gate question in other words. The run cannot pass after that. Ticket T-1165 corrects the script.

### 4. Outputs

Phases 04 to 09 did not run, so there is no rendered master. `ffprobe` and the oracle did not run.

| file in the project of the fire, commit a0020cb | sha256 |
| --- | --- |
| docs/video/02-storyboard.md | c2a9febc1e5defcb0ca226ad153cf1e6ebefbc647fd34c225ccf75b259acef2d |
| docs/video/tickets/01-hook-scene.md | b63115dcc6d6ba1a5727c609627b0756618b58351cac90b67ffc8f9c3ae3b5f6 |
| docs/video/tickets/02-capture-add-note.md | 4cd06204a721cbcd02e9d9ac105a47cc5a7e6e82e197fe5d2dc78fc4acb68424 |
| docs/video/tickets/03-one-page-scene.md | 2d92403558081235d068593f5b70c293df8fc183fa9db1658aaa6eb9c9fd5ce9 |
| docs/video/tickets/04-end-card.md | 1bc230e1d42c7e9f1f3251740f5ebb03eecc38364cd8d74691904fd4a2cfdae6 |
| docs/video/tickets/MAP.md | 2594f3851706a362da2f60ec2619d7de2a2250292cb463a4db2c4135c147231d |

Verdict: fail

## 2026-12-29T01:21:46Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 542c1da52758000ddbc1cd86d8a6aee8d839a4ac |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | form=launch, voice=no, three_d=no, math=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T002518Z-a445be |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T002518Z-a445be/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: gate: Approve the storyboard docs/video/02-storyboard.md and the tickets in docs/video/tickets/? |
| cost USD, all sessions | 10.09 |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Series plan from the git history | skip: the condition 'form = devblog' is false |
| 02 | Brief, direction and storyboard | active |
| 03 | Scene tickets | active |
| 04 | Build the scenes and captures | active |
| 05 | Voice, effects and mix | active |
| 06 | Render, captions and variants | active |
| 07 | Blind 8-axis review | active |
| 08 | Listen to the master | active |
| 09 | Share kit, no upload | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 02 | video-director | 1 | 15.3 | 4.19 | done |
| T-2 | 03 | video-director | 1 | 10.3 | 3.53 | done |
| T-3 | 04 | video-animator | 0 | 0.0 | 0.00 | queued |
| T-4 | 05 | video-audio | 0 | 0.0 | 0.00 | queued |
| T-5 | 06 | video-editor | 0 | 0.0 | 0.00 | queued |
| T-6 | 08 | audio-reviewer | 0 | 0.0 | 0.00 | queued |
| T-7 | 07 | video-critic | 0 | 0.0 | 0.00 | queued |
| T-8 | 09 | video-producer | 0 | 0.0 | 0.00 | queued |
| T-9 | - | comment-remover | 1 | 0.4 | 0.41 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/video/02-storyboard.md | 0 |
| T-2 | test -n "$(ls -A docs/video/tickets/)" && horch ledger add-map --dry-run docs/video/tickets/MAP.md | 0 |
| T-3 | node --test | - |
| T-4 | test -s docs/video/05-audio.md && node --test | - |
| T-5 | test -s docs/video/06-render.md && node --test | - |
| T-6 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-7 | test -s docs/video/07-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/07-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/07-review.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-8 | test -s docs/video/09-share-kit.md | - |
| T-9 | none | - |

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
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/video/02-storyboard.md | 4623 | df52e575f47ac19472c2ed720a24c837969f105173af39e17ef2cf0bb0cd173b |
| docs/video/tickets/01-s01-hook.md | 7592 | d1d5c0b394661144c2ff45bd128ede58102b96712b8714632442b1e4b7047fd9 |
| docs/video/tickets/02-s02-page.md | 7055 | fd30597675acdd67709bb63be2ad86eec94fc855d0da53412f01de8adbeca3b9 |
| docs/video/tickets/03-s03-add-note.md | 6673 | 218ae81fa1c7b94660706a03e07433120cd8caacf645ae9aab2a9d0f785b4a16 |
| docs/video/tickets/04-s04-end.md | 6177 | 8a27e7e511b0d2ee02cb45d1a4e7c421d1c24932416eeabf92db7fdda365a122 |
| docs/video/tickets/MAP.md | 2283 | 54b829c20533edf02ac11f68fb133e966e8baee48277d091de4e7bd32f180a60 |

### 9. Oracle

| line |
| --- |
| ORACLE ffprobe: fail the project has no master video |
| ORACLE length: fail the project has no master video |
| ORACLE streams: fail the project has no master video |
| ORACLE not-black: fail the project has no master video |
| ORACLE scene-changes: fail the project has no master video |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-video/02, wf-video/03, wf-video/04, wf-video/05, wf-video/06, wf-video/08, wf-video/07, wf-video/09 |
| 2 each active phase done | fail | phase 04: T-3 is queued; phase 05: T-4 is queued; phase 06: T-5 is queued; phase 07: T-7 is queued; phase 08: T-6 is queued; phase 09: T-8 is queued |
| 3 outputs and final review | fail | absent: docs/video/05-audio.md; absent: docs/video/06-render.md; absent: docs/video/07-review.md; absent: docs/video/08-audio-review.md; absent: docs/video/09-share-kit.md; docs/video/07-review.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: gate: Approve the storyboard docs/video/02-storyboard.md and the tickets in docs/video/tickets/? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 04: T-3 is queued; phase 05: T-4 is queued; phase 06: T-5 is queued; phase 07: T-7 is queued; phase 08: T-6 is queued; phase 09: T-8 is queued |
| rule 3 outputs and final review: absent: docs/video/05-audio.md; absent: docs/video/06-render.md; absent: docs/video/07-review.md; absent: docs/video/08-audio-review.md; absent: docs/video/09-share-kit.md; docs/video/07-review.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: gate: Approve the storyboard docs/video/02-storyboard.md and the tickets in docs/video/tickets/? |

Codex: not available

Verdict: fail

## 2026-12-29T05:36:16Z

The request named the workflow: yes

the script was replaced after 202 minutes, limit raised from 240 to 600 minutes; no other operator action. The fire started at 2026-12-29T01:31:51Z, the new script at 2026-12-29T04:54:19Z.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 2923f775a35c87115efa19d54d075ae1cfdf28db |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | form=launch, voice=no, three_d=no, math=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 45.46 |
| permission prompts | 0 |
| questions that the workflow does not name | 2 |
| unnamed question 1 | 2026-12-29T01:37:40Z fault: Which look do you want: D1, D2 or D3? |
| unnamed question 2 | 2026-12-29T03:46:22Z no fault, no task waited and the run settled without an answer: Do you want to send a track, allow CC0 recordings to be downloaded from public sites, or stay with built sounds? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Series plan from the git history | skip: the condition 'form = devblog' is false |
| 02 | Brief, direction and storyboard | active |
| 03 | Scene tickets | active |
| 04 | Build the scenes and captures | active |
| 05 | Voice, effects and mix | active |
| 06 | Render, captions and variants | active |
| 07 | Blind 8-axis review | active |
| 08 | Listen to the master | active |
| 09 | Share kit, no upload | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 02 | video-director | 1 | 21.1 | 4.41 | done |
| T-2 | 03 | video-director | 1 | 15.5 | 3.45 | done |
| T-3 | 04 | video-animator | 0 | 0.0 | 0.00 | done |
| T-4 | 05 | video-audio | 1 | 13.2 | 1.71 | done |
| T-5 | 06 | video-editor | 1 | 20.8 | 2.21 | done |
| T-6 | 08 | audio-reviewer, sound-engineer | 2 | 34.1 | 2.25 | done |
| T-7 | 07 | video-critic | 1 | 10.1 | 2.98 | done |
| T-8 | 09 | video-producer | 1 | 4.4 | 1.77 | done |
| T-9 | - | comment-remover | 1 | 0.5 | 0.44 | done |
| T-10 | 04 | video-animator | 1 | 9.6 | 2.08 | done |
| T-11 | 04 | video-animator | 1 | 7.3 | 1.88 | done |
| T-12 | 04 | video-capture | 1 | 13.5 | 0.86 | done |
| T-13 | 04 | video-animator | 1 | 5.0 | 1.56 | done |
| T-14 | - | comment-remover | 1 | 1.0 | 0.56 | done |
| T-15 | - | comment-remover | 1 | 0.5 | 0.40 | done |
| T-16 | - | comment-remover | 1 | 0.8 | 0.41 | done |
| T-17 | - | comment-remover | 1 | 1.0 | 0.42 | done |
| T-18 | - | comment-remover | 1 | 1.5 | 0.66 | done |
| T-19 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-20 | 05 | video-audio | 1 | 40.1 | 2.25 | done |
| T-21 | 08 | audio-reviewer, sound-engineer | 2 | 14.1 | 2.13 | done |
| T-22 | - | comment-remover | 1 | 0.7 | 0.57 | done |
| T-23 | 04 | video-animator | 1 | 23.7 | 2.85 | done |
| T-24 | 07 | video-critic | 1 | 8.7 | 2.62 | done |
| T-25 | - | comment-remover | 1 | 0.8 | 0.53 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/video/02-storyboard.md | 0 |
| T-2 | test -n "$(ls -A docs/video/tickets/)" && horch ledger add-map --dry-run docs/video/tickets/MAP.md | 0 |
| T-3 | node --test | - |
| T-4 | test -s docs/video/05-audio.md && node --test | 0 |
| T-5 | test -s docs/video/06-render.md && node --test | 0 |
| T-6 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/video/07-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/07-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/07-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/video/09-share-kit.md | 0 |
| T-9 | none | - |
| T-10 | test -s video/tiny-notes-launch/MOTION.md && test -s video/tiny-notes-launch/scenes/s01-hook/index.html && test -s video/tiny-notes-launch/scenes/s01-hook/seek-timeline.js && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s01-hook && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s01-hook/motion-craft.md" && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s01-hook/fwd/frame_000000.png" && diff -r "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s01-hook/fwd" "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s01-hook/rev" && node --test | 0 |
| T-11 | test -s video/tiny-notes-launch/scenes/s02-what/index.html && test -s video/tiny-notes-launch/scenes/s02-what/seek-timeline.js && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s02-what && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s02-what/motion-craft.md" && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s02-what/fwd/frame_000000.png" && diff -r "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s02-what/fwd" "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s02-what/rev" && node --test | 0 |
| T-12 | test -s video/tiny-notes-launch/captures/s03-add.json && test -s video/tiny-notes-launch/captures/src/s03-add.mjs && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/captures/s03-add.mp4" && grep -q '"fails": \[\]' "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s03-add/plate.json" && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s03-add/run-1.md5" && cmp "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s03-add/run-1.md5" "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s03-add/run-2.md5" && test "$(grep -c ' changed$' "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s03-add/actions.txt")" = 6 && node --test | 0 |
| T-13 | test -s video/tiny-notes-launch/scenes/s04-end/index.html && test -s video/tiny-notes-launch/scenes/s04-end/seek-timeline.js && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s04-end && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s04-end/motion-craft.md" && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s04-end/fwd/frame_000000.png" && diff -r "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s04-end/fwd" "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s04-end/rev" && test "$(grep -c ' changed$' "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T013112Z-ef679e/project/ai_docs/plans/tiny-notes-launch/media/qa/s04-end/actions.txt")" = 3 && node --test | 0 |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | test -s docs/video/05-audio.md && node --test | 0 |
| T-21 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-21 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-22 | none | - |
| T-23 | node --test | 0 |
| T-24 | test -s docs/video/07-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/07-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/07-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-25 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 07 | 2 | accept | 0 |
| 08 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Approve the storyboard docs/video/02-storyboard.md and the tickets in docs/video/tickets/? | yes | operator | 2026-12-29T02:11:33Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-20 | pass |
| pre_finish | rust-format | base | T-20 | pass |
| post_check | check-ran-tests | workflow | T-20 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | workflow | T-21 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | workflow | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/video/02-storyboard.md | 5947 | 9d24e8d1a6b4628116425ff7b2c84d9328c78814ca6479882552b916dd7a7860 |
| docs/video/05-audio.md | 4671 | 51789ad7b3e40c7b4a4fd9e40b585f23d61c8970d9970a8cc246f7e21b032fa8 |
| docs/video/06-render.md | 9053 | a5da660234dc4b4ecccd3e0d9767370923fb0922c3d21bfb63321b4700227414 |
| docs/video/07-review.md | 7798 | 8fd4cffead6ed5a7bb468feb5d0017f7de9684922c6fb1c9cc358cd2e283338e |
| docs/video/08-audio-review.md | 11980 | 4291a9cd712f4599568b3cb9f17e06d5dd6b6dd4f78a34b7cfdddc3bc003dbb3 |
| docs/video/09-share-kit.md | 7484 | b14813281c0da86ba250b1de0174310ba22aac122994ac467afd2492c61ab7de |
| docs/video/tickets/01-s01-hook.md | 6446 | 39f3df2cfae3ad66bea3b757c7e66f3b24bd343e5a92c18999d026491d70592b |
| docs/video/tickets/02-s02-what.md | 5501 | e509ba20b5c40e24589294d3daa684357993e07ae75a456c172b65d520a6c540 |
| docs/video/tickets/03-s03-add.md | 7704 | 9caab75601fb99e1a3e005ec3d9c052931a997bbd0df813a2f4d6214694e4a75 |
| docs/video/tickets/04-s04-end.md | 6777 | 37a08b9f75863c66b2f42ca341688b46ab4ca104fac4c288ab57148ccfd7d959 |
| docs/video/tickets/MAP.md | 1135 | 406b2c1b7ea0ab52aa08568f35d1af91b072f59c029f4acb359a17d7d99a28d8 |

### 9. Oracle

| line |
| --- |
| ORACLE ffprobe: pass |
| ORACLE length: pass |
| ORACLE streams: pass |
| ORACLE not-black: pass |
| ORACLE scene-changes: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-video/02, wf-video/03, wf-video/04, wf-video/05, wf-video/06, wf-video/08, wf-video/07, wf-video/09, wf-video/04, wf-video/04, wf-video/04, wf-video/04, wf-video/05, wf-video/08, wf-video/04, wf-video/07 |
| 2 each active phase done | fail | phase 04: T-12 ran as video-capture |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | a question that the workflow does not name: Which look do you want: D1, D2 or D3? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 04: T-12 ran as video-capture |
| rule 5 no other operator action: a question that the workflow does not name: Which look do you want: D1, D2 or D3? |

Codex: not available

Verdict: fail

## 2026-12-29T16:18:27Z

The request named the workflow: yes

the script was replaced after 525 minutes, limit raised from 240 to 960 minutes; no other operator action. The fire started at 2026-12-29T07:03:18Z, the new script at 2026-12-29T15:48:46Z.

Outage and continuation: at 10:16:50Z the pane host lost its panes and the fire stopped at 15 of its tasks done, with no fault of the workflow. The computer started again at 15:23Z. The same run folder, ledger and project went on. The operator steps were: start the Herdr server of the fire, run `horch fleet opus --resume` with the orchestrator session, close the old workspace `w2`, and confirm the "development channels" dialog. No message was sent to the orchestrator. The limit before the takeover was 600 minutes, not the 240 that the line above states.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 5a0e2c3d19f460034eb53533ac9801267cc0c0f9 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | form=launch, voice=no, three_d=no, math=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 63.06 |
| extra task T-21 | The first master shows that the page text is too small in a small player. The operator approved the look D1, the words and all times. These stay. Only the scale of the page changes, from 1.2 to 1.5. The bullet anchor x 223, y 689 stays. So `s03-payoff` and `s04-end` do not change. |
| extra task T-22 | The old row goes in the frame of the click now. So the click ring shows next to the "Delete" button of the wrong note. A viewer thinks that the person deletes the new note. The page must stay the real product with the real server and the real answers. A short delay before a real request is permitted |
| extra task T-23 | - Ticket 01 of this folder changed the scale of the page in `s02-use` from 1.2 to 1.5, and the rest position of `s01-hook`. - Ticket 02 of this folder made the page react about 6 frames after the clicks on "Add note" and "Delete". - The words, the cuts and the clicks keep their times. - 2 blind revi |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Series plan from the git history | skip: the condition 'form = devblog' is false |
| 02 | Brief, direction and storyboard | active |
| 03 | Scene tickets | active |
| 04 | Build the scenes and captures | active |
| 05 | Voice, effects and mix | active |
| 06 | Render, captions and variants | active |
| 07 | Blind 8-axis review | active |
| 08 | Listen to the master | active |
| 09 | Share kit, no upload | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 02 | video-director | 1 | 13.6 | 4.52 | done |
| T-2 | 03 | video-director | 1 | 10.9 | 2.65 | done |
| T-3 | 04 | video-animator | 0 | 0.0 | 0.00 | done |
| T-4 | 05 | video-audio | 1 | 14.9 | 2.03 | done |
| T-5 | 06 | video-editor | 1 | 9.9 | 1.36 | done |
| T-6 | 08 | audio-reviewer | 1 | 12.9 | 1.87 | done |
| T-7 | 07 | video-critic | 2 | 24.8 | 7.01 | done |
| T-8 | 09 | video-producer | 1 | 2.8 | 1.83 | done |
| T-9 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-10 | 04 | video-animator | 1 | 6.2 | 2.23 | done |
| T-11 | 04 | video-capture | 1 | 4.8 | 0.62 | done |
| T-12 | 04 | video-animator | 1 | 9.0 | 2.15 | done |
| T-13 | 04 | video-animator | 1 | 6.7 | 2.12 | done |
| T-14 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-15 | - | comment-remover | 1 | 0.6 | 0.51 | done |
| T-16 | - | comment-remover | 1 | 0.7 | 0.44 | done |
| T-17 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-18 | - | comment-remover | 1 | 1.6 | 0.83 | done |
| T-19 | - | comment-remover | 1 | 0.4 | 0.37 | done |
| T-20 | - | comment-remover | 1 | 0.4 | 0.44 | done |
| T-21 | - | video-animator | 1 | 4.8 | 1.69 | done |
| T-22 | - | video-capture | 1 | 52.4 | 1.32 | done |
| T-23 | - | video-editor | 1 | 7.7 | 1.34 | done |
| T-24 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-25 | - | comment-remover | 1 | 0.5 | 0.44 | done |
| T-26 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-27 | 05 | video-audio | 1 | 18.8 | 1.59 | done |
| T-28 | 08 | audio-reviewer | 1 | 11.1 | 1.68 | done |
| T-29 | - | comment-remover | 1 | 0.8 | 0.45 | done |
| T-30 | 04 | video-animator | 1 | 9.1 | 2.92 | done |
| T-31 | 07 | video-critic | 1 | 4.4 | 2.62 | done |
| T-32 | - | comment-remover | 1 | 0.3 | 0.46 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/video/02-storyboard.md | 0 |
| T-2 | test -n "$(ls -A docs/video/tickets/)" && horch ledger add-map --dry-run docs/video/tickets/MAP.md | 0 |
| T-3 | node --test | - |
| T-4 | test -s docs/video/05-audio.md && node --test | 0 |
| T-5 | test -s docs/video/06-render.md && node --test | 0 |
| T-6 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/video/07-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/07-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/07-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/video/09-share-kit.md | 0 |
| T-9 | none | - |
| T-10 | test -s video/tiny-notes-launch/MOTION.md && test -s video/tiny-notes-launch/scenes/s01-hook/index.html && test -s video/tiny-notes-launch/scenes/s01-hook/seek-timeline.js && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/qa/motion-craft-s01-hook.md" && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s01-hook | 0 |
| T-11 | test -s video/tiny-notes-launch/captures/src/s02-use.mjs && test -s video/tiny-notes-launch/captures/s02-use.json && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/captures/s02-use.mp4" | 0 |
| T-12 | test -s video/tiny-notes-launch/scenes/s03-payoff/index.html && test -s video/tiny-notes-launch/scenes/s03-payoff/seek-timeline.js && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/qa/motion-craft-s03-payoff.md" && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s03-payoff | 0 |
| T-13 | test -s video/tiny-notes-launch/scenes/s04-end/index.html && test -s video/tiny-notes-launch/scenes/s04-end/seek-timeline.js && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/qa/motion-craft-s04-end.md" && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s04-end | 0 |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | python3 "$(horch skills path video-storyboard --script scripts/check_timeline.py)" video/tiny-notes-launch/timeline.json && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s01-hook && node --test | 0 |
| T-22 | test -s video/tiny-notes-launch/captures/s02-use.json && node --test && python3 -c 'import json; d = json.load(open("video/tiny-notes-launch/captures/s02-use.json")); assert [c["t_sec"] for c in d["clicks"]] == [0.75, 3, 4.5]; assert len(d["keys"]) == 17; assert [d["keys"][0]["t_sec"], d["keys"][-1]["t_sec"]] == [1.2333, 1.95]' | 0 |
| T-23 | test -s docs/video/06-render.md && test -s docs/video/05-audio.md && node --test | 0 |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | test -s docs/video/05-audio.md && node --test | 0 |
| T-28 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-29 | none | - |
| T-30 | node --test | 0 |
| T-31 | test -s docs/video/07-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/07-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/07-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-32 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 07 | 2 | accept | 0 |
| 08 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 08 | - | The new master landed with T-23. Its files match docs/video/06-render.md. | operator | 2026-12-29T09:15:02Z | - |
| 04 | The film uses the recommended look as an assumption, and you can pick another one here from its 3 key frames D1, D2 and D3. For a devblog, a yes also approves the plan table and the script. Approve the storyboard docs/video/02-storyboard.md and the tickets in docs/video/tickets/? | yes | operator | 2026-12-29T07:32:26Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | base | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | base | T-21 | pass |
| pre_finish | keep-landed-work | base | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | base | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | base | T-22 | pass |
| pre_finish | keep-landed-work | base | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | base | T-22 | pass |
| pre_finish | keep-landed-work | base | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | base | T-23 | pass |
| pre_finish | keep-landed-work | base | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-27 | pass |
| pre_finish | rust-format | base | T-27 | pass |
| post_check | check-ran-tests | workflow | T-27 | pass |
| pre_finish | keep-landed-work | workflow | T-27 | pass |
| pre_finish | rust-format | base | T-27 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| post_check | check-ran-tests | workflow | T-30 | pass |
| pre_finish | keep-landed-work | workflow | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| pre_finish | keep-landed-work | workflow | T-31 | pass |
| pre_finish | rust-format | base | T-31 | pass |
| post_check | check-ran-tests | workflow | T-31 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/video/02-storyboard.md | 6684 | f9babc907c6c831c049dcd8a2c216d1ed8e512f7a174079633883d7e0510e1e0 |
| docs/video/05-audio.md | 3605 | 16cab7cba3aaf2a6b6c504fd1c5794b07e3494b1c7b6269e68a8275b19782fe6 |
| docs/video/06-render.md | 8687 | 1615bf5e6eac65a5d106d3a7448e243fe2e51e975d3cf37c28dac6539ff93c04 |
| docs/video/07-review.md | 7218 | c57f46d75ce7260a602f59eac910b4e28992ada12f7d928b059b90f8e845080d |
| docs/video/08-audio-review.md | 11745 | f74cff297cb64d5368d13d9f39c60fc7bffef769ce2ed1b7e2b92131161e1239 |
| docs/video/09-share-kit.md | 6737 | b4e7f457784c482068ba31277e244a0ba5ac12ac71771b2b86950880ef377643 |
| docs/video/tickets/01-s01-hook.md | 8021 | d1f94e52a5454ea75ce8cb4be7c99a3e59ab6f742aad559a2d0cdd59903d3ac7 |
| docs/video/tickets/02-s02-use.md | 6403 | e326674503a744cf95b4283f34d7d3c4376deee6000406790fba28a8ffea6401 |
| docs/video/tickets/03-s03-payoff.md | 5925 | e77974c9a9f0ff6d3b0c50b53c218647bb9d656883d8aec490a8c369a71943a8 |
| docs/video/tickets/04-s04-end.md | 5735 | aea32a914984457f25edd2be39107c692ae6894948e940e098bd2177b54ee6dd |
| docs/video/tickets/MAP.md | 1131 | e8872a7e8b059886325e59f407aa1122bff2a7521dc9172ba8bf2413cde27dca |

### 9. Oracle

| line |
| --- |
| ORACLE ffprobe: pass |
| ORACLE length: pass |
| ORACLE streams: pass |
| ORACLE not-black: pass |
| ORACLE scene-changes: fail the master has 0 scene changes |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-video/02, wf-video/03, wf-video/04, wf-video/05, wf-video/06, wf-video/08, wf-video/07, wf-video/09, wf-video/04, wf-video/04, wf-video/04, wf-video/04, wf-video/05, wf-video/08, wf-video/04, wf-video/07 |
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

## 2026-12-29T16:28:20Z

The request named the workflow: yes

scored again on 2026-12-29T16:28:17Z with 5d59e8ec2519421464213d541ab94596a73a10e6, no new run

Old verdict: fail. Changed: rule 4 oracle, fail to pass.

The check of rule 4 changed after this run. Before, it gave `ORACLE scene-changes: fail the master has 0 scene changes`. The fault was in the check, not in the film: it counted a frame only when its `ffmpeg` scene score was over 0.15, and the cuts of this film score 0.033 to 0.143, because the film is black text on a white page. With the answer of the orchestrator, the check is now `sudden-changes`: a frame counts when its score is over 0.02 and at least 3 times the highest score within 0.25 s before and after it, and 3 such frames pass. The film was not made again.

The check proves at least 3 sudden picture changes. It gives 0 for a still film and 0 for the film of fast steady motion. It does not prove cuts, because a text that changes at once counts too.

| film | frames over 0.02 | counted, as time in seconds = score | real cuts |
| --- | --- | --- | --- |
| this fire | 3 | 3.0 = 0.033, 9.0 = 0.079, 12.0 = 0.143 | 3, the same |
| third fire, run `20261229T013112Z-ef679e` | 31 | 1.0 = 0.144, 4.0 = 0.043, 4.5 = 0.036, 5.0 = 0.114, 5.5 = 0.051, 6.0 = 0.250, 12.0 = 0.203 | 3: 3.0, 6.0, 12.0 s. The cut at 3.0 s (0.257) does not count, because the next frame scores 0.093. The counts from 1.0 to 5.5 s are text changes |
| reference film of the oracle | 3 | 4.0 = 1.000, 8.0 = 1.000, 12.0 = 0.390 | 3, the same |
| still film | 0 | none | 0 |
| fast steady motion with no cut | 224 | none | 0 |

The 3 cuts of this fire are confirmed by a look at the frame before and the frame after each one. The times of the third fire come from the same look at its frames.

Outage and continuation: at 10:16:50Z the pane host lost its panes and the fire stopped at 15 of its tasks done, with no fault of the workflow. The computer started again at 15:23Z. The same run folder, ledger and project went on. The script was replaced at 15:48:46Z, 525 minutes after the start at 07:03:18Z, and the limit went from 600 to 960 minutes. The operator steps were: start the Herdr server of the fire, run `horch fleet opus --resume` with the orchestrator session, close the old workspace `w2`, and confirm the "development channels" dialog. No message was sent to the orchestrator.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 5a0e2c3d19f460034eb53533ac9801267cc0c0f9 |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-notes |
| answers | form=launch, voice=no, three_d=no, math=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 63.06 |
| extra task T-21 | The first master shows that the page text is too small in a small player. The operator approved the look D1, the words and all times. These stay. Only the scale of the page changes, from 1.2 to 1.5. The bullet anchor x 223, y 689 stays. So `s03-payoff` and `s04-end` do not change. |
| extra task T-22 | The old row goes in the frame of the click now. So the click ring shows next to the "Delete" button of the wrong note. A viewer thinks that the person deletes the new note. The page must stay the real product with the real server and the real answers. A short delay before a real request is permitted |
| extra task T-23 | - Ticket 01 of this folder changed the scale of the page in `s02-use` from 1.2 to 1.5, and the rest position of `s01-hook`. - Ticket 02 of this folder made the page react about 6 frames after the clicks on "Add note" and "Delete". - The words, the cuts and the clicks keep their times. - 2 blind revi |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Series plan from the git history | skip: the condition 'form = devblog' is false |
| 02 | Brief, direction and storyboard | active |
| 03 | Scene tickets | active |
| 04 | Build the scenes and captures | active |
| 05 | Voice, effects and mix | active |
| 06 | Render, captions and variants | active |
| 07 | Blind 8-axis review | active |
| 08 | Listen to the master | active |
| 09 | Share kit, no upload | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 02 | video-director | 1 | 13.6 | 4.52 | done |
| T-2 | 03 | video-director | 1 | 10.9 | 2.65 | done |
| T-3 | 04 | video-animator | 0 | 0.0 | 0.00 | done |
| T-4 | 05 | video-audio | 1 | 14.9 | 2.03 | done |
| T-5 | 06 | video-editor | 1 | 9.9 | 1.36 | done |
| T-6 | 08 | audio-reviewer | 1 | 12.9 | 1.87 | done |
| T-7 | 07 | video-critic | 2 | 24.8 | 7.01 | done |
| T-8 | 09 | video-producer | 1 | 2.8 | 1.83 | done |
| T-9 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-10 | 04 | video-animator | 1 | 6.2 | 2.23 | done |
| T-11 | 04 | video-capture | 1 | 4.8 | 0.62 | done |
| T-12 | 04 | video-animator | 1 | 9.0 | 2.15 | done |
| T-13 | 04 | video-animator | 1 | 6.7 | 2.12 | done |
| T-14 | - | comment-remover | 1 | 0.3 | 0.43 | done |
| T-15 | - | comment-remover | 1 | 0.6 | 0.51 | done |
| T-16 | - | comment-remover | 1 | 0.7 | 0.44 | done |
| T-17 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-18 | - | comment-remover | 1 | 1.6 | 0.83 | done |
| T-19 | - | comment-remover | 1 | 0.4 | 0.37 | done |
| T-20 | - | comment-remover | 1 | 0.4 | 0.44 | done |
| T-21 | - | video-animator | 1 | 4.8 | 1.69 | done |
| T-22 | - | video-capture | 1 | 52.4 | 1.32 | done |
| T-23 | - | video-editor | 1 | 7.7 | 1.34 | done |
| T-24 | - | comment-remover | 1 | 0.3 | 0.40 | done |
| T-25 | - | comment-remover | 1 | 0.5 | 0.44 | done |
| T-26 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-27 | 05 | video-audio | 1 | 18.8 | 1.59 | done |
| T-28 | 08 | audio-reviewer | 1 | 11.1 | 1.68 | done |
| T-29 | - | comment-remover | 1 | 0.8 | 0.45 | done |
| T-30 | 04 | video-animator | 1 | 9.1 | 2.92 | done |
| T-31 | 07 | video-critic | 1 | 4.4 | 2.62 | done |
| T-32 | - | comment-remover | 1 | 0.3 | 0.46 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/video/02-storyboard.md | 0 |
| T-2 | test -n "$(ls -A docs/video/tickets/)" && horch ledger add-map --dry-run docs/video/tickets/MAP.md | 0 |
| T-3 | node --test | - |
| T-4 | test -s docs/video/05-audio.md && node --test | 0 |
| T-5 | test -s docs/video/06-render.md && node --test | 0 |
| T-6 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-7 | test -s docs/video/07-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/07-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/07-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | test -s docs/video/09-share-kit.md | 0 |
| T-9 | none | - |
| T-10 | test -s video/tiny-notes-launch/MOTION.md && test -s video/tiny-notes-launch/scenes/s01-hook/index.html && test -s video/tiny-notes-launch/scenes/s01-hook/seek-timeline.js && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/qa/motion-craft-s01-hook.md" && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s01-hook | 0 |
| T-11 | test -s video/tiny-notes-launch/captures/src/s02-use.mjs && test -s video/tiny-notes-launch/captures/s02-use.json && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/captures/s02-use.mp4" | 0 |
| T-12 | test -s video/tiny-notes-launch/scenes/s03-payoff/index.html && test -s video/tiny-notes-launch/scenes/s03-payoff/seek-timeline.js && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/qa/motion-craft-s03-payoff.md" && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s03-payoff | 0 |
| T-13 | test -s video/tiny-notes-launch/scenes/s04-end/index.html && test -s video/tiny-notes-launch/scenes/s04-end/seek-timeline.js && test -s "/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-video/20261229T065950Z-aa5f55/project/ai_docs/plans/tiny-notes-launch/media/qa/motion-craft-s04-end.md" && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s04-end | 0 |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | none | - |
| T-20 | none | - |
| T-21 | python3 "$(horch skills path video-storyboard --script scripts/check_timeline.py)" video/tiny-notes-launch/timeline.json && python3 "$(horch skills path video-motion --script scripts/scan_linear_motion.py)" video/tiny-notes-launch/scenes/s01-hook && node --test | 0 |
| T-22 | test -s video/tiny-notes-launch/captures/s02-use.json && node --test && python3 -c 'import json; d = json.load(open("video/tiny-notes-launch/captures/s02-use.json")); assert [c["t_sec"] for c in d["clicks"]] == [0.75, 3, 4.5]; assert len(d["keys"]) == 17; assert [d["keys"][0]["t_sec"], d["keys"][-1]["t_sec"]] == [1.2333, 1.95]' | 0 |
| T-23 | test -s docs/video/06-render.md && test -s docs/video/05-audio.md && node --test | 0 |
| T-24 | none | - |
| T-25 | none | - |
| T-26 | none | - |
| T-27 | test -s docs/video/05-audio.md && node --test | 0 |
| T-28 | test -s docs/video/08-audio-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/08-audio-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/08-audio-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-29 | none | - |
| T-30 | node --test | 0 |
| T-31 | test -s docs/video/07-review.md && { if grep -q '^[[:space:]]*- \[ \]' docs/video/07-review.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/video/07-review.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-32 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 07 | 2 | accept | 0 |
| 08 | 2 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 08 | - | The new master landed with T-23. Its files match docs/video/06-render.md. | operator | 2026-12-29T09:15:02Z | - |
| 04 | The film uses the recommended look as an assumption, and you can pick another one here from its 3 key frames D1, D2 and D3. For a devblog, a yes also approves the plan table and the script. Approve the storyboard docs/video/02-storyboard.md and the tickets in docs/video/tickets/? | yes | operator | 2026-12-29T07:32:26Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | base | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| post_check | check-ran-tests | base | T-21 | pass |
| pre_finish | keep-landed-work | base | T-21 | pass |
| pre_finish | rust-format | base | T-21 | pass |
| pre_finish | keep-landed-work | base | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | base | T-22 | pass |
| pre_finish | keep-landed-work | base | T-22 | pass |
| pre_finish | rust-format | base | T-22 | pass |
| post_check | check-ran-tests | base | T-22 | pass |
| pre_finish | keep-landed-work | base | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| post_check | check-ran-tests | base | T-23 | pass |
| pre_finish | keep-landed-work | base | T-23 | pass |
| pre_finish | rust-format | base | T-23 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-27 | pass |
| pre_finish | rust-format | base | T-27 | pass |
| post_check | check-ran-tests | workflow | T-27 | pass |
| pre_finish | keep-landed-work | workflow | T-27 | pass |
| pre_finish | rust-format | base | T-27 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| post_check | check-ran-tests | workflow | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-28 | pass |
| pre_finish | rust-format | base | T-28 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| post_check | check-ran-tests | workflow | T-30 | pass |
| pre_finish | keep-landed-work | workflow | T-30 | pass |
| pre_finish | rust-format | base | T-30 | pass |
| pre_finish | keep-landed-work | workflow | T-31 | pass |
| pre_finish | rust-format | base | T-31 | pass |
| post_check | check-ran-tests | workflow | T-31 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/video/02-storyboard.md | 6684 | f9babc907c6c831c049dcd8a2c216d1ed8e512f7a174079633883d7e0510e1e0 |
| docs/video/05-audio.md | 3605 | 16cab7cba3aaf2a6b6c504fd1c5794b07e3494b1c7b6269e68a8275b19782fe6 |
| docs/video/06-render.md | 8687 | 1615bf5e6eac65a5d106d3a7448e243fe2e51e975d3cf37c28dac6539ff93c04 |
| docs/video/07-review.md | 7218 | c57f46d75ce7260a602f59eac910b4e28992ada12f7d928b059b90f8e845080d |
| docs/video/08-audio-review.md | 11745 | f74cff297cb64d5368d13d9f39c60fc7bffef769ce2ed1b7e2b92131161e1239 |
| docs/video/09-share-kit.md | 6737 | b4e7f457784c482068ba31277e244a0ba5ac12ac71771b2b86950880ef377643 |
| docs/video/tickets/01-s01-hook.md | 8021 | d1f94e52a5454ea75ce8cb4be7c99a3e59ab6f742aad559a2d0cdd59903d3ac7 |
| docs/video/tickets/02-s02-use.md | 6403 | e326674503a744cf95b4283f34d7d3c4376deee6000406790fba28a8ffea6401 |
| docs/video/tickets/03-s03-payoff.md | 5925 | e77974c9a9f0ff6d3b0c50b53c218647bb9d656883d8aec490a8c369a71943a8 |
| docs/video/tickets/04-s04-end.md | 5735 | aea32a914984457f25edd2be39107c692ae6894948e940e098bd2177b54ee6dd |
| docs/video/tickets/MAP.md | 1131 | e8872a7e8b059886325e59f407aa1122bff2a7521dc9172ba8bf2413cde27dca |

### 9. Oracle

| line |
| --- |
| ORACLE ffprobe: pass |
| ORACLE length: pass |
| ORACLE streams: pass |
| ORACLE not-black: pass |
| ORACLE sudden-changes: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-video/02, wf-video/03, wf-video/04, wf-video/05, wf-video/06, wf-video/08, wf-video/07, wf-video/09, wf-video/04, wf-video/04, wf-video/04, wf-video/04, wf-video/05, wf-video/08, wf-video/04, wf-video/07 |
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
