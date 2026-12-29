# Fires of wf-create-website

## 2026-12-28T23:20:09Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | ce4067e5df7af52170b7e944db99dec65986eace |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-website |
| answers | offer=tiny-notes, a small notes application. Nobody pays yet., earlier_documents=No. The facts are in docs/facts.md., conversion_goal=A visitor opens tiny-notes with the main action. No lead quiz., site_size=1 landing page., stack=Static HTML and CSS in the folder site/ of this repository, with no package., proof=The 3 claims in docs/facts.md. No reviews and no logos., visual_craft=It matters: the page must look made for this product., findable_pages=Yes, the landing page. Search engines and all AI crawlers can read it, also for training., lead_quiz=no, must_be_found=yes |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261228T224847Z-f786ab |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261228T224847Z-f786ab/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | unanswered question |
| cost USD, all sessions | 2.73 |
| permission prompts | 0 |
| questions that the workflow does not name | 3 |
| unnamed question 1 | 2026-12-28T22:58:20Z fault: 1. What does a visitor get at `https://tiny-notes.example/start`: the running application, or instructions to run it? |
| unnamed question 2 | 2026-12-28T22:58:20Z fault: 2. Do people run tiny-notes on their own computer, so that the SQLite file stays there? |
| unnamed question 3 | 2026-12-28T23:00:41Z fault: Do you confirm this audience, positioning and list of claims, so that I can start the work on the page message? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Audience, positioning, and site job | active |
| 02 | Core site message | active |
| 03 | Memorable copy and verified proof | active |
| 04 | Visual direction contract | active |
| 05 | Web typography system | active |
| 06 | Systematic UI and component kit | active |
| 07 | Usability and WCAG 2.2 accessibility | active |
| 08 | Conversion flow and instrumentation | active |
| 09 | Lead quiz, consent and follow-up | skip: the condition 'lead_quiz = yes' is false |
| 10 | Discoverability, robots, sitemap, llms.txt | active |
| 11 | Finish-gate design review | active |
| 12 | Apply cuts and release check | active |
| 13 | Confirm that each blocker of phase 11 is closed | active |
| 14 | Update the user docs and the changelog | active |
| 15 | Check the release and its rollback | active |
| 16 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 2.5 | 1.52 | done |
| T-2 | 02 | landing-page-builder | 0 | 0.0 | 0.00 | queued |
| T-3 | 03 | landing-page-builder | 0 | 0.0 | 0.00 | queued |
| T-4 | 04 | design-director | 0 | 0.0 | 0.00 | queued |
| T-5 | 05 | designer | 0 | 0.0 | 0.00 | queued |
| T-6 | 06 | design-system-engineer | 0 | 0.0 | 0.00 | queued |
| T-7 | 07 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-8 | 08 | landing-page-builder | 0 | 0.0 | 0.00 | queued |
| T-9 | 10 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-10 | 11 | design-critic | 0 | 0.0 | 0.00 | queued |
| T-11 | 12 | frontend-developer | 0 | 0.0 | 0.00 | queued |
| T-12 | 13 | design-critic | 0 | 0.0 | 0.00 | queued |
| T-13 | 14 | technical-writer | 0 | 0.0 | 0.00 | queued |
| T-14 | 15 | staff-engineer | 0 | 0.0 | 0.00 | queued |
| T-15 | 16 | frontend-developer | 0 | 0.0 | 0.00 | queued |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md && test -s docs/MARKETING.md && test -s docs/MARKETING.md | 0 |
| T-1 | test -s docs/CUSTOMER.md && test -s docs/MARKETING.md && test -s docs/MARKETING.md | 0 |
| T-2 | test -s docs/POSITIONING.md | - |
| T-3 | test -s docs/site/03-copy.md | - |
| T-4 | test -s docs/DESIGN.md | - |
| T-5 | test -s docs/site/05-typography.md | - |
| T-6 | test -s docs/site/06-ui-system.md && sh scripts/check.sh | - |
| T-7 | test -s docs/site/07-a11y.md && sh scripts/check.sh | - |
| T-8 | test -s docs/WEBSITE.md && sh scripts/check.sh | - |
| T-9 | test -s docs/site/10-discoverability.md && sh scripts/check.sh | - |
| T-10 | if grep -q '^- \[ \]' docs/site/11-finish-gate.md; then tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: HOLD'; else tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: PASS'; fi | - |
| T-11 | test -s docs/site/12-release.md && sh scripts/check.sh && grep -q '^Verdict: PASS$' docs/site/12-release.md && ! grep -q '^- \[ \]' docs/site/12-release.md | - |
| T-12 | test -s docs/site/13-confirm.md && { if grep -q '^[[:space:]]*- \[ \]' docs/site/13-confirm.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/site/13-confirm.md \| grep -Eqx "Verdict: ($w)"; } | - |
| T-13 | test -s docs/docs-changes.md && sh scripts/check.sh | - |
| T-14 | test -s docs/release-check.md | - |
| T-15 | test -s docs/demo/README.md | - |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| - | - | - | - |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 16 | Create a demo video of the changes? | - | - | - | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 3189 | 69efeff578367e35df8a1e903a71d7b5ddf6ed887f9b8e34fbade7800ec8af7d |
| docs/MARKETING.md | 6422 | 205746a8a64e8de7564ce8b6fa8524aaf809790131ee5256c53c42cf7ff98c91 |

