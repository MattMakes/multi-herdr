<!-- horch-workflow: 1 -->

# Workflow: wf-improve-app

## Intake

1. Which app is in scope, and which task do its users come to it for, in their own words? [gates: all]
2. Which user evidence exists: interviews, support requests, store reviews, session recordings or analytics? [gates: 01, 02, 03]
3. Which flow loses the most users or causes the most support requests? [gates: 02, 03, 05]
4. Which platforms does the app ship on, and does any part run in a browser? [gates: 05, 08]
5. Does the app have a paywall, an upsell screen or a retention prompt? [gates: 07]
6. Do a customer, design or positioning document already exist under `docs/`? [gates: 01, 04, 06]
7. What is the check command of the repository? [gates: 05, 08]

**Skip heuristics:**

- Include 07 only when the app has a paywall, upsell or retention prompt, and then run the planner with `--include 07`: it leaves a conditional phase out without that flag.
- Skip 08 when no part of the app runs in a browser and users report no slow screen.
- Never skip 01: every later phase cites its findings.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Diagnose core job and underdelivery | product | `product-lead`, `opus` | `book-jobs-to-be-done`, `product-requirements` | `docs/CUSTOMER.md` | artifact | `test -s docs/CUSTOMER.md` | | operator: Supply real user feedback or interview evidence for the target job? | always |
| 02 | Usability heuristics audit | design | `design-critic`, `opus` | `book-ux-heuristics` | `docs/design/02-heuristics.md` | artifact | `test -s docs/design/02-heuristics.md` | 01 | | always |
| 03 | Affordances and mental-model audit | design | `designer`, `opus` | `book-design-everyday-things` | `docs/design/03-affordances.md` | artifact | `test -s docs/design/03-affordances.md` | 01 | | always |
| 04 | Visual clarity and hierarchy fixes | design | `designer`, `opus` | `book-refactoring-ui`, `ui-taste` | `docs/DESIGN.md` | scope | `test -s docs/DESIGN.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md` | 02, 03 | | always |
| 05 | Microinteractions and feedback states | web | `frontend-developer`, `sonnet` | `book-microinteractions`, `motion-gsap` | `docs/design/05-microinteractions.md` | scope | `{repo_check} && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md` | 04 | | always |
| 06 | In-app wording and sticky copy | design | `designer`, `sonnet` | `book-made-to-stick`, `writing-for-interfaces` | `docs/POSITIONING.md` | scope | `test -s docs/POSITIONING.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md` | 04 | | always |
| 07 | Ethical prompts and paywall check | product | `product-lead`, `opus` | `book-cro-methodology`, `book-hooked-ux` | `docs/design/07-ethical-prompts.md` | artifact | `test -s docs/design/07-ethical-prompts.md && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md` | 06 | | app has paywall or retention loops |
| 08 | Perceived speed and web accessibility | web | `frontend-developer`, `sonnet` | `book-high-perf-browser`, `web-accessibility-audit` | `docs/design/08-perf-a11y.md` | scope | `{repo_check} && grep -q '## Experiment Backlog' docs/EXPERIMENTS.md` | 05 | | always |
| 09 | Finish-gate design review | design | `design-critic`, `opus` | `finish-gate-review` | `docs/design/09-finish-gate.md` | artifact | `grep -q '^Verdict: ' docs/design/09-finish-gate.md` | 07, 08 | | always |
| 10 | Release decision | product | `product-lead`, `opus` | `finish-gate-review` | `docs/design/10-release.md` | artifact | `test -s docs/design/10-release.md` | 09 | operator: Release now? Phase 09 must show PASS with no open blocker, and phase 07, if it ran, no false claim or dark pattern. | always |

## Phase briefs

### 01: Diagnose core job and underdelivery
- Purpose: State the job users hire the app for, its practical, emotional and social sides, the alternatives they use, and where the app falls short.
- Rule: Every finding cites user evidence or is marked as assumed; the job statement does not name the product.
- Done when: `docs/CUSTOMER.md` holds the job statement, the 3 job sides with their gaps, and the competing alternatives.

