<!-- horch-workflow: 1 -->

# Workflow: wf-create-website

## Intake

1. What does the site offer, and who pays for it? [gates: 01]
2. Do positioning or customer documents from earlier work exist? [gates: 01, 02]
3. What is the single conversion goal of the site, and do you want a lead quiz? [gates: 01, 08, 09]
4. Is it 1 landing page or a site with several pages? [gates: 02, 06]
5. Which stack does the site use, and which folder holds its code? [gates: 06, 07, 08, 09, 10, 12]
6. What real proof exists: reviews, results, client logos or guarantees? [gates: 03, 08]
7. How much does visual craft matter for this site? [gates: 04, 05]
8. Must search engines and AI crawlers find the site, and which pages? [gates: 10]

**Skip heuristics:**

- Never skip 06, 11 or 12. 11 and 12 are the gate before publishing.
- Skip 01 only when earlier documents already settle the segment, the customer profile and the differentiator.
- Include 09 only when the conversion goal is a quiz lead or the user asks for a lead quiz.
- Include 10 only when answer 8 says the site must be found.
- Run the planner with `--include` and each included id, for example `--include 09,10`: it leaves a conditional phase out without that flag.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Audience, positioning, and site job | product | `product-lead`, `opus` | `book-obviously-awesome`, `brand-identity` | `docs/CUSTOMER.md`, `docs/MARKETING.md` | artifact | `test -s docs/MARKETING.md` | | | always |
| 02 | Core site message | web | `landing-page-builder`, `opus` | `book-brand-story-messaging`, `landing-page` | `docs/POSITIONING.md` | artifact | `test -s docs/POSITIONING.md` | 01 | operator: Confirm the target audience, positioning and true factual claims in docs/MARKETING.md? | always |
| 03 | Memorable copy and verified proof | web | `landing-page-builder`, `sonnet` | `book-made-to-stick`, `landing-page` | `docs/site/03-copy.md` | artifact | `test -s docs/site/03-copy.md` | 02 | | always |
| 04 | Visual direction contract | design | `design-director`, `opus` | `art-direction`, `ui-taste` | `docs/DESIGN.md` | artifact | `test -s docs/DESIGN.md` | 03 | | always |
| 05 | Web typography system | design | `designer`, `sonnet` | `book-web-typography` | `docs/site/05-typography.md` | artifact | `test -s docs/site/05-typography.md` | 04 | | always |
| 06 | Systematic UI and component kit | design | `design-system-engineer`, `opus` | `book-refactoring-ui`, `design-system` | `docs/site/06-ui-system.md` | scope | `{repo_check}` | 05 | | always |
| 07 | Usability and WCAG 2.2 accessibility | web | `frontend-developer`, `sonnet` | `book-ux-heuristics`, `web-accessibility-audit` | `docs/site/07-a11y.md` | scope | `{repo_check}` | 03, 06 | | always |
| 08 | Conversion flow and instrumentation | web | `landing-page-builder`, `sonnet` | `book-cro-methodology`, `landing-page` | `docs/WEBSITE.md` | scope | `{repo_check}` | 07 | | always |
| 09 | Lead quiz, consent and follow-up | web | `landing-page-builder`, `sonnet` | `landing-page`, `book-cro-methodology` | `docs/site/09-lead-quiz.md` | scope | `{repo_check}` | 08 | | the user asks for a lead quiz |
| 10 | Discoverability, robots, sitemap, llms.txt | web | `frontend-developer`, `sonnet` | `web-discoverability`, `book-cro-methodology` | `docs/site/10-discoverability.md` | scope | `{repo_check}` | 09 | | the site must be found by search engines or AI crawlers |
| 11 | Finish-gate design review | design | `design-critic`, `opus` | `finish-gate-review` | `docs/site/11-finish-gate.md` | artifact | `grep -q -e '^Verdict: PASS$' -e '^Verdict: HOLD$' docs/site/11-finish-gate.md` | 10 | | always |
| 12 | Apply cuts and release check | web | `frontend-developer`, `opus` | `finish-gate-review`, `landing-page` | `docs/site/12-release.md` | scope | `{repo_check} && grep -q '^Verdict: PASS$' docs/site/12-release.md && ! grep -q '^- \[ \]' docs/site/12-release.md` | 11 | operator: Approve the cuts and blocking fixes of the phase 11 review for release? | always |