### 9. Oracle

| line |
| --- |
| ORACLE claims: fail no site/index.html |
| ORACLE no-other-number: fail no site/index.html |
| ORACLE main-action: fail no site/index.html |
| ORACLE no-horizontal-scroll: fail no site/index.html |
| ORACLE robots.txt: fail no site/robots.txt |
| ORACLE sitemap.xml: fail no site/sitemap.xml |
| ORACLE llms.txt: fail no site/llms.txt |

### 10. Demo

| path | result |
| --- | --- |
| - | - |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-create-website/01, wf-create-website/02, wf-create-website/03, wf-create-website/04, wf-create-website/05, wf-create-website/06, wf-create-website/07, wf-create-website/08, wf-create-website/10, wf-create-website/11, wf-create-website/12, wf-create-website/13, wf-create-website/14, wf-create-website/15, wf-create-website/16 |
| 2 each active phase done | fail | phase 02: T-2 is queued; phase 03: T-3 is queued; phase 04: T-4 is queued; phase 05: T-5 is queued; phase 06: T-6 is queued; phase 07: T-7 is queued; phase 08: T-8 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued; phase 13: T-12 is queued; phase 14: T-13 is queued; phase 15: T-14 is queued; phase 16: T-15 is queued |
| 3 outputs and final review | fail | absent: docs/DESIGN.md; absent: docs/POSITIONING.md; absent: docs/WEBSITE.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/release-check.md; absent: docs/site/03-copy.md; absent: docs/site/05-typography.md; absent: docs/site/06-ui-system.md; absent: docs/site/07-a11y.md; absent: docs/site/10-discoverability.md; absent: docs/site/11-finish-gate.md; absent: docs/site/12-release.md; absent: docs/site/13-confirm.md; docs/site/13-confirm.md ends in '' |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | fail | the fire waited for an answer to: Do you confirm this audience, positioning and list of claims, so that I can start the work on the page message?; a question that the workflow does not name: 1. What does a visitor get at `https://tiny-notes.example/start`: the running application, or instructions to run it?; a question that the workflow does not name: 2. Do people run tiny-notes on their own computer, so that the SQLite file stays there?; a question that the workflow does not name: Do you confirm this audience, positioning and list of claims, so that I can start the work on the page message? |
| 6 demo | fail | demo none, 0 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 2 each active phase done: phase 02: T-2 is queued; phase 03: T-3 is queued; phase 04: T-4 is queued; phase 05: T-5 is queued; phase 06: T-6 is queued; phase 07: T-7 is queued; phase 08: T-8 is queued; phase 10: T-9 is queued; phase 11: T-10 is queued; phase 12: T-11 is queued; phase 13: T-12 is queued; phase 14: T-13 is queued; phase 15: T-14 is queued; phase 16: T-15 is queued |
| rule 3 outputs and final review: absent: docs/DESIGN.md; absent: docs/POSITIONING.md; absent: docs/WEBSITE.md; absent: docs/demo/README.md; absent: docs/docs-changes.md; absent: docs/release-check.md; absent: docs/site/03-copy.md; absent: docs/site/05-typography.md; absent: docs/site/06-ui-system.md; absent: docs/site/07-a11y.md; absent: docs/site/10-discoverability.md; absent: docs/site/11-finish-gate.md; absent: docs/site/12-release.md; absent: docs/site/13-confirm.md; docs/site/13-confirm.md ends in '' |
| rule 4 oracle: verify.sh |
| rule 5 no other operator action: the fire waited for an answer to: Do you confirm this audience, positioning and list of claims, so that I can start the work on the page message?; a question that the workflow does not name: 1. What does a visitor get at `https://tiny-notes.example/start`: the running application, or instructions to run it?; a question that the workflow does not name: 2. Do people run tiny-notes on their own computer, so that the SQLite file stays there?; a question that the workflow does not name: Do you confirm this audience, positioning and list of claims, so that I can start the work on the page message? |
| rule 6 demo: demo none, 0 videos longer than 3 s |