### 02: Usability heuristics audit
- Purpose: Rate each screen of the worst flow against the 10 usability heuristics and rank the issues.
- Rule: Each issue has a severity from 0 to 4 and cites a phase 01 finding; rank by severity, not by ease of fix.
- Done when: `docs/design/02-heuristics.md` lists every issue with its heuristic, severity, proposed fix and owner.

### 03: Affordances and mental-model audit
- Purpose: Find the controls whose purpose is unclear, the places where a constraint can prevent an error, and the state users cannot see.
- Rule: Treat each user error as a design fault; separate slips from mistakes, and prefer undo to a confirmation dialog.
- Done when: `docs/design/03-affordances.md` lists each finding with its type, the guard or model change, and an owner.

### 04: Visual clarity and hierarchy fixes
- Purpose: Fix the visual order of importance with size, weight, contrast and spacing, then add color.
- Rule: Change only screens that phases 02 and 03 flagged; the layout works in grayscale before color returns.
- Done when: `docs/DESIGN.md` records the spacing scale, the type and color tokens, and the changed components, and each change has a row in `docs/EXPERIMENTS.md` `## Experiment Backlog` with its success metric.

### 05: Microinteractions and feedback states
- Purpose: Give each frequent interaction a clear trigger, rule, feedback and repeat behavior, and design every view state.
- Rule: Each direct action shows a response on the control the user touched; the weight of the feedback matches the weight of the event.
- Done when: `docs/design/05-microinteractions.md` lists each interaction with its states and fix, each change has a backlog row with its success metric in `docs/EXPERIMENTS.md`, and `{repo_check}` passes.

### 06: In-app wording and sticky copy
- Purpose: Rewrite first-run, empty-state, error and button text so each screen carries one clear message.
- Rule: Replace vague claims with concrete facts; each change cites a phase 01 finding.
- Done when: `docs/POSITIONING.md` holds the key message of each screen and the rewritten text, and each text change has a backlog row with its success metric in `docs/EXPERIMENTS.md`.

### 07: Ethical prompts and paywall check
- Purpose: Check every paywall, upsell and retention prompt for honest claims and an easy way out.
- Rule: A scarcity, urgency or popularity claim that is not true today is removed or made true before release.
- Done when: `docs/design/07-ethical-prompts.md` lists each prompt with its claims, their truth and the decision, and each prompt change has a backlog row with its success metric in `docs/EXPERIMENTS.md`.

### 08: Perceived speed and web accessibility
- Purpose: Measure the slow screens and the accessibility faults of the web surfaces, and fix the ones with the most impact.
- Rule: Record a baseline before each fix and the result after it. Browser screens use field data at the 75th percentile per device type; native screens use the platform's own measures (cold start, tap to response, dropped frames).
- Done when: `docs/design/08-perf-a11y.md` holds the baselines, the fixes and the results, each fix has a backlog row with its success metric in `docs/EXPERIMENTS.md`, and `{repo_check}` passes.

### 09: Finish-gate design review
- Purpose: Walk the whole app as a first-time user and give a PASS or HOLD verdict.
- Rule: Hidden surfaces (empty states, errors, billing, cancel flow, receipts) meet the same bar as the main screen. Each shipped change from phases 04 to 08 has a backlog row with a success metric; a change without one is a blocker.
- Done when: `docs/design/09-finish-gate.md` holds a line `Verdict: PASS` or `Verdict: HOLD`, the ranked blockers with their state (open or closed) and the features to remove.

### 10: Release decision
- Purpose: Record the operator's release decision after the verdict exists.
- Rule: Release only on a PASS with every blocker closed; a HOLD or an open blocker means no release until the blocking phase is fixed and phase 09 runs again.
- Done when: `docs/design/10-release.md` holds the decision, the verdict it rests on and the blockers that were closed.
