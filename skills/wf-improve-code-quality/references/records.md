# Record files

Each record file has an uppercase name and sits in the docs folder.

The `ensure` command of `references/script-record-sections.md` holds the same
skeletons. It creates a missing file with every heading and adds a named
missing section to an existing file without touching anything else.

When a section already exists with other columns, add rows that match its
columns. If it has no `Owner` or `Priority` column, put them at the end of
the item text, for example `(owner: Dana, priority: P2)`.

## Tracker: IMPROVE-CODE-QUALITY-PLAN.md

All stages write to this file.

```text
# Improve code quality plan

## Context

## Stage status

| Stage | Method | Status | Record | Date |
| --- | --- | --- | --- | --- |

## Decisions

| Date | Stage | Choice | Reason |
| --- | --- | --- | --- |

## Next actions

- [ ] <task> (owner: <name>, due: <date>)
```

## TESTING.md

| Section | Owning stage | Content |
| --- | --- | --- |
| Testing approach | 1 | How tests run, change points, seams |
| Safety net map | 1 | Table: Module, Behavior pinned, Test file, Open gap |
| Characterization backlog | 1 | `- [ ]` items, each with module, risk, priority and owner |
| CI gates | 1, 2 | Checks that block a merge |

## TECH-DEBT.md

| Section | Owning stage | Content |
| --- | --- | --- |
| Debt ledger | All stages | Table: Item, Location, Risk, Type, Effort, Priority, Owner, Status |
| Smell inventory | 3 | Table: Smell, Refactoring, Location, Status |
| Code added beside untested code | 1 | Table: New code, Untested host, Reason, Plan to pin |
| Debt budget and fix-now policy | 6 | Effort set aside each iteration, and what gets fixed at once versus ticketed |
| Adopted conventions | 2, 6 | Naming and error rules the team accepted |

Ledger `Type` values: `defect`, `design`, `readability`, `hack`, `test-gap`,
`resilience`, `other`.

## ARCHITECTURE.md

This file may already exist with sections written by people. Add only the
sections below and keep every other one.

| Section | Owning stage | Content |
| --- | --- | --- |
| Layer map and violations | 5 | Table: Violation, Location, Fix, Status |
| Decision log | 5 | Dated decisions with reasons |
| System context and load | 8 | Load numbers, first bottleneck, scaling steps with triggers |
| Data and storage decisions | 9 | Isolation level, protected paths, other stores and sync |
| Bounded contexts | Domain | Contexts and how they talk |
| Domain glossary | Domain | Term, meaning, code name |

## RELIABILITY.md

| Section | Owning stage | Content |
| --- | --- | --- |
| Integration point audit | 7 | Table: Dependency, Timeout, Breaker, Own pool, Retry and backoff, Status |
| Queries and resource use | 7 | Slow or unbounded queries, pool sizes |
| Health checks and metrics | 7 | Deep health check, rate, errors, duration, symptom alerts |
| Deploy versus release | 7 | Feature flags, expand-then-contract schema steps |

Audit cell values: `ok`, `open`, `n/a`, or a short value such as `2s`.

## Write rules

1. Read the file first.
2. Write only the sections the current stage owns.
3. Never edit or delete a row, line or section that another stage or a
   person wrote. Add a new row that supersedes it when needed.
4. Keep sections you do not recognize exactly as they are.
5. Give every piece of advice its own `- [ ]` line or table line, with a named owner and a priority level.

Example: `TECH-DEBT.md` has one ledger line that a colleague wrote, and the
`Smell inventory` heading is absent. Stage 3 appends that heading plus the new smell lines,
and the colleague's line stays byte for byte the same.
