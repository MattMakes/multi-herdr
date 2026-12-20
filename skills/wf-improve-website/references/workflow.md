<!-- horch-workflow: 1 -->

# Workflow: wf-improve-website

## Intake

1. Which page or flow is in scope, and which single action must it get from a visitor? [gates: all]
2. Which analytics, conversion goals or funnel numbers exist for it? [gates: 01, 06]
3. Which visitor evidence exists: surveys, interviews, recordings, support mail or reviews? [gates: 01, 02, 08]
4. About how many visits does the page get each week? [gates: 01]
5. Do brand, positioning or style notes already exist under `docs/`? [gates: 03, 04, 05]
6. Where is the source of the site, and what is the check command of the repository? [gates: 03, 04, 06]

**Skip heuristics:**

- Skip 04 when the body text already meets the size, line length and line height targets.
- Never skip 06 for speed data alone: it also holds the accessibility and discoverability audits. When the field data already passes every speed target, 06 records it as the speed result and runs the other 2 audits.
- Never skip 01: every later phase cites its findings.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Diagnose conversion leaks | product | `product-lead`, `opus` | `book-cro-methodology`, `book-lean-analytics` | `docs/METRICS.md`, `docs/WEBSITE.md`, `docs/EXPERIMENTS.md` | artifact | `grep -q '^## Funnel' docs/METRICS.md && grep -q '^## Objections and Counters' docs/WEBSITE.md && grep -q 'observed' docs/WEBSITE.md docs/METRICS.md` | | operator: Supply visitor evidence (analytics, surveys, recordings or interviews) and name its source? | always |
| 02 | Usability heuristics audit | design | `design-critic`, `opus` | `book-ux-heuristics` | `docs/web/02-heuristics.md` | artifact | `test -s docs/web/02-heuristics.md` | 01 | | always |
| 03 | Visual hierarchy and layout polish | design | `designer`, `opus` | `book-refactoring-ui`, `ui-taste` | `docs/web/03-visual-polish.md` | scope | `test -s docs/web/03-visual-polish.md` | 01 | | always |
| 04 | Web typography pass | design | `designer`, `sonnet` | `book-web-typography` | `docs/web/04-typography.md` | scope | `test -s docs/web/04-typography.md` | 03 | | always |
| 05 | 5-second message clarity | web | `landing-page-builder`, `opus` | `book-brand-story-messaging`, `landing-page` | `docs/POSITIONING.md` | scope | `test -s docs/POSITIONING.md` | 01 | | always |
| 06 | Page speed, accessibility, discoverability | web | `frontend-developer`, `sonnet` | `book-high-perf-browser`, `web-accessibility-audit`, `web-discoverability` | `docs/web/06-speed-a11y-seo.md` | scope | `{repo_check} && grep -q '^## Speed' docs/web/06-speed-a11y-seo.md && grep -q '^## Accessibility' docs/web/06-speed-a11y-seo.md && grep -q '^## Discoverability' docs/web/06-speed-a11y-seo.md` | 02, 04 | | always |
| 07 | Memorable copy and sourced claims | web | `landing-page-builder`, `sonnet` | `book-made-to-stick`, `landing-page` | `docs/web/07-copy-claims.md` | scope | `test -s docs/web/07-copy-claims.md` | 05 | | always |
| 08 | Affordance and friction sign-off | design | `design-critic`, `opus` | `book-design-everyday-things` | `docs/WEBSITE.md` | artifact | `{repo_check} && grep -q '^Verdict: ' docs/WEBSITE.md` | 06, 07 | | always |
| 09 | Release decision | product | `product-lead`, `opus` | `finish-gate-review` | `docs/web/09-release.md` | artifact | `test -s docs/web/09-release.md` | 08 | operator: Release now? Phase 08 must show PASS with no open blocker. | always |

## Phase briefs

### 01: Diagnose conversion leaks
- Purpose: Map the funnel from arrival to the target action, find the weak steps, and collect visitor objections with a counter for each.
- Rule: Each finding is marked observed or assumed and names its source, and each idea in the backlog names its success metric before any test. A goal alone is not evidence: with no observed row the phase stays open and later phases stay locked.
- Done when: `docs/METRICS.md` holds the funnel with a stable id and a source on each row and the main metric, `docs/WEBSITE.md` holds the objections with their evidence, at least 1 row is observed, and `docs/EXPERIMENTS.md` holds the ranked idea backlog.

### 02: Usability heuristics audit
- Purpose: Rate the in-scope pages against the 10 usability heuristics and rank the issues.
- Rule: Each issue has a severity from 0 to 4 and cites a phase 01 finding; rank by severity, not by ease of fix.
- Done when: `docs/web/02-heuristics.md` lists every issue with its heuristic, severity, fix and owner.

### 03: Visual hierarchy and layout polish
- Purpose: Make the target action the focal point of each page with size, weight, contrast and spacing.
- Rule: The layout works in grayscale before color returns; every change cites a phase 01 finding.
- Done when: `docs/web/03-visual-polish.md` records the spacing scale, the focal point of each page and the changes made.

### 04: Web typography pass
- Purpose: Make the body text easy to read and the fonts cheap to load.
- Rule: Sizes come from 1 modular scale, and the font weight budget is written down for phase 06 to check.
- Done when: `docs/web/04-typography.md` records the type scale, the line length and line height, and the font budget.

### 05: 5-second message clarity
- Purpose: Rewrite the page so a visitor knows within 5 seconds what is offered, for whom, and what to do next.
- Rule: The customer is the hero and the brand is the guide; each page has 1 direct call to action.
- Done when: `docs/POSITIONING.md` holds the customer story and the chosen 1-sentence pitch.

### 06: Page speed, accessibility, discoverability
- Purpose: Measure and fix load speed, input delay, layout shift, accessibility faults and search visibility.
- Rule: Record a baseline before each fix and the result after it. Speed uses field data at the 75th percentile per device type, with inclusive limits. Each of the 3 audits carries its own evidence; a passing speed result does not stand in for the other 2.
- Done when: `docs/web/06-speed-a11y-seo.md` holds a `## Speed`, an `## Accessibility` and a `## Discoverability` section, each with its baselines, fixes and results, and `{repo_check}` passes.

### 07: Memorable copy and sourced claims
- Purpose: Make the core message concrete and easy to remember, and back each claim with a source.
- Rule: A claim without a source is cut or replaced; no invented proof, urgency or scarcity.
- Done when: `docs/web/07-copy-claims.md` lists each key message with its score and each claim with its source.

### 08: Affordance and friction sign-off
- Purpose: Walk the sign-up or checkout flow as a first-time visitor and remove the causes of errors.
- Rule: Prefer a constraint to an error message and an undo to a confirmation dialog.
- Done when: `docs/WEBSITE.md` holds the flow findings, the blockers with their state (open or closed) and a line `Verdict: PASS` or `Verdict: HOLD`, and `{repo_check}` passes.

### 09: Release decision
- Purpose: Record the operator's release decision after the verdict exists.
- Rule: Release only on a PASS with every blocker closed; a HOLD or an open blocker means no release until the blocking phase is fixed and phase 08 runs again.
- Done when: `docs/web/09-release.md` holds the decision, the verdict it rests on and the blockers that were closed.