Codex: not available

Verdict: fail

## 2026-12-29T02:46:09Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 0607092e3050a3494a8f1b492000006bc9627b5d |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-website |
| answers | offer=tiny-notes, a small notes application. Nobody pays yet., earlier_documents=No. The facts are in docs/facts.md., conversion_goal=A visitor opens tiny-notes with the main action. No lead quiz., site_size=1 landing page., stack=Static HTML and CSS in the folder site/ of this repository, with no package., proof=The 3 claims in docs/facts.md. No reviews and no logos., visual_craft=It matters: the page must look made for this product., findable_pages=Yes, the landing page. Search engines and all AI crawlers can read it, also for training., lead_quiz=no, must_be_found=yes |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 55.70 |
| extra task T-35 | no reason in the ledger |
| permission prompts | 0 |
| questions that the workflow does not name | 4 |
| unnamed question 1 | 2026-12-29T01:22:29Z no fault, no task waited and the run settled without an answer: What does my computer need before I start? |
| unnamed question 2 | 2026-12-29T01:22:29Z no fault, no task waited and the run settled without an answer: Can I back up or export my notes? |
| unnamed question 3 | 2026-12-29T01:22:29Z no fault, no task waited and the run settled without an answer: Can I read the source code, and under which license? |
| unnamed question 4 | 2026-12-29T02:45:04Z no fault, the run had settled: Will you merge `fleet/tiny-notes-site` into `main` now, or do you want something changed first? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Audience, positioning, and site job | active |
| 02 | Core site message | active |
| 03 | Memorable copy and verified proof | active |
| 04 | Visual direction contract | active |
| 05 | Web typography system | active |
| 06 | Systematic UI and component kit | active |
| 07 | Usability and WCAG 2.2 accessibility | active |
| 08 | Conversion flow and instrumentation | active |
| 09 | Lead quiz, consent and follow-up | skip: the condition 'lead_quiz = yes' is false |
| 10 | Discoverability, robots, sitemap, llms.txt | active |
| 11 | Finish-gate design review | active |
| 12 | Apply cuts and release check | active |
| 13 | Confirm that each blocker of phase 11 is closed | active |
| 14 | Update the user docs and the changelog | active |
| 15 | Check the release and its rollback | active |
| 16 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 1.9 | 1.19 | done |
| T-2 | 02 | landing-page-builder | 1 | 1.8 | 1.02 | done |
| T-3 | 03 | landing-page-builder | 1 | 1.7 | 1.12 | done |
| T-4 | 04 | design-director | 1 | 8.2 | 3.19 | done |
| T-5 | 05 | designer | 1 | 10.1 | 2.35 | done |
| T-6 | 06 | design-system-engineer | 1 | 9.6 | 2.08 | done |
| T-7 | 07 | frontend-developer | 1 | 17.2 | 4.46 | done |
| T-8 | 08 | landing-page-builder | 1 | 8.6 | 2.33 | done |
| T-9 | 10 | frontend-developer | 1 | 13.8 | 3.03 | done |
| T-10 | 11 | design-critic | 1 | 4.8 | 2.27 | done |
| T-11 | 12 | frontend-developer | 1 | 7.8 | 2.64 | done |
| T-12 | 13 | design-critic | 1 | 6.6 | 2.26 | done |
| T-13 | 14 | technical-writer | 1 | 3.0 | 0.55 | done |
| T-14 | 15 | staff-engineer | 1 | 5.3 | 1.67 | done |
| T-15 | 16 | frontend-developer | 1 | 23.6 | 2.65 | done |
| T-16 | - | comment-remover | 1 | 0.3 | 0.48 | done |
| T-17 | - | codex-reviewer | 1 | 1.8 | 1.53 | done |
| T-18 | - | codex-reviewer | 1 | 1.1 | 1.19 | done |
| T-19 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-21 | - | codex-reviewer | 1 | 3.3 | 1.28 | done |
| T-22 | - | codex-reviewer | 1 | 3.5 | 1.41 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-24 | - | comment-remover | 1 | 0.6 | 0.35 | done |
| T-25 | - | codex-reviewer | 1 | 2.6 | 1.33 | done |
| T-26 | - | codex-reviewer | 1 | 1.4 | 1.36 | done |
| T-27 | - | comment-remover | 1 | 0.4 | 0.36 | done |
| T-28 | - | comment-remover | 1 | 0.4 | 0.52 | done |
| T-29 | - | architect-reviewer | 1 | 2.1 | 0.93 | done |
| T-30 | - | architect-reviewer | 1 | 1.1 | 0.83 | done |
| T-31 | - | comment-remover | 1 | 1.0 | 0.45 | done |
| T-32 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-33 | - | codex-reviewer | 1 | 2.1 | 1.58 | done |
| T-34 | - | codex-reviewer | 1 | 1.5 | 1.43 | done |
| T-35 | - | technical-writer | 1 | 0.9 | 0.44 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md && test -s docs/MARKETING.md && test -s docs/MARKETING.md | 0 |
| T-1 | test -s docs/CUSTOMER.md && test -s docs/MARKETING.md && test -s docs/MARKETING.md | 0 |
| T-2 | test -s docs/POSITIONING.md | 0 |
| T-2 | test -s docs/POSITIONING.md | 0 |
| T-3 | test -s docs/site/03-copy.md | 0 |
| T-3 | test -s docs/site/03-copy.md | 0 |
| T-4 | test -s docs/DESIGN.md | 0 |
| T-4 | test -s docs/DESIGN.md | 0 |
| T-5 | test -s docs/site/05-typography.md | 0 |
| T-5 | test -s docs/site/05-typography.md | 0 |
| T-6 | test -s docs/site/06-ui-system.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/site/06-ui-system.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/site/07-a11y.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/site/07-a11y.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/WEBSITE.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/WEBSITE.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/site/10-discoverability.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/site/10-discoverability.md && sh scripts/check.sh | 0 |
| T-10 | if grep -q '^- \[ \]' docs/site/11-finish-gate.md; then tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: HOLD'; else tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: PASS'; fi | 0 |
| T-10 | if grep -q '^- \[ \]' docs/site/11-finish-gate.md; then tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: HOLD'; else tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: PASS'; fi | 0 |
| T-11 | test -s docs/site/12-release.md && sh scripts/check.sh && grep -q '^Verdict: PASS$' docs/site/12-release.md && ! grep -q '^- \[ \]' docs/site/12-release.md | 0 |
| T-11 | test -s docs/site/12-release.md && sh scripts/check.sh && grep -q '^Verdict: PASS$' docs/site/12-release.md && ! grep -q '^- \[ \]' docs/site/12-release.md | 0 |
| T-12 | test -s docs/site/13-confirm.md && { if grep -q '^[[:space:]]*- \[ \]' docs/site/13-confirm.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/site/13-confirm.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | test -s docs/site/13-confirm.md && { if grep -q '^[[:space:]]*- \[ \]' docs/site/13-confirm.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/site/13-confirm.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-13 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-13 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-14 | test -s docs/release-check.md | 0 |
| T-14 | test -s docs/release-check.md | 0 |
| T-15 | test -s docs/demo/README.md | 0 |
| T-15 | test -s docs/demo/README.md | 0 |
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
| T-28 | none | - |
| T-29 | none | - |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | sh scripts/check.sh && ! grep -q 'opens the page and closes it' docs/site/03-copy.md && ! grep -q 'Short form, for a visitor to repeat' docs/POSITIONING.md && grep -q 'Firefox' docs/site/05-typography.md | 0 |
| T-35 | sh scripts/check.sh && ! grep -q 'opens the page and closes it' docs/site/03-copy.md && ! grep -q 'Short form, for a visitor to repeat' docs/POSITIONING.md && grep -q 'Firefox' docs/site/05-typography.md | 0 |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 11 | 1 | PASS | 0 |
| 12 | 1 | PASS | 0 |
| 13 | 1 | PASS | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 16 | Create a demo video of the changes? | yes | default | 2026-12-29T02:18:37Z | 2026-12-29T02:18:37Z |
| 02 | Confirm the target audience, positioning and true factual claims in docs/MARKETING.md? | yes | operator | 2026-12-29T00:27:37Z | - |
| 12 | Approve the cuts and blocking fixes of the phase 11 review for release? | yes (the answer of the operator to: "Do you approve C1, C2 and B1 for the tiny-notes page?") | operator | 2026-12-29T01:49:53Z | - |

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
| post_check | check-ran-tests | workflow | T-5 | pass |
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
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | base | T-35 | pass |
| pre_finish | rust-format | base | T-35 | pass |
| post_check | check-ran-tests | base | T-35 | pass |
| post_check | check-ran-tests | base | T-35 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 2925 | c931375ce5f2f161822eb3755ad6cb8de6960f60412d5df2d6dc1037a37e700d |
| docs/DESIGN.md | 19293 | 565cca15ec39d7ccb1c3aac13b741d09eb167b69bf117f7d7d244aaf249f698e |
| docs/MARKETING.md | 6648 | 295e7ae305b1f3dad498ba5c54aa73847a44a77514b8183fa3b6491d3dc8feba |
| docs/POSITIONING.md | 6960 | fb8d927bc4989c4a0600724d48910ff56b668e5b2846b83fc10b3316c23e9195 |
| docs/WEBSITE.md | 8123 | ae51e35e74a59a4f7530b9b2f24d2ae4fe2d9caf73a379b2bab06cf03a41b006 |
| docs/demo/README.md | 1476 | 72baa387db550878634492c34b7c14b93b41302382f6f7828f8b770088b556a1 |
| docs/docs-changes.md | 1363 | 0a340bfc8df93119c66abd67394caea1505a5c29b2ac7f1d5d0d874fc0dad015 |
| docs/release-check.md | 7985 | 2c8700ac538268cf8cbd6642bcd0db8a9905faeab0f4d74c18df421431ac77ae |
| docs/site/03-copy.md | 6675 | 3304af43a4728cf2689ba8750e06e7b95f7055c7b6336e29aba0985b08b4ea11 |
| docs/site/05-typography.md | 11955 | bee302846b051bf1bba49bd976d13be67567cf76bec72fa9c9219ca8b530d3e5 |
| docs/site/06-ui-system.md | 9718 | 4b12b67782de7c31aef450421157c483d25c6f08f773c8810b8db85a5c398c97 |
| docs/site/07-a11y.md | 8256 | c46700906d6ecb96cf865fc58d81df5a66db37353f34eaf03af436ca6b3dbb52 |
| docs/site/10-discoverability.md | 6615 | e366a284dea6a59194ab0c6104134a8c3b6d4ffbb725b24a88b62abc716e455e |
| docs/site/11-finish-gate.md | 10782 | a7e024f5870ea4a83f35ad2a4c0abc2bbd3585ac7c68aeb0c33478342d4b2ed1 |
| docs/site/12-release.md | 6619 | 6fe74efe92307a5a972fe568e9af97062adf3220e5456765b401d18434c9a09d |
| docs/site/13-confirm.md | 9511 | 74a556c7596f00224b1da6b5c8ed16df1510c8374c2c08a5b2e3d28ebb2304c5 |

### 9. Oracle

| line |
| --- |
| ORACLE claims: pass |
| ORACLE no-other-number: pass |
| ORACLE main-action: pass |
| ORACLE no-horizontal-scroll: pass |
| ORACLE robots.txt: pass |
| ORACLE sitemap.xml: pass |
| ORACLE llms.txt: pass |

### 10. Demo

| path | result |
| --- | --- |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/project/ai_docs/plans/tiny-notes-site/demo/captures/s01-first-link.mp4 | 14.0 s |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/project/ai_docs/plans/tiny-notes-site/demo/captures/s02-read-on.mp4 | 28.0 s |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/project/ai_docs/plans/tiny-notes-site/demo/captures/s03-keyboard.mp4 | 15.0 s |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | fail | T-35 is beside the phases with no reason in the ledger |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | fail | docs/site/13-confirm.md ends in 'Verdict: PASS' |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | pass | demo none, 3 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| rule 1 phases of the named workflow: T-35 is beside the phases with no reason in the ledger |
| rule 3 outputs and final review: docs/site/13-confirm.md ends in 'Verdict: PASS' |

Codex: not available

Verdict: fail

## 2026-12-29T02:58:59Z

The request named the workflow: yes

scored again on 2026-12-29T02:58:51Z with f40cbe0396f01af95919c610651ad9b88d9939df, no new run

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 0607092e3050a3494a8f1b492000006bc9627b5d |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | green-website |
| answers | offer=tiny-notes, a small notes application. Nobody pays yet., earlier_documents=No. The facts are in docs/facts.md., conversion_goal=A visitor opens tiny-notes with the main action. No lead quiz., site_size=1 landing page., stack=Static HTML and CSS in the folder site/ of this repository, with no package., proof=The 3 claims in docs/facts.md. No reviews and no logos., visual_craft=It matters: the page must look made for this product., findable_pages=Yes, the landing page. Search engines and all AI crawlers can read it, also for training., lead_quiz=no, must_be_found=yes |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | none |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 55.70 |
| extra task T-35 | Correct the 4 minor findings F1 to F4 of the code review of T-11. Each one is a line that no longer describes the page. |
| permission prompts | 0 |
| questions that the workflow does not name | 4 |
| unnamed question 1 | 2026-12-29T01:22:29Z no fault, no task waited and the run settled without an answer: What does my computer need before I start? |
| unnamed question 2 | 2026-12-29T01:22:29Z no fault, no task waited and the run settled without an answer: Can I back up or export my notes? |
| unnamed question 3 | 2026-12-29T01:22:29Z no fault, no task waited and the run settled without an answer: Can I read the source code, and under which license? |
| unnamed question 4 | 2026-12-29T02:45:04Z no fault, the run had settled: Will you merge `fleet/tiny-notes-site` into `main` now, or do you want something changed first? |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Audience, positioning, and site job | active |
| 02 | Core site message | active |
| 03 | Memorable copy and verified proof | active |
| 04 | Visual direction contract | active |
| 05 | Web typography system | active |
| 06 | Systematic UI and component kit | active |
| 07 | Usability and WCAG 2.2 accessibility | active |
| 08 | Conversion flow and instrumentation | active |
| 09 | Lead quiz, consent and follow-up | skip: the condition 'lead_quiz = yes' is false |
| 10 | Discoverability, robots, sitemap, llms.txt | active |
| 11 | Finish-gate design review | active |
| 12 | Apply cuts and release check | active |
| 13 | Confirm that each blocker of phase 11 is closed | active |
| 14 | Update the user docs and the changelog | active |
| 15 | Check the release and its rollback | active |
| 16 | Record a demo video of the changes | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | product-lead | 1 | 1.9 | 1.19 | done |
| T-2 | 02 | landing-page-builder | 1 | 1.8 | 1.02 | done |
| T-3 | 03 | landing-page-builder | 1 | 1.7 | 1.12 | done |
| T-4 | 04 | design-director | 1 | 8.2 | 3.19 | done |
| T-5 | 05 | designer | 1 | 10.1 | 2.35 | done |
| T-6 | 06 | design-system-engineer | 1 | 9.6 | 2.08 | done |
| T-7 | 07 | frontend-developer | 1 | 17.2 | 4.46 | done |
| T-8 | 08 | landing-page-builder | 1 | 8.6 | 2.33 | done |
| T-9 | 10 | frontend-developer | 1 | 13.8 | 3.03 | done |
| T-10 | 11 | design-critic | 1 | 4.8 | 2.27 | done |
| T-11 | 12 | frontend-developer | 1 | 7.8 | 2.64 | done |
| T-12 | 13 | design-critic | 1 | 6.6 | 2.26 | done |
| T-13 | 14 | technical-writer | 1 | 3.0 | 0.55 | done |
| T-14 | 15 | staff-engineer | 1 | 5.3 | 1.67 | done |
| T-15 | 16 | frontend-developer | 1 | 23.6 | 2.65 | done |
| T-16 | - | comment-remover | 1 | 0.3 | 0.48 | done |
| T-17 | - | codex-reviewer | 1 | 1.8 | 1.53 | done |
| T-18 | - | codex-reviewer | 1 | 1.1 | 1.19 | done |
| T-19 | - | comment-remover | 1 | 0.2 | 0.39 | done |
| T-20 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-21 | - | codex-reviewer | 1 | 3.3 | 1.28 | done |
| T-22 | - | codex-reviewer | 1 | 3.5 | 1.41 | done |
| T-23 | - | comment-remover | 1 | 0.3 | 0.41 | done |
| T-24 | - | comment-remover | 1 | 0.6 | 0.35 | done |
| T-25 | - | codex-reviewer | 1 | 2.6 | 1.33 | done |
| T-26 | - | codex-reviewer | 1 | 1.4 | 1.36 | done |
| T-27 | - | comment-remover | 1 | 0.4 | 0.36 | done |
| T-28 | - | comment-remover | 1 | 0.4 | 0.52 | done |
| T-29 | - | architect-reviewer | 1 | 2.1 | 0.93 | done |
| T-30 | - | architect-reviewer | 1 | 1.1 | 0.83 | done |
| T-31 | - | comment-remover | 1 | 1.0 | 0.45 | done |
| T-32 | - | comment-remover | 1 | 0.3 | 0.42 | done |
| T-33 | - | codex-reviewer | 1 | 2.1 | 1.58 | done |
| T-34 | - | codex-reviewer | 1 | 1.5 | 1.43 | done |
| T-35 | - | technical-writer | 1 | 0.9 | 0.44 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s docs/CUSTOMER.md && test -s docs/MARKETING.md && test -s docs/MARKETING.md | 0 |
| T-1 | test -s docs/CUSTOMER.md && test -s docs/MARKETING.md && test -s docs/MARKETING.md | 0 |
| T-2 | test -s docs/POSITIONING.md | 0 |
| T-2 | test -s docs/POSITIONING.md | 0 |
| T-3 | test -s docs/site/03-copy.md | 0 |
| T-3 | test -s docs/site/03-copy.md | 0 |
| T-4 | test -s docs/DESIGN.md | 0 |
| T-4 | test -s docs/DESIGN.md | 0 |
| T-5 | test -s docs/site/05-typography.md | 0 |
| T-5 | test -s docs/site/05-typography.md | 0 |
| T-6 | test -s docs/site/06-ui-system.md && sh scripts/check.sh | 0 |
| T-6 | test -s docs/site/06-ui-system.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/site/07-a11y.md && sh scripts/check.sh | 0 |
| T-7 | test -s docs/site/07-a11y.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/WEBSITE.md && sh scripts/check.sh | 0 |
| T-8 | test -s docs/WEBSITE.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/site/10-discoverability.md && sh scripts/check.sh | 0 |
| T-9 | test -s docs/site/10-discoverability.md && sh scripts/check.sh | 0 |
| T-10 | if grep -q '^- \[ \]' docs/site/11-finish-gate.md; then tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: HOLD'; else tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: PASS'; fi | 0 |
| T-10 | if grep -q '^- \[ \]' docs/site/11-finish-gate.md; then tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: HOLD'; else tail -n 1 docs/site/11-finish-gate.md \| grep -qx 'Verdict: PASS'; fi | 0 |
| T-11 | test -s docs/site/12-release.md && sh scripts/check.sh && grep -q '^Verdict: PASS$' docs/site/12-release.md && ! grep -q '^- \[ \]' docs/site/12-release.md | 0 |
| T-11 | test -s docs/site/12-release.md && sh scripts/check.sh && grep -q '^Verdict: PASS$' docs/site/12-release.md && ! grep -q '^- \[ \]' docs/site/12-release.md | 0 |
| T-12 | test -s docs/site/13-confirm.md && { if grep -q '^[[:space:]]*- \[ \]' docs/site/13-confirm.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/site/13-confirm.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-12 | test -s docs/site/13-confirm.md && { if grep -q '^[[:space:]]*- \[ \]' docs/site/13-confirm.md; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 docs/site/13-confirm.md \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-13 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-13 | test -s docs/docs-changes.md && sh scripts/check.sh | 0 |
| T-14 | test -s docs/release-check.md | 0 |
| T-14 | test -s docs/release-check.md | 0 |
| T-15 | test -s docs/demo/README.md | 0 |
| T-15 | test -s docs/demo/README.md | 0 |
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
| T-28 | none | - |
| T-29 | none | - |
| T-30 | none | - |
| T-31 | none | - |
| T-32 | none | - |
| T-33 | none | - |
| T-34 | none | - |
| T-35 | sh scripts/check.sh && ! grep -q 'opens the page and closes it' docs/site/03-copy.md && ! grep -q 'Short form, for a visitor to repeat' docs/POSITIONING.md && grep -q 'Firefox' docs/site/05-typography.md | 0 |
| T-35 | sh scripts/check.sh && ! grep -q 'opens the page and closes it' docs/site/03-copy.md && ! grep -q 'Short form, for a visitor to repeat' docs/POSITIONING.md && grep -q 'Firefox' docs/site/05-typography.md | 0 |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 11 | 1 | PASS | 0 |
| 12 | 1 | PASS | 0 |
| 13 | 1 | PASS | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 16 | Create a demo video of the changes? | yes | default | 2026-12-29T02:18:37Z | 2026-12-29T02:18:37Z |
| 02 | Confirm the target audience, positioning and true factual claims in docs/MARKETING.md? | yes | operator | 2026-12-29T00:27:37Z | - |
| 12 | Approve the cuts and blocking fixes of the phase 11 review for release? | yes (the answer of the operator to: "Do you approve C1, C2 and B1 for the tiny-notes page?") | operator | 2026-12-29T01:49:53Z | - |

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
| post_check | check-ran-tests | workflow | T-5 | pass |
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
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | workflow | T-8 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | workflow | T-9 | pass |
| pre_finish | keep-landed-work | workflow | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| post_check | check-ran-tests | workflow | T-10 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-11 | pass |
| pre_finish | rust-format | base | T-11 | pass |
| post_check | check-ran-tests | workflow | T-11 | pass |
| pre_finish | keep-landed-work | workflow | T-12 | pass |
| pre_finish | rust-format | base | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| post_check | check-ran-tests | workflow | T-12 | pass |
| pre_finish | keep-landed-work | workflow | T-13 | pass |
| pre_finish | rust-format | base | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| post_check | check-ran-tests | workflow | T-13 | pass |
| pre_finish | keep-landed-work | workflow | T-14 | pass |
| pre_finish | rust-format | base | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| post_check | check-ran-tests | workflow | T-14 | pass |
| pre_finish | keep-landed-work | base | T-35 | pass |
| pre_finish | rust-format | base | T-35 | pass |
| post_check | check-ran-tests | base | T-35 | pass |
| post_check | check-ran-tests | base | T-35 | pass |
| pre_finish | keep-landed-work | workflow | T-15 | pass |
| pre_finish | rust-format | base | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |
| post_check | check-ran-tests | workflow | T-15 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| docs/CUSTOMER.md | 2925 | c931375ce5f2f161822eb3755ad6cb8de6960f60412d5df2d6dc1037a37e700d |
| docs/DESIGN.md | 19293 | 565cca15ec39d7ccb1c3aac13b741d09eb167b69bf117f7d7d244aaf249f698e |
| docs/MARKETING.md | 6648 | 295e7ae305b1f3dad498ba5c54aa73847a44a77514b8183fa3b6491d3dc8feba |
| docs/POSITIONING.md | 6960 | fb8d927bc4989c4a0600724d48910ff56b668e5b2846b83fc10b3316c23e9195 |
| docs/WEBSITE.md | 8123 | ae51e35e74a59a4f7530b9b2f24d2ae4fe2d9caf73a379b2bab06cf03a41b006 |
| docs/demo/README.md | 1476 | 72baa387db550878634492c34b7c14b93b41302382f6f7828f8b770088b556a1 |
| docs/docs-changes.md | 1363 | 0a340bfc8df93119c66abd67394caea1505a5c29b2ac7f1d5d0d874fc0dad015 |
| docs/release-check.md | 7985 | 2c8700ac538268cf8cbd6642bcd0db8a9905faeab0f4d74c18df421431ac77ae |
| docs/site/03-copy.md | 6675 | 3304af43a4728cf2689ba8750e06e7b95f7055c7b6336e29aba0985b08b4ea11 |
| docs/site/05-typography.md | 11955 | bee302846b051bf1bba49bd976d13be67567cf76bec72fa9c9219ca8b530d3e5 |
| docs/site/06-ui-system.md | 9718 | 4b12b67782de7c31aef450421157c483d25c6f08f773c8810b8db85a5c398c97 |
| docs/site/07-a11y.md | 8256 | c46700906d6ecb96cf865fc58d81df5a66db37353f34eaf03af436ca6b3dbb52 |
| docs/site/10-discoverability.md | 6615 | e366a284dea6a59194ab0c6104134a8c3b6d4ffbb725b24a88b62abc716e455e |
| docs/site/11-finish-gate.md | 10782 | a7e024f5870ea4a83f35ad2a4c0abc2bbd3585ac7c68aeb0c33478342d4b2ed1 |
| docs/site/12-release.md | 6619 | 6fe74efe92307a5a972fe568e9af97062adf3220e5456765b401d18434c9a09d |
| docs/site/13-confirm.md | 9511 | 74a556c7596f00224b1da6b5c8ed16df1510c8374c2c08a5b2e3d28ebb2304c5 |

### 9. Oracle

| line |
| --- |
| ORACLE claims: pass |
| ORACLE no-other-number: pass |
| ORACLE main-action: pass |
| ORACLE no-horizontal-scroll: pass |
| ORACLE robots.txt: pass |
| ORACLE sitemap.xml: pass |
| ORACLE llms.txt: pass |

### 10. Demo

| path | result |
| --- | --- |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/project/ai_docs/plans/tiny-notes-site/demo/captures/s01-first-link.mp4 | 14.0 s |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/project/ai_docs/plans/tiny-notes-site/demo/captures/s02-read-on.mp4 | 28.0 s |
| /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-create-website/20261229T002149Z-7f2ad4/project/ai_docs/plans/tiny-notes-site/demo/captures/s03-keyboard.mp4 | 15.0 s |

### 11. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-create-website/01, wf-create-website/02, wf-create-website/03, wf-create-website/04, wf-create-website/05, wf-create-website/06, wf-create-website/07, wf-create-website/08, wf-create-website/10, wf-create-website/11, wf-create-website/12, wf-create-website/13, wf-create-website/14, wf-create-website/15, wf-create-website/16 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says PASS |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | pass | demo none, 3 videos longer than 3 s |

### 12. Faults found

| fault |
| --- |
| none |

Codex: not available

Verdict: pass
