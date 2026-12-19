# Plan file and document skeletons

Each file lives under `docs/` in the project. Build a file from its
skeleton only when it does not exist. Keep every heading of the skeleton,
also when a section is still empty.

## Status values

| Value | Meaning |
|-------|---------|
| `pending` | The stage has not started. |
| `in-progress` | Work on this stage is under way at the user's request. |
| `awaiting-evidence` | Paused until the user supplies proof or figures that are real. |
| `done` | The stage documents are approved and written. |
| `deferred: <reason>` | The user postponed the stage. The reason follows the colon. |
| `skipped: <reason>` | The user decided to leave this stage out, with a reason after the colon. Never used for stage 6 or stage 10. |

## docs/CREATE-WEBSITE-PLAN.md

```markdown
# Create website plan

## Intake context

- Offer and buyer:
- Earlier positioning or customer documents:
- Conversion goal:
- Scope (landing page or multi-page site):
- Tech stack and code location:
- Real proof available:
- Importance of visual craft:

## Stage status

| Stage | Method | Status | Document | Date |
|-------|--------|--------|----------|------|
| 1. Audience and goal | segment scoring and page jobs | pending | docs/MARKETING.md, docs/CUSTOMER.md | |
| 2. Core message | visitor-centered narrative | pending | docs/POSITIONING.md, docs/WEBSITE.md | |
| 3. Memorability | six-factor recall check | pending | docs/POSITIONING.md | |
| 4. Visual direction | strongest-screen-first art direction | pending | docs/DESIGN.md | |
| 5. Typography | type pairing and scale | pending | docs/DESIGN.md | |
| 6. Design system | tokens and components | pending | docs/DESIGN.md | |
| 7. Usability | heuristic audit | pending | docs/DESIGN.md | |
| 8. Conversion | objection table and proof ranking | pending | docs/WEBSITE.md, docs/EXPERIMENTS.md | |
| 9. Lead quiz | scored quiz funnel | pending | docs/WEBSITE.md, docs/MARKETING.md | |
| 10. Launch review | first-visit gate review | pending | docs/WEBSITE.md | |

## Decision log

| Date | Stage | Decision | Reason |
|------|-------|----------|--------|

## Next actions

- [ ]
```

An optional stage gets its own row, with a stage name that starts with
`Optional:`, for example `Optional: Persuasion audit`. Put it after the core
stage where it was offered.

## docs/MARKETING.md

```markdown
# Marketing

## Target segment

## Customer profile

## Differentiator

## Conversion goal

## Follow-up email sequences
```

## docs/CUSTOMER.md

```markdown
# Customer

## Segments and best-fit customer
```

## docs/POSITIONING.md

```markdown
# Positioning

## Alternatives and unique value

## Narrative

## Pitch sentence

## Key messages per surface
```

## docs/WEBSITE.md

```markdown
# Website

## Page list

## Page briefs

## Objection table

| Objection | Answer | Where on the page | Owner | Priority |
|-----------|--------|-------------------|-------|----------|

## Persuasion audit

## Quiz funnel

## Launch review

### Verdict

### Cuts (ranked)

### Fixes

| Fix | Blocks launch | Owner | Priority |
|-----|---------------|-------|----------|
```

## docs/DESIGN.md

```markdown
# Design

## Visual direction

## Typography

## Design tokens

## Components

## Usability findings

| Page | Issue | Severity (0-4) | Fix | Owner | Priority |
|------|-------|----------------|-----|-------|----------|

## Performance and interaction notes
```

## docs/EXPERIMENTS.md

```markdown
# Experiments

## Test cards

| Hypothesis | Change | Metric | Owner | Priority |
|------------|--------|--------|-------|----------|

## Test backlog

- [ ]
```
