# Sprints and backlog

## Two tracks

- A discovery track runs exactly one sprint before the delivery track.
- Discovery tests designs. Only a design that passed its test goes into the
  delivery backlog.
- A design that failed is dropped, given a new direction, or tested again.
- Besides its acceptance criteria, every user story records its hypothesis,
  its success metric and the discovery test that checked it (see the story
  template in `assumptions-and-hypotheses.md`).

Warn the team about two traps:

- A design-only phase that must finish before engineering starts.
- A discovery track more than one sprint ahead of delivery.

## Backlog board

Columns, left to right:

| Assumptions | Hypotheses | Testing | Passed | Failed | In delivery |
|---|---|---|---|---|---|

At each grooming session:

1. Decide for every failed hypothesis: new direction or drop.
2. Re-rank the assumptions with the new evidence.
3. Estimate the effort of the experiment, not of the full feature.
4. Remove or re-rank any item that has not been tested for 3 sprints.

## Definition of done

A UX feature is done when all of these are true:

- The hypothesis behind it passed.
- 5 or more users tried the design.
- The team has named the success metric.
- Analytics measure that metric.
- The code passes the engineering quality checks.
- The feature is live.
- The team has written a plan to review results.

## After launch

| When | Action |
|---|---|
| Day 1 | Check that analytics record the metric |
| Week 1 | Compare early data with the target |
| Week 2 | Interview 3 users |
| Sprint end | Report pass, fail or inconclusive |
