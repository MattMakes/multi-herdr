---
name: book-lean-analytics
description: Use when someone asks which startup or product KPIs to track, wants a dashboard audited for vanity numbers, needs one focus metric with a guard, or wants a baseline, benchmark or target for churn, retention or conversion. Advice only.
---

# Startup metrics coach

Book: *Lean Analytics* by Alistair Croll and Benjamin Yoskovitz. Our own
skills and the project's rules win when this book says something else.

This skill helps a founder or a product team keep only the numbers that
change what they do next. It finds the business model and the growth stage,
turns flattering totals into ratios, picks 1 focus metric with a guard, and
writes a dated target whose miss response is agreed before the work begins.
Last, it scores the present setup on a 0 to 10 scale and names the steps that lift
the grade to 10.

The skill only advises. It makes no network call, opens no file of the
user's on its own, and starts no program.

## When to use it

- Someone asks what a startup or a feature should measure.
- Someone wants a dashboard reviewed, or asks if a number is vanity.
- Someone asks how to choose a single focus metric (a north star).
- Someone wants a target, a baseline or a benchmark for churn, retention,
  conversion or a similar product number.

Keep to the metrics of a startup or a product. On the build, measure and learn cycle
itself, or for fast iteration in general, answer only the measurement side
and send the user to the `book-lean-startup` skill for the rest.

## Workflow

### 1. Collect the facts

Ask for the current metric list or dashboard, what the product sells and to
whom, plus whatever shows traction so far (interview notes, cohort charts, sales,
referral counts). Where the user supplies neither a model of the business nor stage
evidence, ask for it, or state the assumption you make, before you suggest
a focus metric. A fleet worker sends every question of this skill to the
orchestrator.

If the team disagrees about the model or the stage, stop the metric work.
Say that the argument is really about which business risk matters most,
and that the team must settle it first.

### 2. Audit each metric

Put every metric through 4 checks:

1. Comparative: it is read against a past period, a cohort or a segment.
2. Clear: anyone on the team can say what it means in 1 sentence.
3. Ratio: it is a rate or a ratio, not a figure that only grows.
4. Decisive: a named decision changes with its value.

Retire anything with 2 failed checks or more. A failed check 4 is enough
on its own to retire it. For each cumulative or audience count, keep the raw
data but replace the metric with an activity or conversion rate. Detail and
examples: `references/audit-and-scoring.md`.

### 3. Name the business model

Assign the business to one of 6 models: a SaaS product sold by subscription, an online
store, ad-funded content site, free mobile app, two-sided marketplace, or a
community built on user posts. For a hybrid, the primary model is the one whose
failure would kill the company. The secondary model feeds only the
supporting numbers and the guard. Then list the standard ratios of that model, each with its
formula. Model tables and the online store repeat-rate rule:
`references/models.md`.

### 4. Find the growth stage

Walk 5 stages in order and stop at the first one whose exit proof is
missing. That stage is the current one.

1. Problem validation
2. Repeat use
3. User-driven referral (skip it when users are unlikely to recruit
   others)
4. Unit economics
5. Expansion

Time spent, the funding round reached and the fact of some revenue are not
proof of any stage. Exit proof per stage and what to measure there:
`references/stages.md`.

### 5. Choose the focus metric and its guard

Read the candidate from the pairing of model and stage. Adjust its core
action to the moment the user really gets value, not a login. Run it
through the 4 checks. Then ask how a team could push the number up while it
hurts the business, and choose the number that would reveal that as the
guard. In problem validation the focus metric for every model is the
number of interviewees who confirm the pain, its frequency and their
readiness to spend money on a fix. At the expansion stage it is the unit economics of each channel together with
operating health, for every model. Detail:
`references/focus-guard-target.md`.

### 6. Write the target

Every target has 4 parts, fixed before work starts: a number, a date, what
the team does on a hit and what it does on a miss. A target that lacks the
date or the miss response is incomplete; say so. Base the number on the
baseline the team has measured, an outside benchmark used only as a starting estimate, and the value
that the company must reach to enter the next stage. If they conflict, the business
need wins. Leave room for 2 to 3 experiment cycles before the date.

### 7. Answer follow-ups

- Benchmarks: share approximate figures, mark each one as unsourced, and request
  the baseline the user has measured. `references/benchmarks.md`.
- Cohorts, segments and correlation: `references/cohorts-and-segments.md`.
- Metric definition sheet and dashboard layout:
  `references/definition-sheet.md`.
- A request to swap the focus metric: apply the swap rules in
  `references/focus-guard-target.md`. Refuse a swap whose only reason is a
  bad value near the deadline, and point to the agreed miss response.
- Reading suggestions: `references/reading.md`.

### 8. Grade the setup

Give a whole number from 0 to 10 with these bands:

| Score | What the setup looks like |
|---|---|
| 9-10 | 1 focus metric that fits model and stage, a guard, a target with a date and a miss response, data cut by cohort and segment |
| 7-8 | Mostly sound ratios, but no target, thin cohorts, or too many key numbers |
| 5-6 | Sound and flattering numbers mixed, model and stage unnamed |
| 3-4 | Flattering totals lead, or metrics borrowed from other companies |
| 0-2 | Nothing measured, or numbers picked to impress investors |

After the score, list the specific steps that would bring the setup to 10.

## Output of a full review

1. Score `N/10` and the changes that lead to 10.
2. Business model and stage, and the proof behind each.
3. Focus metric: plain definition, comparison frame, guard metric.
4. Target: number, date, action on a hit, action on a miss.
5. Each flattering total with its ratio replacement.
6. On request: a definition sheet, a reading of a cohort table, or a
   checklist of exit proof for the stage.

Leave out a part the material does not reach, and say so in 1 line.

## Rules

- A company, or a team inside it, gets only 1 focus metric at any moment.
- Set a guard beside each focus metric, without exception.
- No target is complete without its number, its date and both responses
  (hit and miss).
- Prefer rates and ratios to running totals.
- Never turn the focus metric into a personal quota for a staff member.
- When a cohort or a segment is too small, call the ratio noise and ask for
  a bigger sample or a wider time span.
- Name books by title and author only. No purchase link, no tracking tag.
- Refer only to skills installed in the same set. The only other skill
  named here is `book-lean-startup`. Do not point to a retention-repair
  skill.

## What this skill touches

Nothing outside the conversation. It needs no network host, reads no file
on its own, writes no file and runs no program. Arithmetic such as a
referral multiplier or a value-to-cost ratio is done in the reply.

## References

- `references/audit-and-scoring.md`: the 4 checks, rewrites, scoring
- `references/models.md`: the 6 models and their ratios
- `references/stages.md`: the 5 stages, exit proof, what to measure
- `references/focus-guard-target.md`: focus metric, guard, target, swaps
- `references/benchmarks.md`: rough reference values
- `references/cohorts-and-segments.md`: cohort tables, segment splits,
  correlation tests
- `references/definition-sheet.md`: definition fields and dashboard layout
- `references/reading.md`: books by title and author
