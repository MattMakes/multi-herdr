# Documents

All files live in the project's `docs/` folder. The tracker belongs to
this journey alone. The other five are shared with other work, so this
skill only touches the sections listed as its own.

These skeletons are this skill's own. Other tools may use other heading
names. If a shared file exists with different headings, keep its headings
as they are, add the missing sections of this skill at the end of the
file, and tell the user.

Before each write, read the file again. If it changed after the draft was
shown (for example, another journey wrote to it), show the user the new
result and ask again before writing.

## Section ownership

| File | Section | Written by |
|------|---------|------------|
| WEBSITE.md | Objections and Counters | stage 1, optional A |
| WEBSITE.md | Audit Issues | stages 2, 6, 8, optional D |
| DESIGN.md | Usability Issues | stages 2, 8 |
| DESIGN.md | Tokens | stage 3 |
| DESIGN.md | Components | stage 3, optional B, C |
| DESIGN.md | Type | stage 4 |
| POSITIONING.md | Story Frame | stage 5 |
| POSITIONING.md | One-Sentence Pitch | stage 5 |
| POSITIONING.md | Key Messages | stage 7 |
| METRICS.md | Funnel | stage 1 |
| METRICS.md | Main Metric | stage 1 |
| METRICS.md | Speed Baselines | stage 6, stage 4 (font budget row) |
| EXPERIMENTS.md | Idea Backlog | every stage appends rows |
| EXPERIMENTS.md | Test Cards | journey close |

Any section not in this table is never changed by this skill.

## docs/WEBSITE-CONVERSION-JOURNEY.md (tracker)

```markdown
# Website Conversion Journey

Status: open

## Context
- Page or flow in scope:
- Target action:
- Problem in the user's words:
- Numbers known:
- Visitor feedback available:
- Weekly visits:
- Most frequent complaint:
- Brand or positioning notes:
- Live material shared:
- Evidence mode: split tests | qualitative and heuristic

## Stages
| # | Stage | State | Documents | Date |
|---|-------|-------|-----------|------|
| 1 | Visitor research (gate) | pending | WEBSITE, METRICS, EXPERIMENTS | |
| 2 | Usability review | pending | WEBSITE, DESIGN, EXPERIMENTS | |
| 3 | Visual hierarchy | pending | DESIGN, EXPERIMENTS | |
| 4 | Readable type | pending | DESIGN, METRICS, EXPERIMENTS | |
| 5 | Message | pending | POSITIONING, EXPERIMENTS | |
| 6 | Speed | pending | METRICS, WEBSITE, EXPERIMENTS | |
| 7 | Memorability | pending | POSITIONING, EXPERIMENTS | |
| 8 | Error prevention | pending | WEBSITE, DESIGN, EXPERIMENTS | |

## Decision Log
| Date | Stage | Choice | Reason |
|------|-------|--------|--------|

## Follow-ups
- [ ] (task) (owner: ) (priority: )
```

States: `pending`, `done`, `in-progress`, `skipped: <reason>`,
`awaiting-evidence`, `deferred: <reason>`. Stage 1 can never be
`skipped`. At close, `Status: open` becomes `Status: closed (<date>)`, or
`Status: closed, partial (<date>)` when a stage is deferred.

## docs/WEBSITE.md

```markdown
# Website

## Pages

## Objections and Counters
| Id | Group | Objection (visitor words) | Evidence | Counter | Owner | Priority |
|----|-------|---------------------------|----------|---------|-------|----------|

## Audit Issues
| Id | Page | Issue | Source (heuristic or check) | Severity 0-4 | Cites | Fix | Owner | Priority | State |
|----|------|-------|-----------------------------|--------------|-------|-----|-------|----------|-------|
```

`Group` is trust, price, fit, timing or effort. `Evidence` is `observed`
or `assumed`. `Cites` is a stage 1 row id: an objection id (`O1`) or a
funnel id (`F1`).

## docs/DESIGN.md

```markdown
# Design

## Usability Issues
| Id | Page | Issue | Heuristic | Severity 0-4 | Cites | Fix | Owner | Priority | State |
|----|------|-------|-----------|--------------|-------|-----|-------|----------|-------|

## Tokens
### Spacing
### Color
### Shadows

## Components
| Component | Decision | Cites | Owner | Priority | State |
|-----------|----------|-------|-------|----------|-------|

## Type
- Typefaces:
- Body size:
- Line length:
- Line height (body / headings):
- Scale ratio:
- Font loading plan:
- Font weight budget:
```

## docs/POSITIONING.md

```markdown
# Positioning

## Story Frame
- Want:
- Problem (outer / inner / why it is wrong):
- Helper (empathy / authority):
- Plan:
- Direct call to action:
- Transitional call to action:
- Failure:
- Success:

## One-Sentence Pitch

## Key Messages
| Page area | Message | Simple | Unexpected | Concrete | Credible | Emotional | Story | Total | Source of figures | Cites | Owner | Priority | State |
|-----------|---------|--------|------------|----------|----------|-----------|-------|-------|-------------------|-------|-------|----------|-------|
```

`Source of figures` names the source and context (who measured, when,
how) of each factual figure in the message, or `none` when it has none.

## docs/METRICS.md

```markdown
# Metrics

## Funnel
| Id | Step | Visits | Pass-on rate | Evidence | Source | Note |
|----|------|--------|--------------|----------|--------|------|

`Id` is `F1`, `F2`, ... An id is never renumbered or reused: a renamed
step keeps its id, and a removed step keeps its row with the note
`removed`, so every citation still resolves. `Evidence` is `observed` or
`assumed`, and `Source` names where the number comes from.

## Main Metric
- Metric:
- Current value:
- Target:

## Speed Baselines
| Measure | Baseline | Target | Source | Date |
|---------|----------|--------|--------|------|
```

## docs/EXPERIMENTS.md

```markdown
# Experiments

## Idea Backlog
| Id | Idea | Cites | Impact | Confidence | Ease | Score | Success metric | Owner | Priority | State |
|----|------|-------|--------|------------|------|-------|----------------|-------|----------|-------|

## Test Cards
```

A test card, added at journey close. Split tests mode:

```markdown
### <Id>: <idea>
- Hypothesis: because <stage 1 finding>, changing <element> will move <metric>.
- Success metric (fixed before start):
- Minimum detectable effect:
- Sample size per variant (fixed before start):
- Duration: one full business cycle, at least <n> days
- Confidence required: 95%
- Rule: no look at results before the planned end.
- Owner:
```

Qualitative and heuristic mode:

```markdown
### <Id>: <idea>
- Hypothesis: because <stage 1 finding>, changing <element> will remove <objection or friction>.
- Method (interviews, recordings or usability sessions):
- Number of sessions (fixed before start):
- Success signal (fixed before start):
- Limit: this shows whether visitors still meet the problem, not the size of a change in conversion.
- Owner:
```

Score is the mean of impact, confidence and ease, each 1 to 10.
