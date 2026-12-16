# Document templates

Every file lives in `docs/` with an upper-case name. When you create a file,
put in each heading listed for it below. Complete only what the active
stage is responsible for, and put the line `_Not started._` under each other heading.

In a shared file, mark the sections this skill owns with the line
`Owner: wf-design-code-architecture` as a visible text line under the heading. Change only
those sections. Copy every other byte of the file unchanged.

Every suggestion is a table row or a tick-box item with an owner and a
priority (P1 high, P2 medium, P3 low).

## docs/ARCH-JOURNEY.md (tracker)

```markdown
# Architecture Journey

## Context
App purpose and differentiator:
Stack (language, framework, mapping layer, database):
Year-1 users and main actions:
Outside services:
Source of truth and read-side needs:
Demand check:
Teams and wanted plan depth:

## Stages
| # | Stage | State | Date | Notes |
|---|---|---|---|---|
| 1 | Module boundaries | pending | | mandatory |
| 2 | Business model | pending | | mandatory |
| 2T | Team alignment | pending | | optional |
| 3 | Capacity sizing | pending | | |
| 4 | Persistence | pending | | |
| 5 | Module depth | pending | | |
| 6 | Failure handling | pending | | |
| 7 | First slice and habits | pending | | |
| 8 | First-release scope | pending | | |

## Key choices
| Date | Stage | Choice | Picked option |
|---|---|---|---|

## Next actions
- [ ] <action> (owner: <name>, priority: P1)
```

States: `pending`, `in progress`, `done`, `waiting on evidence`,
`deferred: <reason>`, `skipped: <reason>`.

## docs/ARCHITECTURE.md

```markdown
# Architecture

## System context
## Layer map
### Layer violations
| Module | Wrong dependency | Fix | Owner | Priority |
|---|---|---|---|---|
## Business contexts
### Context map
### Glossary
| Term | Meaning | Code name | Context |
|---|---|---|---|
## Capacity
## Persistence
## Choice log
| Date | Choice | Reason | Rejected options |
|---|---|---|---|
```

## docs/RELIABILITY.md

```markdown
# Reliability

## Dependencies
| Dependency | Connect timeout | Read timeout | Breaker | Pool | Retry rule | Degraded behaviour |
|---|---|---|---|---|---|---|
## Resource findings
## Health and metrics
## Release practice
```

## docs/TECH-DEBT.md (shared)

This skill owns these sections:

```markdown
## Design smells
| Smell | Where | Proposed fix | Owner | Priority |
|---|---|---|---|---|
## Agreed conventions
## Debt budget policy
## Deferred items ledger
| Item | Why deferred | Revisit trigger | Owner | Priority |
|---|---|---|---|---|
```

## docs/TESTING.md (shared)

This skill owns these sections:

```markdown
## Test strategy
## First end-to-end path
## CI checks
```

## docs/OPERATIONS.md (shared, stage 2T only)

This skill owns this section:

```markdown
## Team structure
| Team | Contexts owned | Contact for cross-team changes |
|---|---|---|
```
