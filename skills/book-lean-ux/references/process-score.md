# Process score

Use this file when the user gives a UX process, a design plan or a team
workflow and wants an assessment.

## Scope check

Score only a UX process, a design plan or a team workflow. For anything else
(a single screen, a piece of code, a business plan with no design work), do
not give a score. Say which input the score needs.

## The 8 questions

Answer each with yes or no. Each yes is worth 1.25 points. The maximum is 10.

| # | Question | A yes looks like |
|---|---|---|
| Q1 | Are the team's assumptions written down? | A board, list or log of beliefs that everyone can see |
| Q2 | Is there a prediction that a test can prove wrong? | A recorded hypothesis with a metric, a target, and pass and fail lines set before its test |
| Q3 | Does each test use the lowest polish that answers its question? | Paper or a clickable mockup before built code |
| Q4 | Does the whole team take part in design? | Engineers, testers, analysts and stakeholders sketch too |
| Q5 | Does the team talk to users every sprint? | Research sessions on a steady sprint rhythm |
| Q6 | Is success measured as a change in user behavior? | Outcome metrics, not counts of features or stories |
| Q7 | Does discovery work feed the sprint process? | A discovery track that hands tested designs to delivery |
| Q8 | Can the team name a prediction it recently proved wrong? | A recent failed hypothesis and the decision it caused |

Score = (number of yes answers) x 1.25.

## Bands

The bands go by the number of yes answers.

| Yes answers | Score | Band |
|---|---|---|
| 8 | 10 | Mature learning practice. The team tests, learns and changes course as routine. |
| 6 or 7 | 7.5 or 8.75 | Established practice with gaps. Most parts work. Fix the named gaps to reach the top band. |
| 4 or 5 | 5 or 6.25 | Partial practice. Predictions exist, but criteria are loose or tests are too polished. Design or research still sits apart from the rest of the team. |
| 0 to 3 | 0 to 3.75 | Document-driven. Heavy specs, untested beliefs, progress counted as items shipped, and no record of experiments. |

## Fixes for each failed question

Give one concrete fix for every failed question. Adapt the wording to the
team's situation. Defaults:

- Q1: Hold a 45 minute session where the team writes beliefs on notes, one
  per note, and sorts them on a shared board.
- Q2: Rewrite the next story as a hypothesis with a metric, a target and pass
  and fail lines (see `assumptions-and-hypotheses.md`).
- Q3: Replace the next planned coded prototype with paper screens or a
  clickable mockup, unless the question is about live behavior at scale.
- Q4: Run a timed sketching session where every role draws (see
  `team-sketching.md`).
- Q5: Book 3 to 5 user sessions in every sprint, on a fixed day.
- Q6: Swap the delivery count for one behavior metric with a baseline value and a
  target (see `outcome-metrics.md`).
- Q7: Set up discovery work that overlaps delivery and hands it tested
  designs (see `sprints-and-backlog.md`).
- Q8: Keep a hypothesis log and review failed entries at each sprint end.

## Report format

```
Process score: <score> / 10 (<band>)

Passed: Q.. Q.. ...
Failed:
- Q<n> <question>: <fix>
- ...
Next step: <the one fix to start with>
```

Every report names the score, every failed question and one fix for each.
