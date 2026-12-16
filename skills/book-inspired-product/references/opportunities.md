# Opportunities: questions, severity, ranking, the assessment

## 7 questions for a new opportunity or request

1. Which business objective does it serve?
2. Who exactly is the target customer?
3. Which problem does it solve, and how bad is that problem?
4. How will success be measured, with a number and a date?
5. What do customers do today instead?
6. Why is this company in a good position to solve it?
7. What are the main risks and dependencies?

Reject weak answers and ask again:

- "A competitor has it."
- "An executive wants it."
- A vague segment such as "all users" or "SMBs".
- A solution written as if it were a problem ("users need a bulk export").
- Success that cannot be measured ("users will be happier").

## Severity scale (4 levels)

| Level | Meaning |
| --- | --- |
| 4 | Customers already pay, or give up hours, to work around it |
| 3 | Customers say it hurts when asked about the area |
| 2 | Customers notice it only when you point it out |
| 1 | Customers do not care |

## Ranking several opportunities

Severity-by-impact grid:

| | Low impact | High impact |
| --- | --- | --- |
| High severity | Fit in when cheap | Start discovery now |
| Low severity | Do not pursue | Look for a sharper problem first |

When the user wants numbers, score each factor from 1 to 5 and add up
weight times score (the weights are unsourced defaults; set them to the
team's priorities):

| Factor | Weight |
| --- | --- |
| Severity | 30% |
| Business impact | 25% |
| Strategic fit | 20% |
| Feasibility | 15% |
| Timing | 10% |

Worked check (invented):

| Factor (weight) | Idea A score | A points | Idea B score | B points |
| --- | --- | --- | --- | --- |
| Severity (0.30) | 5 | 1.50 | 3 | 0.90 |
| Business impact (0.25) | 3 | 0.75 | 4 | 1.00 |
| Strategic fit (0.20) | 4 | 0.80 | 3 | 0.60 |
| Feasibility (0.15) | 3 | 0.45 | 5 | 0.75 |
| Timing (0.10) | 3 | 0.30 | 4 | 0.40 |
| Total | | **3.80** | | **3.65** |

Idea A ranks first.

Always add: these numbers look more exact than they are. Use them to give
the discussion a shape, not to make the decision. Also compare each
opportunity with the next-best thing the same team could work on instead.

## The one-page assessment

Header: opportunity name, date, author.

1. **Business objective**: which company goal it moves.
2. **Target customer**: a precise segment.
3. **Problem and severity**: the customer problem in the customer's terms,
   with a level from the 4-level scale. If the request came as a feature,
   restate it as the problem behind it.
4. **Success metrics**: a number and a date, for example "from X to Y by
   end of quarter".
5. **Current alternatives and switching cost**: what customers do now, and
   what it costs them to change.
6. **Why us**: the company's advantage.
7. **Top 3 risks**: each with how discovery will test it.
8. **Recommendation**: pursue, defer or decline, with the reasons.

Keep the first draft short. Turn each open point into a
question for discovery instead of guessing.

### Example: sales asks for bulk invoice export (invented)

Header: Bulk invoice export, 2026-12-15, product team.

1. Objective: cut churn among freelancers in their first year.
2. Customer: freelancers who send 20 or more invoices a month and hand
   them to an accountant.
3. Problem: at the end of each quarter these freelancers spend time getting
   every invoice to their accountant. Severity level 4 if interviews confirm
   they pay for a workaround (manual downloads, a paid add-on); level 3 if
   they only report the pain. Confirm in 5 interviews.
4. Metric: time to hand over a quarter's invoices falls from about 40
   minutes to under 5 minutes for 60% of this segment by 2027-03-31.
5. Alternatives: one-by-one downloads, a spreadsheet kept by hand, a paid
   add-on. Switching cost is low.
6. Why us: the invoices are already in the product.
7. Risks: value (is export the real need, or a direct link to the
   accountant? test with a prototype); feasibility (large exports; 2-day
   spike); viability (data protection in file transfer; legal review).
8. Recommendation: pursue in discovery, because the segment is large and
   the workaround is costly. Do not commit to a build until the value test
   passes.
