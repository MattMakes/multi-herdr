# Testing

## Hypotheses

Write each hypothesis as 1 sentence with 3 parts: the change, the metric it
should move, and the research finding that motivates it.

Before launch, write down:

- **Primary metric:** the single number that picks the winning version
- **Secondary metrics:** numbers to watch for side effects
- **Guardrail metrics:** numbers that must not get worse
- **Sample size** per variant
- **Duration**
- **Traffic split**

**Example: furniture checkout.** A survey shows visitors fear surprise delivery
fees.
Hypothesis: "If each item page states what shipping will cost, more shoppers
will complete checkout, because surveyed visitors say unknown delivery fees
make them hesitate."
Primary: checkout completion rate. Secondary: add-to-cart rate. Guardrails:
average order value, return rate. Sample: computed from the current completion
rate and the smallest lift that would justify the change (see below).
Duration: from the sample and the expected traffic (see below). Split: 50/50.

## Scoring ideas

Rate every idea on 3 scales, each running 1 to 10:

| Score | 10 means | 1 to 3 means |
|-------|----------|--------------|
| Impact | could double conversion | under a 10 percent lift |
| Confidence | proven by earlier research or an earlier experiment | a hunch |
| Ease | a text change | major engineering |

Priority = (impact + confidence + ease) / 3.

Optional weighted priority = (2 x impact + 1.5 x confidence + ease) / 4.5.

Cosmetic ideas (colors, fonts) almost never produce large effects and rarely
reach significance. Put them at the bottom whatever their score.

### Examples

- Rebuild the top banner using phrases lifted from customer interviews.
  Scores (impact / confidence / ease): 6 / 7 / 8. Priority
  21 / 3 = 7.0. Weighted 2x6 = 12, 1.5x7 = 10.5, plus 8, giving
  30.5 / 4.5 = 6.78.
- Recolor the button (green becomes orange). Scores (impact /
  confidence / ease): 2 / 3 / 10. Priority 15 / 3 = 5.0. It goes below the
  research-based ideas, because cosmetic tweaks seldom move conversion
  enough to detect.

## Statistics

- Compute the sample size before launch. Inputs: today's conversion rate, the
  minimum lift you would act on, 80 percent power, and a 95 percent two-sided
  confidence level.
- Per-variant sample for two proportions:
  n = (1.96 + 0.84)^2 x [p1(1 - p1) + p2(1 - p2)] / (p2 - p1)^2,
  where p1 is the current rate and p2 the rate you hope to reach.
- Example: current rate 3 percent, hoping for a 20 percent relative lift
  (3.6 percent): about 13,900 visitors per variant. Hoping for a 40 percent
  lift (4.2 percent): about 3,800 per variant.
- Halving the detectable effect roughly quadruples the traffic needed. Sites
  with little traffic should test big, bold changes.
- The formula above gives the sample for an equal split. For an uneven split
  with k = n2 / n1, use
  n1 = (1.96 + 0.84)^2 x [p1(1 - p1) + p2(1 - p2) / k] / (p2 - p1)^2
  and n2 = k x n1.
- Duration = total sample / expected eligible visitors per day in the test.
  Round up to whole business cycles, so that both weekdays and weekends are
  included.
- Each added version or element combination needs its own sample. Run more than
  2 only when expected traffic supplies every sample in a duration the user
  accepts. Otherwise recommend a plain two-version test of one big change.

## Stopping and honesty

- The visitor target and the end date are locked before launch. Report the
  result of that planned test, whatever it is.
- **Early stop request.** Example: on day 2 of a test planned for 14 days, the
  dashboard claims 96 percent confidence for the challenger, and the user wants
  to ship it. Decline to call the test. Tell the user to finish the 14 days and
  the planned sample. Explain that confidence swings wildly early on, and
  stopping the first time it crosses a line produces many false winners.
- **Rerun until it wins, or hide a flat result.** Decline. The planned test's
  outcome is reported as it stands.

## Reporting a finished test

Include:

- Raw counts and rates per variant
- The confidence interval and the confidence level
- Whether the gain is large enough to justify rolling it out
- What it says about customers
- The decision: roll it out, refine it, or abandon it

Add a row to the learnings log:

| Test | Hypothesis | Result | Learning | Where else it applies |
|------|------------|--------|----------|-----------------------|

A winning variant becomes the new control.

### Flat result, or the original version comes out ahead

1. Log the learning.
2. Check whether the sample was too small or tracking was broken.
3. Go back to research and ask why the change did not help.
4. Propose a bigger change on the same page. Do not abandon the page.

## Running a program

- **Roles:** someone who leads the program, a researcher, a designer, a
  developer, and an analyst.
- **Common pushback and replies:**
  - "We already know what works." Tests have surprised every team that ran
    them. A test costs less than a wrong redesign.
  - "Testing is slow." One test on a high-traffic page can pay for the program.
  - "The boss prefers version A." Seniority does not decide tests. Data does.
  - "Competitor X does it." Their page is a hypothesis, not proof.
- **Early wins:** start on the highest-traffic pages, where results arrive
  fastest.
- **Tool types:** point-and-click tools aimed at marketers, large experiment
  platforms for enterprises, feature-flag services built for engineers, and
  tools a team writes itself. Do not name commercial products.
- **What a good tool offers:** editing without code, trustworthy statistics,
  audience segment targeting, a link to the analytics stack, no flash of the
  original page, and a way to keep experiments from overlapping.
