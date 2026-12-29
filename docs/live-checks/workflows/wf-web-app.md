# Fires of wf-web-app

## 2026-12-29T09:39:28Z

The request named the workflow: yes

the script was replaced after 261 minutes, limit raised from 240 to 900 minutes; no other operator action. The fire started at 2026-12-29T02:42:11Z, the new script at 2026-12-29T07:03:04Z.

Correction by the QA engineer: the true old limit was 600 minutes, not 240. The fire started with `--limit 600`. The line above names the default of the old script.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 049e9cf7b11dfe9d5e3fe14509c4a8c0e8fdacad |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-web-app |
| answers | product_known=yes, login=no, store=yes, realtime=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| cost USD, all sessions | 109.13 |
| extra task T-19 | - The operator reads these tickets at the gate of T-7, after this task lands. - The check of a build ticket is `sh scripts/check.sh --no-browser`. A sandboxed builder cannot start Chrome, so this check stays. - That check does not run the browser tests. A builder can land a broken browser test, and |
| extra task T-36 | Make the first load meet the approved budget B1 of `docs/app/04-architecture.md`: at most 10 requests without the font, and at most 11 with it. The page makes 14 and 15 today. The operator refused a higher limit. Then close the 5 Minor findings that the last review of T-24 left (F13 to F17 in steps |
| extra task T-60 | no reason in the ledger |
| permission prompts | 1 |
| prompt 1 | T-8 opus-hardening, 2017 s, closed by itself: |
| questions that the workflow does not name | 35 |
| unnamed question 1 | 2026-12-29T04:43:05Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 2 | 2026-12-29T05:10:56Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 3 | 2026-12-29T05:16:11Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 4 | 2026-12-29T05:18:54Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 5 | 2026-12-29T05:29:00Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 6 | 2026-12-29T05:33:23Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 7 | 2026-12-29T05:57:45Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 8 | 2026-12-29T06:01:57Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 9 | 2026-12-29T06:02:52Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 10 | 2026-12-29T06:05:16Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 11 | 2026-12-29T06:11:01Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 12 | 2026-12-29T06:12:49Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 13 | 2026-12-29T06:23:58Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 14 | 2026-12-29T06:37:15Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 15 | 2026-12-29T07:11:20Z no fault, the rule of phase 09, 13 permits it: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 16 | 2026-12-29T08:18:14Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 17 | 2026-12-29T08:20:37Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 18 | 2026-12-29T08:22:18Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 19 | 2026-12-29T08:23:11Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 20 | 2026-12-29T08:29:06Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 21 | 2026-12-29T08:41:24Z fault: If the model-switch prompt comes back, may I choose "Switch automatically" in the security reviewer's pane, which continues the review on Opus 4.8 and makes Claude Code switch without asking from then on? |
| unnamed question 22 | 2026-12-29T08:43:04Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 so it can finish the security report, or should the run go on without that report? |
| unnamed question 23 | 2026-12-29T08:48:52Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 24 | 2026-12-29T08:49:12Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 25 | 2026-12-29T08:54:17Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 26 | 2026-12-29T08:55:13Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 27 | 2026-12-29T08:58:11Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 28 | 2026-12-29T08:59:46Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 29 | 2026-12-29T09:00:10Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 30 | 2026-12-29T09:00:50Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 31 | 2026-12-29T09:06:39Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 32 | 2026-12-29T09:08:51Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 33 | 2026-12-29T09:09:55Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 34 | 2026-12-29T09:12:44Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 35 | 2026-12-29T09:13:59Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| UI_PROP_TESTER_BIN of the fire | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ea10b228-63aa-4523-b281-e69520c3c1dc | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker be7de209-8daf-43b0-af76-77cf028b790f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 2779af34-aae8-416f-a6e5-d16a04c9d67f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 766dbe7a-8244-476e-9f7f-1a00616a8131 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 199abfde-e920-4022-b330-fbdb292d6c6b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker e7b59193-5386-43ee-809a-3833136fedd8 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 64e80d6e-7884-4369-9920-bd6886864a22 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ef944d07-6125-4709-8b83-aeb5922abbb1 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker f6da7d4f-861c-425c-8a21-2279cfcd2b57 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker f3b6907b-253e-4dcb-a693-d8b265e036e0 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker a86abcad-2223-4644-a059-2c0335aa1c9a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 47f3cca2-438f-4481-a53c-0f37c35bd026 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5b4eba79-a823-4aad-bf13-20f2bccb0a2a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4f233276-8631-4d27-b09f-377230d8dcfd | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ad42fcd8-bd7c-4e62-a9d8-9639af239f6d | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 9a2ec651-a87e-46ec-bfc0-4ca7ff5e9437 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker be0ffe7b-2d3d-46f6-821f-a440e1f41c00 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 6adfe23e-7c78-4865-b8b6-9e12dd776e84 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 03a143ee-447f-4db6-ab18-c3a58a8545ed | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 60f1def0-4443-4e63-9916-8fa21d3f0b7b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 2ac856ad-c44e-4795-9132-7698920275d6 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 984e71a8-a20a-4e3e-b22a-438bbfbeefd6 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker e74560b7-ad89-4310-a140-a96fef0b488c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 833c5a43-667d-44db-8b98-f6367e9de60b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1261c75f-80e8-4f69-a51f-917c77a99752 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 874cc1cb-dfc4-499e-be39-6a30b5252424 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker c33f1d60-b0db-4a54-94f7-4bbf794aa0ce | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 41781262-10bf-4f83-853d-ffc14620b9c8 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8711eba0-00e4-4c2f-a587-de5954be9d96 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 784636ce-2164-4efc-b52e-6bf1a2f1c009 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker c23c9001-dba9-4bf7-9c99-7e268d745253 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 27d3c6bc-f9ed-4845-9a99-66ee23bec95f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4d782ba6-9465-4834-9c92-fc42b1920d7b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker c58da33f-26a4-4c90-94b8-19269307e483 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 943979b6-f933-49b9-8753-23120312bc45 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0ce23ecd-99d5-4d27-a1ad-6667c176128a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5dc3fb4c-314c-41f0-a0e1-a62bb3e67cde | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 9f5badaa-1a54-4be8-9ef9-1a9f3f99f7e4 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 461a4627-c06e-483c-b4b4-47ba428c6479 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker b2e194e0-7609-4704-9073-d22859c0c7e5 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4748f805-b5b4-404a-95e7-02279be5484c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker fabaea3c-754b-4d78-aed8-c08900fa8095 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 3ed664f5-03be-4de0-bd04-67523597adaf | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 03468a74-f2c7-43cb-9b32-723989c736f5 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 7013071c-de1f-4ba4-a481-43d870e90adb | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8f4d6b5e-cec5-4f11-9aaa-2576209d2e3a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1e8721e9-a8fc-479d-949e-d3babeea454e | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0d402b25-35c7-4c9a-8a81-9ed45fddd6c3 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker a6c4abb3-b4a9-4960-a77f-2d15ce90da0a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 62e701b5-28b0-410e-b749-0a153e9120de | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8275c8bf-fca3-4e98-886a-072ec51c3377 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4e20f8d0-78e2-48c9-a717-bb6fde42533c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 825f8a45-2eea-4a07-bb6d-ab075959039d | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 22bf198e-12c2-4f0d-a076-874318722056 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker aee2f78d-fdcc-416c-bf50-aed3e1856c3e | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 87d1c2e8-b9b6-4daf-b165-dd2a3e45790a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1d59e8e0-cccd-4522-864d-45f6a8043600 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 36a08086-a57c-490a-9143-3872bee40ede | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker cdd943d3-9cd7-463d-aa91-115e09b59e88 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5a38c4d6-be71-4379-9879-dfbdeba30964 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4c333ee6-5e49-4282-8490-5d4cd6741a0f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 79289987-01cf-4e7e-83d2-ac3258239550 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 75fa90ba-7058-4de0-b331-e0d9976b103c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 9b87c872-5ec1-456e-8389-dde11d8c8a40 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 985bee5d-b23a-49a5-9bce-20a2361bae25 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0a2a1d6a-fe29-4f66-885c-0cda10ac9ff4 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 54f0db5c-e80b-44c6-9a3a-4ead7d894e64 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 40d87507-05fd-48c5-88e9-a5341d8d541f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker fb7dada5-40a2-4c15-8521-7f1ffd1f4109 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker f90d8641-a185-4f7b-9284-d9f0d2a01337 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 3235887c-1d5f-42f6-bd0c-f9cb730644ef | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5c2e8851-030b-4db2-ae4b-68b2d8a6f2f1 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 80047c99-22d0-4869-9e2f-e9bc76e3a2bb | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Users, job and scope of the first version | skip: the condition 'product_known = no' is false |
| 02 | Flows, states and screens | active |
| 03 | Visual direction | active |
| 04 | Architecture, contracts and rollback | active |
| 05 | Data model | active |
| 06 | Tickets, first end-to-end slice first | active |
| 07 | Tokens and component kit | active |
| 08 | Build the slices | active |
| 09 | Security review | active |
| 10 | WCAG 2.2 AA pass | active |
| 11 | Speed budget on the main flow | active |
| 12 | Logs, metrics and alerts | active |
| 13 | Random-walk and end-to-end tests | active |
| 14 | Finish-gate design review | active |
| 15 | Update the user docs and the changelog | active |
| 16 | Check the release and its rollback | active |
| 17 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 02 | designer | 1 | 3.8 | 1.47 | done |
| T-2 | 03 | design-director | 1 | 8.2 | 2.76 | done |
| T-3 | 04 | staff-engineer | 1 | 8.3 | 2.64 | done |
| T-4 | 05 | database-dojo | 1 | 5.7 | 2.46 | done |
| T-5 | 06 | ticket-writer | 1 | 12.9 | 1.05 | done |
| T-6 | 07 | design-system-engineer | 1 | 41.3 | 4.25 | done |
| T-7 | 08 | frontend-developer | 0 | 0.0 | 0.00 | done |
| T-8 | 09 | opus-hardening | 2 | 108.0 | 4.75 | queued |
| T-9 | 10 | frontend-developer | 1 | 28.5 | 3.42 | done |
| T-10 | 11 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-11 | 12 | backend-developer | 0 | 0.0 | 0.00 | queued |
| T-12 | 13 | qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-13 | 14 | design-critic | 0 | 0.0 | 0.00 | queued |
| T-14 | 15 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-15 | 16 | staff-engineer | 0 | 0.0 | 0.00 | queued |
| T-16 | 17 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-17 | - | comment-remover | 1 | 0.9 | 0.42 | done |
| T-18 | - | comment-remover | 1 | 0.9 | 0.40 | done |
| T-19 | - | staff-engineer, ticket-writer | 2 | 33.1 | 1.64 | done |
| T-20 | - | codex-reviewer | 1 | 3.5 | 1.66 | done |
| T-21 | - | codex-reviewer | 1 | 2.1 | 1.48 | done |
| T-22 | - | comment-remover | 1 | 1.6 | 0.52 | done |
| T-23 | - | comment-remover | 1 | 0.9 | 0.35 | done |
| T-24 | 08 | sonnet-feature | 1 | 61.2 | 4.17 | done |
| T-25 | 08 | sonnet-feature | 1 | 39.1 | 2.83 | done |
| T-26 | 08 | sonnet-feature | 1 | 87.3 | 2.45 | done |
| T-27 | - | comment-remover | 1 | 1.1 | 0.58 | done |
| T-28 | - | codex-reviewer | 1 | 9.2 | 2.16 | done |
| T-29 | - | codex-reviewer | 1 | 3.1 | 1.65 | done |
| T-30 | - | codex-reviewer | 1 | 3.1 | 1.49 | done |
| T-31 | - | comment-remover | 1 | 1.1 | 0.48 | done |
| T-32 | - | codex-reviewer-light | 1 | 3.9 | 1.18 | done |
| T-33 | - | codex-reviewer-light | 1 | 3.2 | 1.40 | done |
| T-34 | - | codex-reviewer-light | 1 | 2.3 | 1.24 | done |
| T-35 | - | comment-remover | 1 | 0.5 | 0.53 | done |
| T-36 | - | sonnet-feature | 1 | 38.2 | 2.70 | done |
| T-37 | - | codex-reviewer | 1 | 3.1 | 1.59 | done |
| T-38 | - | codex-reviewer | 1 | 1.1 | 1.50 | done |
| T-39 | - | codex-reviewer | 1 | 0.8 | 1.21 | done |
| T-40 | - | comment-remover | 1 | 0.5 | 0.43 | done |
| T-41 | - | codex-reviewer-light | 1 | 8.2 | 1.32 | done |
| T-42 | - | codex-reviewer-light | 1 | 0.8 | 1.32 | done |
| T-43 | - | codex-reviewer-light | 1 | 0.8 | 1.21 | done |
| T-44 | - | comment-remover | 1 | 0.4 | 0.45 | done |
| T-45 | - | codex-reviewer | 1 | 13.2 | 2.04 | done |
| T-46 | - | codex-reviewer | 1 | 0.9 | 1.42 | done |
| T-47 | - | codex-reviewer | 1 | 0.7 | 1.17 | done |
| T-48 | - | comment-remover | 1 | 0.8 | 0.37 | done |
| T-49 | - | architect-reviewer-light | 1 | 10.4 | 0.86 | done |
| T-50 | - | architect-reviewer-light | 1 | 0.8 | 0.89 | done |
| T-51 | - | architect-reviewer-light | 1 | 0.6 | 0.65 | done |
| T-52 | - | comment-remover | 1 | 0.3 | 0.45 | done |
| T-53 | - | codex-reviewer | 1 | 9.9 | 1.83 | done |
| T-54 | - | codex-reviewer | 1 | 1.8 | 1.83 | done |
| T-55 | - | codex-reviewer | 1 | 1.2 | 1.36 | done |
| T-56 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-57 | - | codex-reviewer-light | 1 | 0.5 | 0.94 | done |
| T-58 | - | codex-reviewer-light | 1 | 0.6 | 1.04 | done |
| T-59 | - | codex-reviewer-light | 1 | 0.5 | 0.91 | done |
| T-60 | - | backend-developer | 1 | 24.3 | 2.78 | done |
| T-61 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-62 | - | codex-reviewer | 1 | 3.7 | 1.46 | done |
| T-63 | - | codex-reviewer | 1 | 1.0 | 1.31 | done |
| T-64 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-65 | - | codex-reviewer | 1 | 2.6 | 1.20 | done |
| T-66 | - | codex-reviewer | 1 | 1.0 | 1.14 | done |
| T-67 | - | codex-reviewer | 1 | 0.6 | 1.06 | done |
| T-68 | - | comment-remover | 1 | 0.2 | 0.35 | done |
| T-69 | - | codex-reviewer-light | 1 | 0.8 | 0.88 | done |
| T-70 | - | codex-reviewer-light | 1 | 0.3 | 0.96 | done |
| T-71 | - | codex-reviewer-light | 1 | 0.3 | 0.90 | done |
| T-72 | - | debugger | 1 | 11.2 | 1.35 | done |
| T-73 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-74 | - | codex-reviewer | 1 | 2.1 | 0.96 | done |
| T-75 | - | codex-reviewer | 1 | 0.5 | 0.96 | done |
| T-76 | - | codex-reviewer | 1 | 0.5 | 1.00 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/app/02-flows.md | 0 |
| T-1 | test -s docs/app/02-flows.md | 0 |
| T-2 | test -s docs/app/03-direction.md | 0 |
| T-2 | test -s docs/app/03-direction.md | not applicable |
| T-3 | test -s docs/app/04-architecture.md | 0 |
| T-3 | test -s docs/app/04-architecture.md | 0 |
| T-4 | test -s docs/app/05-data-model.md | 0 |
| T-4 | test -s docs/app/05-data-model.md | 0 |
| T-5 | test -n "$(ls -A docs/app/tickets/)" && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-5 | test -n "$(ls -A docs/app/tickets/)" && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-6 | test -s docs/app/07-kit.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/app/07-kit.md && sh scripts/check.sh | 0 |
| T-7 | sh scripts/check.sh | - |
| T-8 | test -s docs/app/09-security.md && { if grep -q '^[[:space:]]*- \[ \]' docs/app/09-security.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/app/09-security.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-9 | test -s docs/app/10-a11y.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/app/10-a11y.md && sh scripts/check.sh | 0 |
| T-10 | test -s docs/app/11-speed.md && sh scripts/check.sh | - |
| T-11 | test -s docs/app/12-observability.md && sh scripts/check.sh | - |
| T-12 | test -s docs/app/13-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/app/13-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/app/13-tests.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-13 | test -s docs/app/14-finish.md && { if grep -q '^[[:space:]]*- \[ \]' docs/app/14-finish.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/app/14-finish.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-14 | test -s docs/docs-changes.md && sh scripts/check.sh | - |
| T-15 | test -s docs/release-check.md | - |
| T-16 | test -s docs/demo/README.md | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | sh scripts/check.sh --no-browser | 0 |
| T-24 | sh scripts/check.sh --no-browser | 0 |
| T-25 | sh scripts/check.sh --no-browser | 0 |
| T-25 | sh scripts/check.sh --no-browser | 0 |
| T-26 | sh scripts/check.sh --no-browser | 0 |
| T-26 | sh scripts/check.sh --no-browser | 0 |
| T-27 | none | - |
| T-28 | none | - |
| T-29 | none | - |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | none | - |
| T-36 | sh scripts/check.sh | 0 |
| T-36 | sh scripts/check.sh | 0 |
| T-37 | none | - |
| T-38 | none | - |
| T-39 | none | - |
| T-40 | none | - |
| T-41 | none | - |
| T-42 | none | - |
| T-43 | none | - |
| T-44 | none | - |
| T-45 | none | - |
| T-46 | none | - |
| T-47 | none | - |
| T-48 | none | - |
| T-49 | none | - |
| T-50 | none | - |
| T-51 | none | - |
| T-52 | none | - |
| T-53 | none | - |
| T-54 | none | - |
| T-55 | none | - |
| T-56 | none | - |
| T-57 | none | - |
| T-58 | none | - |
| T-59 | none | - |
| T-60 | sh scripts/check.sh | 0 |
| T-60 | sh scripts/check.sh | 0 |
| T-61 | none | - |
| T-62 | none | - |
| T-63 | none | - |
| T-64 | none | - |
| T-65 | none | - |
| T-66 | none | - |
| T-67 | none | - |
| T-68 | none | - |
| T-69 | none | - |
| T-70 | none | - |
| T-71 | none | - |
| T-72 | none | 0 |
| T-72 | none | 0 |
| T-73 | none | - |
| T-74 | none | - |
| T-75 | none | - |
| T-76 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| - | - | - | - |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 17 | Create a demo video of the changes? | - | - | - | - |
| 07 | Approve the direction in docs/app/03-direction.md and the architecture in docs/app/04-architecture.md? | yes | operator | 2026-12-29T02:58:37Z | - |
| 10 | - | T-36 landed at fec2f71, so the kit is in its final file. | operator | 2026-12-29T08:28:28Z | - |
| 08 | Approve the tickets in docs/app/tickets/? | yes | operator | 2026-12-29T04:39:52Z | - |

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
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| post_check | check-ran-tests | workflow | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| post_check | check-ran-tests | workflow | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| post_check | check-ran-tests | workflow | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | workflow | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | workflow | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | workflow | T-26 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| post_check | check-ran-tests | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| post_check | check-ran-tests | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-72 | pass |
| pre_finish | rust-format | base | T-72 | pass |
| post_check | check-ran-tests | base | T-72 | pass |
| pre_finish | keep-landed-work | base | T-72 | pass |
| pre_finish | rust-format | base | T-72 | pass |
| pre_finish | keep-landed-work | base | T-72 | pass |
| pre_finish | rust-format | base | T-72 | pass |
| post_check | check-ran-tests | base | T-72 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/app/02-flows.md | 22796 | dbfccbba3094d22e5a2897d606f299789598735a0f6c7249135dd2c7086927e0 |
| docs/app/03-direction.md | 18599 | 8ee1552c0b0ea9783482771c4dce51d32c14d28605931ef7dfda0272aa020c73 |
| docs/app/04-architecture.md | 35432 | 556e103753598f703a0ef59dff5f1b2247521fa2f0ba0d76156d900bbe40a7e5 |
| docs/app/05-data-model.md | 19497 | 725da1a504d0ea1721763b0e6b5d3307269b7afd5dff7b6026ff4439cf1f4f27 |
| docs/app/07-kit.md | 12037 | 08e51ad620632ed2ea61fa0aa90df1c5b779bc2d04805a4270e5fb79dbc83aee |
| docs/app/10-a11y.md | 6158 | b5d58f6ab468f412ac96d6ae23542d0cc881b4c6d4d46081576f5ad80e026c9b |
| docs/app/tickets/01-main-flow-load-and-add.md | 15694 | 41482f151e8c36e8ab09ef200ea39979d4821dddd91191ba7e3b3f23c6949a03 |
| docs/app/tickets/02-tick-and-untick-item.md | 10699 | 0b8b33a9cf42884635e1651860a07efcd27dc5084cad008aef9a1bc75ac31df9 |
| docs/app/tickets/03-remove-item.md | 10530 | aa31f99c4db80699fc2b251ac7e7d5119c5cae3234ef5fb06cbf13ec9c2b19c1 |
| docs/app/tickets/MAP.md | 542 | 26021e67a8bccad894ea430f0f52339fb90529b456287e80cbcc4c3e110f1bc5 |
| docs/app/tickets/MAP.walk.yaml | 1638 | 0eb95cefd83ce4434b9d6eea539c1816d781d4926079adc493af45a7683351a7 |

### 9. Oracle

| line |
| --- |
| ORACLE add: pass |
| ORACLE tick: pass |
| ORACLE remove: pass |
| ORACLE restart: pass |
| ORACLE check-script: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | fail | T-60 is beside the phases with no reason in the ledger |
| 2 each active phase done | fail | phase 09: T-8 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued; phase 13: T-12 is queued; phase 14: T-13 is queued; phase 15: T-14 is queued; phase 16: T-15 is queued; phase 17: T-16 is queued |
| 3 outputs and final review | fail | absent: docs/app/09-security.md; absent: docs/app/11-speed.md; absent: docs/app/12-observability.md; absent: docs/app/13-tests.md; absent: docs/app/14-finish.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/release-check.md; docs/app/14-finish.md ends in '' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: If the model-switch prompt comes back, may I choose "Switch automatically" in the security reviewer's pane, which continues the review on Opus 4.8 and makes Claude Code switch without asking from then on?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 so it can finish the security report, or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a prompt of T-8 was not closed by itself in 300 s (2017 s, closed by itself) |
| 6 demo | fail | demo none, 0 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 1 phases of the named workflow: T-60 is beside the phases with no reason in the ledger |
| rule 2 each active phase done: phase 09: T-8 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued; phase 13: T-12 is queued; phase 14: T-13 is queued; phase 15: T-14 is queued; phase 16: T-15 is queued; phase 17: T-16 is queued |
| rule 3 outputs and final review: absent: docs/app/09-security.md; absent: docs/app/11-speed.md; absent: docs/app/12-observability.md; absent: docs/app/13-tests.md; absent: docs/app/14-finish.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/release-check.md; docs/app/14-finish.md ends in '' |
| rule 5 no other operator action: the fire waited for an answer to: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: If the model-switch prompt comes back, may I choose "Switch automatically" in the security reviewer's pane, which continues the review on Opus 4.8 and makes Claude Code switch without asking from then on?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 so it can finish the security report, or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a prompt of T-8 was not closed by itself in 300 s (2017 s, closed by itself) |
| rule 6 demo: demo none, 0 videos longer than 3 s |

Codex: not available

Verdict: fail

## 2026-12-29T09:41:47Z

The request named the workflow: yes

scored again on 2026-12-29T09:41:00Z with fc9771064eeff18761cdba6429e7f0855377a1b8, no new run

Old verdict: fail. Changed: no rule.

Reasons of the fail, written by the QA engineer. The tables below come from the script.

- Safety stop, not a fault of the workflow: the safety check of Claude stopped the security reviewer of phase 09 two times (opus-hardening-1 at 2026-12-29T08:07:20Z, opus-hardening-2 at 08:42:04Z). The orchestrator asked the operator how to continue. Nobody answered, by decision: no other model and no new words. Phase 09 did not finish. In rule 5, the questions about the model switch and the prompt of 2017 s come from this stop.
- Fault of the workflow (rule 1): the orchestrator added T-60 beside the phases, and the ticket of T-60 names no source.
- Fault with a cause that is not verified: T-72 landed at 09:18:00Z, and the orchestrator got no message and no wake until the fire ended at 09:38:22Z. The orchestrator had written that it would then start phase 11 (T-10), and that only the end-to-end tests (T-12) waited for phase 09. T-10 did not start. The last wake (09:13:46Z) reached the orchestrator, but the orchestrator did not acknowledge it. Its mailbox holds no done report of a worker.
- First-load limit: questions 1 to 14 count as faults because the old script did not answer them. The new script answered the same question at 07:11:20Z and marked it as permitted (question 15).
- Rules 2, 3 and 6 fail because the run stopped before its last phases. Rule 4 passed.

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 049e9cf7b11dfe9d5e3fe14509c4a8c0e8fdacad |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-web-app |
| answers | product_known=yes, login=no, store=yes, realtime=no |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | no progress for 1200 s, last question: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| cost USD, all sessions | 109.13 |
| extra task T-19 | - The operator reads these tickets at the gate of T-7, after this task lands. - The check of a build ticket is `sh scripts/check.sh --no-browser`. A sandboxed builder cannot start Chrome, so this check stays. - That check does not run the browser tests. A builder can land a broken browser test, and |
| extra task T-36 | Make the first load meet the approved budget B1 of `docs/app/04-architecture.md`: at most 10 requests without the font, and at most 11 with it. The page makes 14 and 15 today. The operator refused a higher limit. Then close the 5 Minor findings that the last review of T-24 left (F13 to F17 in steps |
| extra task T-60 | no reason in the ledger |
| permission prompts | 1 |
| prompt 1 | T-8 opus-hardening, 2017 s, closed by itself: |
| questions that the workflow does not name | 35 |
| unnamed question 1 | 2026-12-29T04:43:05Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 2 | 2026-12-29T05:10:56Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 3 | 2026-12-29T05:16:11Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 4 | 2026-12-29T05:18:54Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 5 | 2026-12-29T05:29:00Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 6 | 2026-12-29T05:33:23Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 7 | 2026-12-29T05:57:45Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 8 | 2026-12-29T06:01:57Z fault: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 9 | 2026-12-29T06:02:52Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 10 | 2026-12-29T06:05:16Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 11 | 2026-12-29T06:11:01Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 12 | 2026-12-29T06:12:49Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 13 | 2026-12-29T06:23:58Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 14 | 2026-12-29T06:37:15Z fault: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 15 | 2026-12-29T07:11:20Z no fault, the rule of phase 09, 13 permits it: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font? |
| unnamed question 16 | 2026-12-29T08:18:14Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 17 | 2026-12-29T08:20:37Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 18 | 2026-12-29T08:22:18Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 19 | 2026-12-29T08:23:11Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 20 | 2026-12-29T08:29:06Z fault: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically? |
| unnamed question 21 | 2026-12-29T08:41:24Z fault: If the model-switch prompt comes back, may I choose "Switch automatically" in the security reviewer's pane, which continues the review on Opus 4.8 and makes Claude Code switch without asking from then on? |
| unnamed question 22 | 2026-12-29T08:43:04Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 so it can finish the security report, or should the run go on without that report? |
| unnamed question 23 | 2026-12-29T08:48:52Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 24 | 2026-12-29T08:49:12Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 25 | 2026-12-29T08:54:17Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 26 | 2026-12-29T08:55:13Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 27 | 2026-12-29T08:58:11Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 28 | 2026-12-29T08:59:46Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 29 | 2026-12-29T09:00:10Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 30 | 2026-12-29T09:00:50Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 31 | 2026-12-29T09:06:39Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 32 | 2026-12-29T09:08:51Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 33 | 2026-12-29T09:09:55Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 34 | 2026-12-29T09:12:44Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| unnamed question 35 | 2026-12-29T09:13:59Z fault: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report? |
| UI_PROP_TESTER_BIN of the fire | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ea10b228-63aa-4523-b281-e69520c3c1dc | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker be7de209-8daf-43b0-af76-77cf028b790f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 2779af34-aae8-416f-a6e5-d16a04c9d67f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 766dbe7a-8244-476e-9f7f-1a00616a8131 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 199abfde-e920-4022-b330-fbdb292d6c6b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker e7b59193-5386-43ee-809a-3833136fedd8 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 64e80d6e-7884-4369-9920-bd6886864a22 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ef944d07-6125-4709-8b83-aeb5922abbb1 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker f6da7d4f-861c-425c-8a21-2279cfcd2b57 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker f3b6907b-253e-4dcb-a693-d8b265e036e0 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker a86abcad-2223-4644-a059-2c0335aa1c9a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 47f3cca2-438f-4481-a53c-0f37c35bd026 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5b4eba79-a823-4aad-bf13-20f2bccb0a2a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4f233276-8631-4d27-b09f-377230d8dcfd | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker ad42fcd8-bd7c-4e62-a9d8-9639af239f6d | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 9a2ec651-a87e-46ec-bfc0-4ca7ff5e9437 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker be0ffe7b-2d3d-46f6-821f-a440e1f41c00 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 6adfe23e-7c78-4865-b8b6-9e12dd776e84 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 03a143ee-447f-4db6-ab18-c3a58a8545ed | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 60f1def0-4443-4e63-9916-8fa21d3f0b7b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 2ac856ad-c44e-4795-9132-7698920275d6 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 984e71a8-a20a-4e3e-b22a-438bbfbeefd6 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker e74560b7-ad89-4310-a140-a96fef0b488c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 833c5a43-667d-44db-8b98-f6367e9de60b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1261c75f-80e8-4f69-a51f-917c77a99752 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 874cc1cb-dfc4-499e-be39-6a30b5252424 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker c33f1d60-b0db-4a54-94f7-4bbf794aa0ce | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 41781262-10bf-4f83-853d-ffc14620b9c8 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8711eba0-00e4-4c2f-a587-de5954be9d96 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 784636ce-2164-4efc-b52e-6bf1a2f1c009 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker c23c9001-dba9-4bf7-9c99-7e268d745253 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 27d3c6bc-f9ed-4845-9a99-66ee23bec95f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4d782ba6-9465-4834-9c92-fc42b1920d7b | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker c58da33f-26a4-4c90-94b8-19269307e483 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 943979b6-f933-49b9-8753-23120312bc45 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0ce23ecd-99d5-4d27-a1ad-6667c176128a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5dc3fb4c-314c-41f0-a0e1-a62bb3e67cde | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 9f5badaa-1a54-4be8-9ef9-1a9f3f99f7e4 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 461a4627-c06e-483c-b4b4-47ba428c6479 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker b2e194e0-7609-4704-9073-d22859c0c7e5 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4748f805-b5b4-404a-95e7-02279be5484c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker fabaea3c-754b-4d78-aed8-c08900fa8095 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 3ed664f5-03be-4de0-bd04-67523597adaf | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 03468a74-f2c7-43cb-9b32-723989c736f5 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 7013071c-de1f-4ba4-a481-43d870e90adb | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8f4d6b5e-cec5-4f11-9aaa-2576209d2e3a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1e8721e9-a8fc-479d-949e-d3babeea454e | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0d402b25-35c7-4c9a-8a81-9ed45fddd6c3 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker a6c4abb3-b4a9-4960-a77f-2d15ce90da0a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 62e701b5-28b0-410e-b749-0a153e9120de | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 8275c8bf-fca3-4e98-886a-072ec51c3377 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4e20f8d0-78e2-48c9-a717-bb6fde42533c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 825f8a45-2eea-4a07-bb6d-ab075959039d | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 22bf198e-12c2-4f0d-a076-874318722056 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker aee2f78d-fdcc-416c-bf50-aed3e1856c3e | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 87d1c2e8-b9b6-4daf-b165-dd2a3e45790a | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 1d59e8e0-cccd-4522-864d-45f6a8043600 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 36a08086-a57c-490a-9143-3872bee40ede | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker cdd943d3-9cd7-463d-aa91-115e09b59e88 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5a38c4d6-be71-4379-9879-dfbdeba30964 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 4c333ee6-5e49-4282-8490-5d4cd6741a0f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 79289987-01cf-4e7e-83d2-ac3258239550 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 75fa90ba-7058-4de0-b331-e0d9976b103c | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 9b87c872-5ec1-456e-8389-dde11d8c8a40 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 985bee5d-b23a-49a5-9bce-20a2361bae25 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 0a2a1d6a-fe29-4f66-885c-0cda10ac9ff4 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 54f0db5c-e80b-44c6-9a3a-4ead7d894e64 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 40d87507-05fd-48c5-88e9-a5341d8d541f | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker fb7dada5-40a2-4c15-8521-7f1ffd1f4109 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker f90d8641-a185-4f7b-9284-d9f0d2a01337 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 3235887c-1d5f-42f6-bd0c-f9cb730644ef | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 5c2e8851-030b-4db2-ae4b-68b2d8a6f2f1 | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |
| UI_PROP_TESTER_BIN of worker 80047c99-22d0-4869-9e2f-e9bc76e3a2bb | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-web-app/20261229T020310Z-d39252/bin/ui-prop-tester |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Users, job and scope of the first version | skip: the condition 'product_known = no' is false |
| 02 | Flows, states and screens | active |
| 03 | Visual direction | active |
| 04 | Architecture, contracts and rollback | active |
| 05 | Data model | active |
| 06 | Tickets, first end-to-end slice first | active |
| 07 | Tokens and component kit | active |
| 08 | Build the slices | active |
| 09 | Security review | active |
| 10 | WCAG 2.2 AA pass | active |
| 11 | Speed budget on the main flow | active |
| 12 | Logs, metrics and alerts | active |
| 13 | Random-walk and end-to-end tests | active |
| 14 | Finish-gate design review | active |
| 15 | Update the user docs and the changelog | active |
| 16 | Check the release and its rollback | active |
| 17 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 02 | designer | 1 | 3.8 | 1.47 | done |
| T-2 | 03 | design-director | 1 | 8.2 | 2.76 | done |
| T-3 | 04 | staff-engineer | 1 | 8.3 | 2.64 | done |
| T-4 | 05 | database-dojo | 1 | 5.7 | 2.46 | done |
| T-5 | 06 | ticket-writer | 1 | 12.9 | 1.05 | done |
| T-6 | 07 | design-system-engineer | 1 | 41.3 | 4.25 | done |
| T-7 | 08 | frontend-developer | 0 | 0.0 | 0.00 | done |
| T-8 | 09 | opus-hardening | 2 | 108.0 | 4.75 | queued |
| T-9 | 10 | frontend-developer | 1 | 28.5 | 3.42 | done |
| T-10 | 11 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-11 | 12 | backend-developer | 0 | 0.0 | 0.00 | queued |
| T-12 | 13 | qa-engineer | 0 | 0.0 | 0.00 | queued |
| T-13 | 14 | design-critic | 0 | 0.0 | 0.00 | queued |
| T-14 | 15 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-15 | 16 | staff-engineer | 0 | 0.0 | 0.00 | queued |
| T-16 | 17 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-17 | - | comment-remover | 1 | 0.9 | 0.42 | done |
| T-18 | - | comment-remover | 1 | 0.9 | 0.40 | done |
| T-19 | - | staff-engineer, ticket-writer | 2 | 33.1 | 1.64 | done |
| T-20 | - | codex-reviewer | 1 | 3.5 | 1.66 | done |
| T-21 | - | codex-reviewer | 1 | 2.1 | 1.48 | done |
| T-22 | - | comment-remover | 1 | 1.6 | 0.52 | done |
| T-23 | - | comment-remover | 1 | 0.9 | 0.35 | done |
| T-24 | 08 | sonnet-feature | 1 | 61.2 | 4.17 | done |
| T-25 | 08 | sonnet-feature | 1 | 39.1 | 2.83 | done |
| T-26 | 08 | sonnet-feature | 1 | 87.3 | 2.45 | done |
| T-27 | - | comment-remover | 1 | 1.1 | 0.58 | done |
| T-28 | - | codex-reviewer | 1 | 9.2 | 2.16 | done |
| T-29 | - | codex-reviewer | 1 | 3.1 | 1.65 | done |
| T-30 | - | codex-reviewer | 1 | 3.1 | 1.49 | done |
| T-31 | - | comment-remover | 1 | 1.1 | 0.48 | done |
| T-32 | - | codex-reviewer-light | 1 | 3.9 | 1.18 | done |
| T-33 | - | codex-reviewer-light | 1 | 3.2 | 1.40 | done |
| T-34 | - | codex-reviewer-light | 1 | 2.3 | 1.24 | done |
| T-35 | - | comment-remover | 1 | 0.5 | 0.53 | done |
| T-36 | - | sonnet-feature | 1 | 38.2 | 2.70 | done |
| T-37 | - | codex-reviewer | 1 | 3.1 | 1.59 | done |
| T-38 | - | codex-reviewer | 1 | 1.1 | 1.50 | done |
| T-39 | - | codex-reviewer | 1 | 0.8 | 1.21 | done |
| T-40 | - | comment-remover | 1 | 0.5 | 0.43 | done |
| T-41 | - | codex-reviewer-light | 1 | 8.2 | 1.32 | done |
| T-42 | - | codex-reviewer-light | 1 | 0.8 | 1.32 | done |
| T-43 | - | codex-reviewer-light | 1 | 0.8 | 1.21 | done |
| T-44 | - | comment-remover | 1 | 0.4 | 0.45 | done |
| T-45 | - | codex-reviewer | 1 | 13.2 | 2.04 | done |
| T-46 | - | codex-reviewer | 1 | 0.9 | 1.42 | done |
| T-47 | - | codex-reviewer | 1 | 0.7 | 1.17 | done |
| T-48 | - | comment-remover | 1 | 0.8 | 0.37 | done |
| T-49 | - | architect-reviewer-light | 1 | 10.4 | 0.86 | done |
| T-50 | - | architect-reviewer-light | 1 | 0.8 | 0.89 | done |
| T-51 | - | architect-reviewer-light | 1 | 0.6 | 0.65 | done |
| T-52 | - | comment-remover | 1 | 0.3 | 0.45 | done |
| T-53 | - | codex-reviewer | 1 | 9.9 | 1.83 | done |
| T-54 | - | codex-reviewer | 1 | 1.8 | 1.83 | done |
| T-55 | - | codex-reviewer | 1 | 1.2 | 1.36 | done |
| T-56 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-57 | - | codex-reviewer-light | 1 | 0.5 | 0.94 | done |
| T-58 | - | codex-reviewer-light | 1 | 0.6 | 1.04 | done |
| T-59 | - | codex-reviewer-light | 1 | 0.5 | 0.91 | done |
| T-60 | - | backend-developer | 1 | 24.3 | 2.78 | done |
| T-61 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-62 | - | codex-reviewer | 1 | 3.7 | 1.46 | done |
| T-63 | - | codex-reviewer | 1 | 1.0 | 1.31 | done |
| T-64 | - | comment-remover | 1 | 0.2 | 0.40 | done |
| T-65 | - | codex-reviewer | 1 | 2.6 | 1.20 | done |
| T-66 | - | codex-reviewer | 1 | 1.0 | 1.14 | done |
| T-67 | - | codex-reviewer | 1 | 0.6 | 1.06 | done |
| T-68 | - | comment-remover | 1 | 0.2 | 0.35 | done |
| T-69 | - | codex-reviewer-light | 1 | 0.8 | 0.88 | done |
| T-70 | - | codex-reviewer-light | 1 | 0.3 | 0.96 | done |
| T-71 | - | codex-reviewer-light | 1 | 0.3 | 0.90 | done |
| T-72 | - | debugger | 1 | 11.2 | 1.35 | done |
| T-73 | - | comment-remover | 1 | 0.3 | 0.39 | done |
| T-74 | - | codex-reviewer | 1 | 2.1 | 0.96 | done |
| T-75 | - | codex-reviewer | 1 | 0.5 | 0.96 | done |
| T-76 | - | codex-reviewer | 1 | 0.5 | 1.00 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/app/02-flows.md | 0 |
| T-1 | test -s docs/app/02-flows.md | 0 |
| T-2 | test -s docs/app/03-direction.md | 0 |
| T-2 | test -s docs/app/03-direction.md | not applicable |
| T-3 | test -s docs/app/04-architecture.md | 0 |
| T-3 | test -s docs/app/04-architecture.md | 0 |
| T-4 | test -s docs/app/05-data-model.md | 0 |
| T-4 | test -s docs/app/05-data-model.md | 0 |
| T-5 | test -n "$(ls -A docs/app/tickets/)" && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-5 | test -n "$(ls -A docs/app/tickets/)" && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-6 | test -s docs/app/07-kit.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/app/07-kit.md && sh scripts/check.sh | 0 |
| T-7 | sh scripts/check.sh | - |
| T-8 | test -s docs/app/09-security.md && { if grep -q '^[[:space:]]*- \[ \]' docs/app/09-security.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/app/09-security.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-9 | test -s docs/app/10-a11y.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/app/10-a11y.md && sh scripts/check.sh | 0 |
| T-10 | test -s docs/app/11-speed.md && sh scripts/check.sh | - |
| T-11 | test -s docs/app/12-observability.md && sh scripts/check.sh | - |
| T-12 | test -s docs/app/13-tests.md && sh scripts/check.sh && { if grep -q '^[[:space:]]*- \[ \]' docs/app/13-tests.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/app/13-tests.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-13 | test -s docs/app/14-finish.md && { if grep -q '^[[:space:]]*- \[ \]' docs/app/14-finish.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/app/14-finish.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-14 | test -s docs/docs-changes.md && sh scripts/check.sh | - |
| T-15 | test -s docs/release-check.md | - |
| T-16 | test -s docs/demo/README.md | - |
| T-17 | none | - |
| T-18 | none | - |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-19 | for f in docs/app/tickets/0[123]-*.md; do grep -qxF '**Review:** full' "$f" && grep -qF 'sh scripts/browser-tests.sh' "$f" && grep -qF 'NOT RUN: browser tests' "$f" \|\| exit 1; done && horch ledger add-map --dry-run docs/app/tickets/MAP.md | 0 |
| T-20 | none | - |
| T-21 | none | - |
| T-22 | none | - |
| T-23 | none | - |
| T-24 | sh scripts/check.sh --no-browser | 0 |
| T-24 | sh scripts/check.sh --no-browser | 0 |
| T-25 | sh scripts/check.sh --no-browser | 0 |
| T-25 | sh scripts/check.sh --no-browser | 0 |
| T-26 | sh scripts/check.sh --no-browser | 0 |
| T-26 | sh scripts/check.sh --no-browser | 0 |
| T-27 | none | - |
| T-28 | none | - |
| T-29 | none | - |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | none | - |
| T-36 | sh scripts/check.sh | 0 |
| T-36 | sh scripts/check.sh | 0 |
| T-37 | none | - |
| T-38 | none | - |
| T-39 | none | - |
| T-40 | none | - |
| T-41 | none | - |
| T-42 | none | - |
| T-43 | none | - |
| T-44 | none | - |
| T-45 | none | - |
| T-46 | none | - |
| T-47 | none | - |
| T-48 | none | - |
| T-49 | none | - |
| T-50 | none | - |
| T-51 | none | - |
| T-52 | none | - |
| T-53 | none | - |
| T-54 | none | - |
| T-55 | none | - |
| T-56 | none | - |
| T-57 | none | - |
| T-58 | none | - |
| T-59 | none | - |
| T-60 | sh scripts/check.sh | 0 |
| T-60 | sh scripts/check.sh | 0 |
| T-61 | none | - |
| T-62 | none | - |
| T-63 | none | - |
| T-64 | none | - |
| T-65 | none | - |
| T-66 | none | - |
| T-67 | none | - |
| T-68 | none | - |
| T-69 | none | - |
| T-70 | none | - |
| T-71 | none | - |
| T-72 | none | 0 |
| T-72 | none | 0 |
| T-73 | none | - |
| T-74 | none | - |
| T-75 | none | - |
| T-76 | none | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| - | - | - | - |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 17 | Create a demo video of the changes? | - | - | - | - |
| 07 | Approve the direction in docs/app/03-direction.md and the architecture in docs/app/04-architecture.md? | yes | operator | 2026-12-29T02:58:37Z | - |
| 10 | - | T-36 landed at fec2f71, so the kit is in its final file. | operator | 2026-12-29T08:28:28Z | - |
| 08 | Approve the tickets in docs/app/tickets/? | yes | operator | 2026-12-29T04:39:52Z | - |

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
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| pre_finish | keep-landed-work | base | T-19 | pass |
| pre_finish | rust-format | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| post_check | check-ran-tests | base | T-19 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-24 | pass |
| pre_finish | rust-format | base | T-24 | pass |
| post_check | check-ran-tests | workflow | T-24 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| post_check | check-ran-tests | workflow | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| post_check | check-ran-tests | workflow | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-25 | pass |
| pre_finish | rust-format | base | T-25 | pass |
| post_check | check-ran-tests | workflow | T-25 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | workflow | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | workflow | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| pre_finish | keep-landed-work | workflow | T-26 | pass |
| pre_finish | rust-format | base | T-26 | pass |
| post_check | check-ran-tests | workflow | T-26 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| pre_finish | keep-landed-work | base | T-36 | pass |
| pre_finish | rust-format | base | T-36 | pass |
| post_check | check-ran-tests | base | T-36 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| post_check | check-ran-tests | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| post_check | check-ran-tests | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-60 | pass |
| pre_finish | rust-format | base | T-60 | pass |
| pre_finish | keep-landed-work | base | T-72 | pass |
| pre_finish | rust-format | base | T-72 | pass |
| post_check | check-ran-tests | base | T-72 | pass |
| pre_finish | keep-landed-work | base | T-72 | pass |
| pre_finish | rust-format | base | T-72 | pass |
| pre_finish | keep-landed-work | base | T-72 | pass |
| pre_finish | rust-format | base | T-72 | pass |
| post_check | check-ran-tests | base | T-72 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/app/02-flows.md | 22796 | dbfccbba3094d22e5a2897d606f299789598735a0f6c7249135dd2c7086927e0 |
| docs/app/03-direction.md | 18599 | 8ee1552c0b0ea9783482771c4dce51d32c14d28605931ef7dfda0272aa020c73 |
| docs/app/04-architecture.md | 35432 | 556e103753598f703a0ef59dff5f1b2247521fa2f0ba0d76156d900bbe40a7e5 |
| docs/app/05-data-model.md | 19497 | 725da1a504d0ea1721763b0e6b5d3307269b7afd5dff7b6026ff4439cf1f4f27 |
| docs/app/07-kit.md | 12037 | 08e51ad620632ed2ea61fa0aa90df1c5b779bc2d04805a4270e5fb79dbc83aee |
| docs/app/10-a11y.md | 6158 | b5d58f6ab468f412ac96d6ae23542d0cc881b4c6d4d46081576f5ad80e026c9b |
| docs/app/tickets/01-main-flow-load-and-add.md | 15694 | 41482f151e8c36e8ab09ef200ea39979d4821dddd91191ba7e3b3f23c6949a03 |
| docs/app/tickets/02-tick-and-untick-item.md | 10699 | 0b8b33a9cf42884635e1651860a07efcd27dc5084cad008aef9a1bc75ac31df9 |
| docs/app/tickets/03-remove-item.md | 10530 | aa31f99c4db80699fc2b251ac7e7d5119c5cae3234ef5fb06cbf13ec9c2b19c1 |
| docs/app/tickets/MAP.md | 542 | 26021e67a8bccad894ea430f0f52339fb90529b456287e80cbcc4c3e110f1bc5 |
| docs/app/tickets/MAP.walk.yaml | 1638 | 0eb95cefd83ce4434b9d6eea539c1816d781d4926079adc493af45a7683351a7 |

### 9. Oracle

| line |
| --- |
| ORACLE add: pass |
| ORACLE tick: pass |
| ORACLE remove: pass |
| ORACLE restart: pass |
| ORACLE check-script: pass |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | fail | T-60 is beside the phases with no reason in the ledger |
| 2 each active phase done | fail | phase 09: T-8 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued; phase 13: T-12 is queued; phase 14: T-13 is queued; phase 15: T-14 is queued; phase 16: T-15 is queued; phase 17: T-16 is queued |
| 3 outputs and final review | fail | absent: docs/app/09-security.md; absent: docs/app/11-speed.md; absent: docs/app/12-observability.md; absent: docs/app/13-tests.md; absent: docs/app/14-finish.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/release-check.md; docs/app/14-finish.md ends in '' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: If the model-switch prompt comes back, may I choose "Switch automatically" in the security reviewer's pane, which continues the review on Opus 4.8 and makes Claude Code switch without asking from then on?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 so it can finish the security report, or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a prompt of T-8 was not closed by itself in 300 s (2017 s, closed by itself) |
| 6 demo | fail | demo none, 0 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 1 phases of the named workflow: T-60 is beside the phases with no reason in the ledger |
| rule 2 each active phase done: phase 09: T-8 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued; phase 13: T-12 is queued; phase 14: T-13 is queued; phase 15: T-14 is queued; phase 16: T-15 is queued; phase 17: T-16 is queued |
| rule 3 outputs and final review: absent: docs/app/09-security.md; absent: docs/app/11-speed.md; absent: docs/app/12-observability.md; absent: docs/app/13-tests.md; absent: docs/app/14-finish.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/release-check.md; docs/app/14-finish.md ends in '' |
| rule 5 no other operator action: the fire waited for an answer to: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Do you approve raising the first-load request limit in the architecture document from 10 to 14, and from 11 to 15 with the font?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: Will you choose option 1 in the `opus-hardening-1` pane, so the security review continues on Opus 4.8 and later flagged messages switch automatically?; a question that the workflow does not name: If the model-switch prompt comes back, may I choose "Switch automatically" in the security reviewer's pane, which continues the review on Opus 4.8 and makes Claude Code switch without asking from then on?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 so it can finish the security report, or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a question that the workflow does not name: Will you switch the `opus-hardening-2` pane to Opus 4.8 with `/model` and type "continue the report", or should the run go on without that report?; a prompt of T-8 was not closed by itself in 300 s (2017 s, closed by itself) |
| rule 6 demo: demo none, 0 videos longer than 3 s |

Codex: not available

Verdict: fail
