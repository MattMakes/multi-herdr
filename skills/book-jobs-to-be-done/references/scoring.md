# Maturity score

The score is a whole number between 0 and 10: 7 checks and 3 depth points, 1 point
each.

## The 7 checks

| # | Passes when |
|---|---|
| C1 | A three-slot job statement exists, and customer evidence backs it |
| C2 | The team has done timeline interviews about the past with recent buyers or recent cancellers |
| C3 | Push, pull, anxiety and habit are all mapped |
| C4 | The competition list includes other-category options and workarounds, not only same-category rivals |
| C5 | Metrics for buying and metrics for ongoing use sit in separate groups |
| C6 | Each feature, planned or live, is tied to the job step it advances |
| C7 | Metrics measure progress on the job (completion, time to complete), not only activity |

## The 3 depth points

| # | Passes when |
|---|---|
| D1 | Functional, emotional and social dimensions all have evidence |
| D2 | The statement is free of product, brand and solution names |
| D3 | Doing nothing appears as an option in the competition list |

## How to score

1. Mark each check and depth point pass, fail or unknown.
2. For each unknown, ask 1 direct question about it. A fleet worker sends the
   question to the orchestrator and does not wait for a person in the chat.
   Never count an unknown as a pass.
3. If unknowns remain when you must answer, give the score with the unknowns
   as fails, and also the score if they pass (for example "3, or 4 if C6
   passes").
4. Map the score to a band:

| Score | Band |
|---|---|
| 9 to 10 | strong |
| 8 | between partial and strong, closer to strong |
| 7 | between partial and strong, closer to partial |
| 5 to 6 | partial |
| 4 | between product-first and partial, closer to product-first |
| 0 to 3 | product-first |

## Output

```
Score: N/10 (band)
Failed:
- C3 forces: only pull is mapped. Fix: map push, anxiety and habit from interview quotes.
- ...
Unknown:
- C6: ask whether each feature is linked to a part of the job.
```

Give exactly 1 fix for each failed check and each failed depth point.

## Fixes to choose from

- C1: write the three-slot statement from interview quotes.
- C2: run timeline interviews with recent buyers and recent leavers. Stop when
  new interviews add no new circumstance or force, and report the count.
- C3: fill all 4 rows of the forces table.
- C4: add other-category options and workarounds to the competition map.
- C5: split metrics into a purchase group and a repeated-use group.
- C6: tag each feature with the step of the job it advances, and question
  the ones with no tag.
- C7: replace each activity metric with its job-based version.
- D1: interview for the missing dimension. Mark it unknown until then.
- D2: rewrite the statement without the product or solution.
- D3: add a "does nothing" row to the competition map.
