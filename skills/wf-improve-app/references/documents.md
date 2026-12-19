# Plan file, stage states and document skeletons

All files live in the project's docs folder (`docs/` unless the project uses another name). These skeletons are written for this skill. Other journeys that share a document may use more headings. Keep theirs as they are.

## Stage states

Each stage row in the plan file holds exactly one of these values:

| Value | Meaning |
|---|---|
| `pending` | Not started. |
| `in-progress` | The owner chose to proceed. Work is under way. |
| `awaiting-evidence` | On hold: the owner still owes the data it needs. |
| `done` | Draft approved and results saved. |
| `deferred: <reason>` | Postponed. The reason is required. |
| `skipped: <reason>` | Not run. The reason is required. Never valid for stage 1. |

## Plan: `docs/APP-EXPERIENCE-JOURNEY.md`

Only this skill reads or writes this file.

```markdown
# App Experience Journey

Status: open | closed (<date>)

## Context

- App and the user goal, in the users' own words:
- Weakest spot:
- Evidence on hand:
- Platforms:
- Selling or upsell screens, and whether their claims are true today:
- Flow with the most drop-off or tickets:
- Existing customer, design or positioning documents:

## Stages

| # | Stage | Method | Status | Target documents | Date |
|---|---|---|---|---|---|
| 1 | Customer goal | built-in: goal statement | pending | CUSTOMER.md | |
| 2 | Usability friction | built-in: screen-by-screen heuristic check | pending | DESIGN.md audit rows, EXPERIMENTS.md backlog rows | |
| 3 | Error-proof design | built-in: slip and mistake guards | pending | DESIGN.md audit rows, EXPERIMENTS.md backlog rows | |
| 4 | Visual clarity | built-in: grayscale hierarchy pass | pending | DESIGN.md token and component rows, EXPERIMENTS.md backlog rows | |
| 5 | Interaction feedback | built-in: trigger, rules, feedback and modes | pending | DESIGN.md inventory rows, EXPERIMENTS.md backlog rows | |
| 6 | In-product wording | built-in: SUCCESs copy scoring | pending | POSITIONING.md message rows, EXPERIMENTS.md backlog rows | |
| 7 | Honest persuasion | built-in: Cialdini principle check | pending | POSITIONING.md message rows, EXPERIMENTS.md backlog rows | |
| 8 | Perceived speed | built-in: Core Web Vitals targets | pending | DESIGN.md performance rows, EXPERIMENTS.md backlog rows | |
| 9 | Final critique | built-in: first-time user walkthrough | pending | PRODUCT.md roadmap rows, DESIGN.md audit rows, EXPERIMENTS.md backlog rows | |

Optional stages are added as rows `O1`, `O2`, ... when the owner accepts them.

## Decision Log

| Date | Stage | Decision | Reason |
|---|---|---|---|

## Next Steps

- [ ] <action> (owner: <name>, priority: P1|P2|P3)
```

## Shared documents

Each skeleton lists every heading this skill creates when the file is missing. The right column names the stages that own each section. A section with no owner here is created empty for other journeys and is never filled by this skill.

### `docs/CUSTOMER.md`

| Heading | Content | Owned by |
|---|---|---|
| `# Customer` | Title | |
| `## Segments` | Who the users are | none |
| `## Job Statement` | One sentence: situation, motivation, outcome. No product name. | stage 1 |
| `## Job Dimensions` | Practical, emotional, social. A shortfall note for each. | stage 1 |
| `## Competing Alternatives` | Table: alternative, why people pick it, where it falls short | stage 1 |
| `## Evidence` | Sources and dates | none |

### `docs/DESIGN.md`

| Heading | Content | Owned by |
|---|---|---|
| `# Design` | Title | |
| `## Principles` | Short design rules | none |
| `## UX Audit Findings` | Table: issue, heuristic/source, severity (0-4), fix, owner, priority, status | stages 2, 3, 8, 9 |
| `## Tokens` | Spacing steps, color shades, shadow values | stage 4 |
| `## Components` | Table: component, decision, status | stage 4 |
| `## Microinteraction Inventory` | Table: interaction, trigger, rules, feedback, loops and modes, fix, status | stage 5 |

Stage 8 records its rows in `## UX Audit Findings` with the source `performance`, ordered by impact.

### `docs/POSITIONING.md`

| Heading | Content | Owned by |
|---|---|---|
| `# Positioning` | Title | |
| `## Audience` | Who it is for | none |
| `## Key Messages` | Table: surface, message, owner, priority, status | stages 6, 7 |

### `docs/EXPERIMENTS.md`

| Heading | Content | Owned by |
|---|---|---|
| `# Experiments` | Title | |
| `## Experiment Backlog` | Table: idea, source finding, impact, confidence, ease, score, success metric, owner, priority, status | every stage from 2 on |
| `## Results` | Finished tests | none |

Score each of impact, confidence and ease from 1 to 10. The score is their average.

### `docs/PRODUCT.md`

| Heading | Content | Owned by |
|---|---|---|
| `# Product` | Title | |
| `## Vision` | Where the product goes | none |
| `## Outcome Roadmap` | Table: outcome/problem, served goal, priority, owner, status | stage 9, optional stages |
