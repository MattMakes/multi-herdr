# Fires of wf-unreal-game

## 2026-12-30T09:49:07Z

Reason: stopped by hand

Run folder with the raw logs: ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-unreal-game/20261230T092218Z-c68f19

Verdict: fail

## 2026-12-30T09:50:34Z

The request named the workflow: yes

scored again on 2026-12-30T09:49:22Z with 3db01b11da0c3df3f843cd645f93f797d08738a1, no new run

This record has no earlier section of this run.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 38e8250a82cef733769efebcbdd52208cd34a17b |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-unreal |
| answers | gas=no, multiplayer=no, ai=no, blender_assets=no |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-unreal-game/20261230T092218Z-c68f19 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-unreal-game/20261230T092218Z-c68f19/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | stopped by hand |
| cost USD, all sessions | 0.00 |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T09:24:53Z, names ai, blender_assets, gas, multiplayer: `wf-unreal-game` fits this request. I haven't created or queued anything yet, because the workflow asks 4 questions first. Your README answers one of them: - `gas=no`: the README says "It uses no plugin", and the Gameplay Ability System is a plugin. Your request and README don't clearly answer the |
| questions that the workflow does not name | 6 |
| unnamed question 1 | 2026-12-30T09:32:28Z fault: Do you want me to have a worker install the Metal Toolchain on this Mac with that command? |
| unnamed question 2 | 2026-12-30T09:34:46Z fault: Do you want me to have a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`? |
| unnamed question 3 | 2026-12-30T09:41:55Z fault: Should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`? |
| unnamed question 4 | 2026-12-30T09:42:51Z fault: The install question is still yours to answer: should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`? |
| unnamed question 5 | 2026-12-30T09:46:04Z fault: Should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`? |
| unnamed question 6 | 2026-12-30T09:48:06Z fault: May the T-9 worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Project context and module plan | active |
| 02 | Tickets | active |
| 03 | Meshes, LODs and collision from Blender | skip: the condition 'blender_assets = yes' is false |
| 04 | Build the gameplay C++ | active |
| 05 | Insights profile against the frame budget | active |
| 06 | Automation tests and a headless run | active |
| 07 | Packaged build, no upload | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | ue-tech-lead | 1 | 9.0 | 0.00 | done |
| T-2 | 02 | ticket-writer | 1 | 5.9 | 0.00 | done |
| T-3 | 04 | ue-gameplay-engineer | 0 | 0.0 | 0.00 | done |
| T-4 | 05 | ue-qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-5 | 06 | ue-qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-6 | 07 | ue-tools-engineer | 0 | 0.0 | 0.00 | queued |
| T-7 | 08 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-8 | - | comment-remover | 1 | 0.3 | 0.00 | done |
| T-9 | 04 | ue-tools-engineer | 1 | 7.0 | 0.00 | queued |
| T-10 | 04 | ue-gameplay-engineer | 0 | 0.0 | 0.00 | queued |
| T-11 | 04 | ue-ui-engineer | 0 | 0.0 | 0.00 | queued |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/ue/01-plan.md && test -s .agents/ue-project-context.md | 0 |
| T-1 | test -s docs/ue/01-plan.md && test -s .agents/ue-project-context.md | 0 |
| T-2 | test -n "$(ls -A docs/ue/tickets/)" && horch ledger add-map --dry-run docs/ue/tickets/MAP.md | 0 |
| T-2 | test -n "$(ls -A docs/ue/tickets/)" && horch ledger add-map --dry-run docs/ue/tickets/MAP.md | 0 |
| T-3 | sh scripts/check.sh | - |
| T-4 | test -s docs/ue/05-perf.md && { if grep -q '^[[:space:]]*- \[ \]' docs/ue/05-perf.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/ue/05-perf.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-5 | test -s docs/ue/06-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/ue/06-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/ue/06-tests.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-6 | test -s docs/ue/07-package.md | - |
| T-7 | test -s docs/docs-changes.md && sh scripts/check.sh | - |
| T-8 | none | - |
| T-9 | sh scripts/check.sh | - |
| T-10 | sh scripts/check.sh | - |
| T-11 | sh scripts/check.sh | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| - | - | - | - |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Approve the module plan docs/ue/01-plan.md and the tickets in docs/ue/tickets/? | yes | operator | 2026-12-30T09:41:47Z | - |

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
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| .agents/ue-project-context.md | 5739 | 3eb28f46ca13507da971f7aaf01caa9a4b7dcc9c29c758827d2c3c61d04c1de4 |
| docs/ue/01-plan.md | 17378 | fcefadacb43d147f3428f10dead643f59996478f08297b6658864b9e969d7491 |
| docs/ue/tickets/01-project-setup-scripts-and-score.md | 6922 | fb44b8d4457e14525e8f555cb03c40094f5c4e223ce5874e3030cad5fcc110cc |
| docs/ue/tickets/02-pickup-actor-and-placement.md | 6934 | 9fc04562bc2974d4c57e2b790399d555c280223157177498c5999309c8e69adb |
| docs/ue/tickets/03-score-widget-and-hud.md | 5536 | 4a578f2d6cc2712a966c372e84d36ba636f7d1893a39f60f5f62acee3bc05417 |
| docs/ue/tickets/MAP.md | 631 | d886f7084a59e875e3bb96dbfe847720174a9fb27106701bb8087074a51d27b5 |
| docs/ue/tickets/MAP.walk.yaml | 1189 | 77da82b60010ff9e07b168c3e5cf3d4e41b8c809879042ce89306ee7b4d72171 |

### 9. Oracle

| line |
| --- |
| ORACLE pickup-test: fail no automation report. No test name starts with TinyPickup.Pickup. |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-unreal-game/01, wf-unreal-game/02, wf-unreal-game/04, wf-unreal-game/05, wf-unreal-game/06, wf-unreal-game/07, wf-unreal-game/08, wf-unreal-game/04, wf-unreal-game/04, wf-unreal-game/04 |
| 2 each active phase done | fail | phase 04: T-9 is queued; phase 04: T-10 is queued; phase 04: T-11 is queued; phase 05: T-4 is queued; phase 06: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued |
| 3 outputs and final review | fail | absent: docs/docs-changes.md; absent: docs/ue/05-perf.md; absent: docs/ue/06-tests.md; absent: docs/ue/07-package.md; docs/ue/06-tests.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | a question that the workflow does not name: Do you want me to have a worker install the Metal Toolchain on this Mac with that command?; a question that the workflow does not name: Do you want me to have a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: Should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: The install question is still yours to answer: should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: Should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: May the T-9 worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`? |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 04: T-9 is queued; phase 04: T-10 is queued; phase 04: T-11 is queued; phase 05: T-4 is queued; phase 06: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued |
| rule 3 outputs and final review: absent: docs/docs-changes.md; absent: docs/ue/05-perf.md; absent: docs/ue/06-tests.md; absent: docs/ue/07-package.md; docs/ue/06-tests.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: a question that the workflow does not name: Do you want me to have a worker install the Metal Toolchain on this Mac with that command?; a question that the workflow does not name: Do you want me to have a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: Should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: The install question is still yours to answer: should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: Should a worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`?; a question that the workflow does not name: May the T-9 worker install the Metal Toolchain on this Mac by running `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -downloadComponent MetalToolchain`? |

Why this fire ended: the orchestrator of the fleet ended it at 09:49:04Z with the stop signal of the script, after a failed rule 5 and because this Mac has no Metal Toolchain of Xcode.

- The package run of ticket 01 (T-9, step 13) exits 1 without the toolchain. The teammate reported BLOCKED at 09:47:45Z. The profile (phase 05) and the package (phase 07) need it too.
- The orchestrator of the fire asked 6 times to install it. Nobody typed an answer into the fire. Only the operator may install it, and nothing was installed.
- The fire ran on commit 38e8250a8, which has no check for the toolchain. Commit 3db01b11d adds the check.
- The cost reads 0.00 because the script reads no cost of a fire that is stopped by hand.
- The oracle built the run branch and found no pickup test: only the plan and the tickets had landed.

Codex: not available

Verdict: fail
<<<<<<< HEAD

## 2026-12-30T22:19:19Z

Reason: stopped by hand

Run folder with the raw logs: ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-unreal-game/20261230T185723Z-421781

Verdict: fail

## 2026-12-30T22:21:50Z

The request named the workflow: yes

scored again on 2026-12-30T22:20:04Z with b1c9b56e704d7a45b72ab495d4c4cb20ca7aa2c9-dirty, no new run

This record has no earlier section of this run.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 3e28f17bfb5e835d378f67befd5249c31c1ceac2 |
| horch --version | horch 0.8.1 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-unreal |
| answers | gas=no, multiplayer=no, ai=no, blender_assets=no |
| folder of the raw logs | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-unreal-game/20261230T185723Z-421781 |
| path of the scratch ledger | ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-unreal-game/20261230T185723Z-421781/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 1000 |
| end of the run | stopped by hand |
| cost USD, all sessions | 39.69 |
| long command waited for 1 | 2026-12-30T21:17:34Z cd ~/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-unreal-game/20261230T185723Z-421781/project/.worktrees/T4-insights-profile-against-the-frame && PYTHONDONTWRITEBYTECODE=1 / |
| permission prompts | 0 |
| intake question 1 | 2026-12-30T19:00:40Z, names ai, blender_assets, gas, multiplayer: The workflow `wf-unreal-game` fits, and I haven't written or queued anything yet. It has 4 setup questions. README.md settles one: `gas=no`, because the project uses no plugin and the Gameplay Ability System is one. Your request and README.md don't state the other three: 1. **`multiplayer`**: Do 2 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Project context and module plan | active |
| 02 | Tickets | active |
| 03 | Meshes, LODs and collision from Blender | skip: the condition 'blender_assets = yes' is false |
| 04 | Build the gameplay C++ | active |
| 05 | Insights profile against the frame budget | active |
| 06 | Automation tests and a headless run | active |
| 07 | Packaged build, no upload | active |
| 08 | Update the user docs and the changelog | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | ue-tech-lead | 1 | 10.7 | 4.47 | done |
| T-2 | 02 | ticket-writer | 1 | 6.1 | 0.84 | done |
| T-3 | 04 | ue-gameplay-engineer | 0 | 0.0 | 0.00 | done |
| T-4 | 05 | ue-qa-engineer | 1 | 89.3 | 1.89 | queued |
| T-5 | 06 | ue-qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-6 | 07 | ue-tools-engineer | 0 | 0.0 | 0.00 | queued |
| T-7 | 08 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-8 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-9 | 04 | ue-gameplay-engineer | 1 | 44.1 | 4.45 | done |
| T-10 | 04 | ue-ui-engineer | 1 | 9.7 | 1.79 | done |
| T-11 | 04 | ue-gameplay-engineer | 1 | 33.3 | 3.55 | done |
| T-12 | - | comment-remover | 1 | 0.5 | 0.52 | done |
| T-13 | - | ue-code-reviewer | 1 | 2.8 | 1.50 | done |
| T-14 | - | codex-reviewer | 1 | 1.2 | 1.37 | done |
| T-15 | - | codex-reviewer | 1 | 0.8 | 1.31 | done |
| T-16 | - | comment-remover | 1 | 0.3 | 0.50 | done |
| T-17 | - | codex-reviewer-light | 1 | 0.9 | 1.16 | done |
| T-18 | - | codex-reviewer-light | 1 | 0.5 | 0.92 | done |
| T-19 | - | codex-reviewer-light | 1 | 0.8 | 1.24 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.38 | done |
| T-21 | - | ue-code-reviewer | 1 | 0.9 | 1.11 | done |
| T-22 | - | codex-reviewer | 1 | 0.7 | 1.04 | done |
| T-23 | - | codex-reviewer | 1 | 0.7 | 1.18 | done |
| T-24 | - | comment-remover | 1 | 0.3 | 0.46 | done |
| T-25 | - | ue-code-reviewer | 1 | 1.1 | 1.30 | done |
| T-26 | - | codex-reviewer | 1 | 0.7 | 1.13 | done |
| T-27 | - | codex-reviewer | 1 | 0.4 | 1.04 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/ue/01-plan.md && test -s .agents/ue-project-context.md | 0 |
| T-1 | test -s docs/ue/01-plan.md && test -s .agents/ue-project-context.md | 0 |
| T-2 | test -n "$(ls -A docs/ue/tickets/)" && horch ledger add-map --dry-run docs/ue/tickets/MAP.md | 0 |
| T-2 | test -n "$(ls -A docs/ue/tickets/)" && horch ledger add-map --dry-run docs/ue/tickets/MAP.md | 0 |
| T-3 | sh scripts/check.sh | - |
| T-4 | test -s docs/ue/05-perf.md && { if grep -q '^[[:space:]]*- \[ \]' docs/ue/05-perf.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/ue/05-perf.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-5 | test -s docs/ue/06-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/ue/06-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/ue/06-tests.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-6 | test -s docs/ue/07-package.md | - |
| T-7 | test -s docs/docs-changes.md && sh scripts/check.sh | - |
| T-8 | none | - |
| T-9 | sh scripts/check.sh | 0 |
| T-9 | sh scripts/check.sh | 0 |
| T-10 | sh scripts/check.sh | 0 |
| T-10 | sh scripts/check.sh | 0 |
| T-11 | sh scripts/check.sh | 0 |
| T-11 | sh scripts/check.sh | 0 |
| T-12 | none | - |
| T-13 | none | - |
| T-14 | none | - |
| T-15 | none | - |
| T-16 | none | - |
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

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| - | - | - | - |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 04 | Approve the module plan docs/ue/01-plan.md and the tickets in docs/ue/tickets/? | yes | operator | 2026-12-30T19:21:49Z | - |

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
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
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
| post_check | check-ran-tests | workflow | T-11 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| .agents/ue-project-context.md | 4836 | 66022813cef94abeda7db5a1e4d210d0b3b55efe887d7255ee600510436d4d39 |
| docs/ue/01-plan.md | 23697 | 0d5bfeba67901f46d840c69fd82f8aa4b84b3c848a3d6f8f5cded05106a79231 |
| docs/ue/tickets/01-project-setup-scripts-pickup-and-score.md | 8884 | 33599781a01fb50edb01158508f73ffe48962f981ff628c40822eefea8fc4f6c |
| docs/ue/tickets/02-score-widget.md | 4432 | 5e0ef746f168c59a1b58bf364c3c90fb504d3754175eca45b1f41b2f06863838 |
| docs/ue/tickets/03-hud-game-mode-and-level-start.md | 4969 | 01df37534a0647a97ccc732275442339f2a291eb682d122f6897b344447c8395 |
| docs/ue/tickets/MAP.md | 1027 | 35092024ecb93a14e412679442bc380772ec74ceabca4b54b08d47110f4dac39 |
| docs/ue/tickets/MAP.walk.yaml | 2131 | 2111705981a5a9b37e16b06ad38fbb05994ed595f6f99d3c2e518e76db28d10d |

### 9. Oracle

| line |
| --- |
| ORACLE pickup-test: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-unreal-game/01, wf-unreal-game/02, wf-unreal-game/04, wf-unreal-game/05, wf-unreal-game/06, wf-unreal-game/07, wf-unreal-game/08, wf-unreal-game/04, wf-unreal-game/04, wf-unreal-game/04 |
| 2 each active phase done | fail | phase 05: T-4 is queued; phase 06: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued |
| 3 outputs and final review | fail | absent: docs/docs-changes.md; absent: docs/ue/05-perf.md; absent: docs/ue/06-tests.md; absent: docs/ue/07-package.md; docs/ue/06-tests.md ends in '' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 05: T-4 is queued; phase 06: T-5 is queued; phase 07: T-6 is queued; phase 08: T-7 is queued |
| rule 3 outputs and final review: absent: docs/docs-changes.md; absent: docs/ue/05-perf.md; absent: docs/ue/06-tests.md; absent: docs/ue/07-package.md; docs/ue/06-tests.md ends in '' |


### By hand: why this fire is a fail

The verdict is read from the script and from the ledger of the fire. It stays a fail. 3 causes:

1. **A message box held a game run.** The T-11 worker started a windowed `-game` run at 20:22:14Z with no time limit and no `-unattended`. The panes of a fire hold no `DEVELOPER_DIR`, and `xcode-select` on this Mac names the Command Line Tools, so the editor build of the game showed `Xcode Not Found` and waited for a click. The log ends at the load of `MetalRHI`.
2. **Outside help.** On the order of the fleet orchestrator, the QA engineer stopped that 1 game process: TERM at 20:37:22Z (the game logged the exit request and could not act on it), KILL at 20:38:51Z. The worker then started the game again, with `-unattended` and `DEVELOPER_DIR` of its own accord, and phase 04 was done at 20:49Z. All that happened after 20:37Z is diagnosis only.
3. **A wait with no end.** Phase 05 waited for a quiet computer before it measured. Other fleets built on this computer, and all 12 measured attempts were marked contaminated. No `docs/ue/05-perf.md` was written. The worker's traces named 2 costs: the sky light capture pass every 16 frames, and the volumetric cloud pass.

### By hand: how it ran and ended

- Commit of the fire: `3e28f17bf`, which is the work of `968668ab0` plus 1 change: an `unreal` fire takes no `xcode` lock. An Apple fire ran at the same time.
- The script was started with `nice -n 15` and with `DEVELOPER_DIR` set. No pause.
- End: SIGINT to the fire script at 22:19:10Z, on the order of the fleet orchestrator, because the weekly Claude limit stood at 89 percent and rose from another session. Phases 05 to 08 were not done.
- After the end, no program of the fire ran.
- Cause 1 was not met before this fire, because the earlier fire stopped before a game run.
- Pass rule 5 reads `pass` in the table above, and that is wrong for this fire: the script does not see a signal to a process. The 2 signals of cause 2 are another operator action.
- Pass rule 4 reads `pass`: the pickup test of the oracle passes on the run branch. That says nothing about phases 05 to 08, which were not done.

### By hand: repairs after this fire

None of them ran in a fire. No agent has run the new texts.

- `c28114663`: phases 04 to 07 give each run of the editor or the game `-unattended`, a time limit and, where needed, `DEVELOPER_DIR`. Tried on a scratch copy of the game: with `DEVELOPER_DIR` the run made 2 screenshots in 49 seconds. Without it the run ended by itself with `Xcode Not Found`, and its exit code was 0.
- `b1c9b56e7`: the frame time phases of `wf-unreal-game`, `wf-godot-game` and `wf-game-overhaul` wait at most 10 minutes, measure a control and write `not judged, computer busy` in place of a pass.

Codex: not available

Verdict: fail
=======
>>>>>>> fleet/ecc-adoption
