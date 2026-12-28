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
