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