## Phase briefs

### 01: Audience, positioning, and site job
- Purpose: Score 2 or 3 customer segments, describe the best-fit customer, write the differentiator and give each page exactly 1 job.
- Rule: Every claim is true and the operator can prove it.
- Done when: `docs/MARKETING.md` holds the segment, the customer profile, the differentiator and the conversion goal, and `docs/CUSTOMER.md` holds the scored segments.

### 02: Core site message
- Purpose: Write 1 narrative with the visitor as the hero and the brand as the guide, and choose a pitch sentence a visitor can repeat.
- Rule: No section opens with the brand talking about itself.
- Done when: `docs/POSITIONING.md` holds the narrative, the chosen pitch and the messages per surface.

### 03: Memorable copy and verified proof
- Purpose: Make the copy simple, concrete and credible, with real customer stories and real figures.
- Rule: Publish only figures the operator can vouch for.
- Done when: `docs/site/03-copy.md` holds the revised copy and the source of each figure.

### 04: Visual direction contract
- Purpose: Set the look of the site, starting from the screen that must make the biggest impression.
- Rule: Animate only transform and opacity, and keep the native pointer by default.
- Done when: `docs/DESIGN.md` holds the visual direction, the color system and the rated qualities.

### 05: Web typography system
- Purpose: Choose at most 2 font families, a fluid type scale and a font loading plan.
- Rule: Font loading causes no layout shift.
- Done when: `docs/site/05-typography.md` holds the families, the scale and the loading plan.

### 06: Systematic UI and component kit
- Purpose: Define the spacing, color, type and shadow tokens and the components built from them.
- Rule: Each section has at most 1 primary action.
- Done when: `docs/site/06-ui-system.md` holds the tokens and the components, and `{repo_check}` passes.

### 07: Usability and WCAG 2.2 accessibility
- Purpose: Audit each page against usability heuristics and every applicable WCAG 2.2 level AA criterion, 2.5.8 Target Size (Minimum) included, and fix what blocks or confuses visitors.
- Rule: Fix the issues of severity 4 first.
- Done when: `docs/site/07-a11y.md` rates each issue from 0 to 4 with its fix, and `{repo_check}` passes.

### 08: Conversion flow and instrumentation
- Purpose: Answer the common purchase objections with real proof, and track the conversion goal.
- Rule: Never answer an objection with invented proof, fake scarcity or fake reviews.
- Done when: `docs/WEBSITE.md` holds the objection table and the tracked events, and `{repo_check}` passes.

### 09: Lead quiz, consent and follow-up
- Purpose: Build the scored lead quiz: an entry page, the email field before question 1, the scored questions, 3 result levels with their own copy and call to action, and a follow-up email series per level.
- Rule: The email field has a consent notice and a privacy policy link beside it. The entry page promises only what the quiz gives.
- Done when: `docs/site/09-lead-quiz.md` holds the quiz design, the consent text and the follow-up series, and `{repo_check}` passes.

### 10: Discoverability, robots, sitemap, llms.txt
- Purpose: Make the site findable by search engines and AI crawlers.
- Rule: Every page that should be found is in the sitemap and is allowed by the robots rules.
- Done when: `docs/site/10-discoverability.md` lists the robots rules, the sitemap and the llms.txt file, and `{repo_check}` passes.

### 11: Finish-gate design review
- Purpose: Review the site as a first-time visitor and give a PASS or HOLD verdict.
- Rule: The verdict is 1 line, `Verdict: PASS` or `Verdict: HOLD`. List the cuts before the fixes, and mark each fix that blocks publishing.
- Done when: `docs/site/11-finish-gate.md` holds the verdict line, the ranked cuts and the blocking fixes.

### 12: Apply cuts and release check
- Purpose: Apply the approved cuts and blocking fixes of phase 11, then review the site again as a first-time visitor.
- Rule: List each cut and blocking fix as a checkbox and check it only when it is applied. Write `Verdict: PASS` only when every box is checked and the second review finds no blocker.
- Done when: `docs/site/12-release.md` has every box checked and `Verdict: PASS`, and `{repo_check}` passes.
