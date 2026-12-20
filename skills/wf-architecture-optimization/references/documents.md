# Document skeletons

When a file does not exist yet, write all of its headings from below and
complete only what belongs to the active stage. In a file that exists, edit just the
sections this program owns (marked "owner: overhaul"). Leave all other
sections, including any heading that is not listed here, unchanged.

Give each proposal row 2 fields: an owner and a priority from P1 to P3.

## docs/SPEED-OVERHAUL-TRACKER.md (owner: overhaul, whole file)

```markdown
# Speed overhaul tracker

## Context
System purpose, cost of slowness, evidence, painful flows and their
modules, test status, stack, traffic (see PERFORMANCE.md), stages wanted.

## Stages
| # | Stage | State | Unlocked by |
|---|---|---|---|
| 1 | Safety nets and measurement | pending | - |
| 2 | Boundaries | pending | stage 1 tests |
| 3 | Module depth | pending | stage 1 tests |
| 4 | Refactoring | pending | stage 1 tests |
| 5 | Bottlenecks | pending | stage 1 baseline |
| 6 | Data layer | pending | stage 1 baseline |
| 7 | Failure resilience | pending | - |
| 8 | Habits and guards | pending | - |

## Safety nets
- Behavior net: <status>
- Speed net: <status>

## Decisions
| Date | Stage | Decision | Chosen option | Reason |
|---|---|---|---|---|

## Next actions
- [ ] <action> (owner: <name>, priority: <P1-P3>, due: <date>)

## Status
open
```

The State column takes 6 values only: `done`, `pending`, `skipped: <reason>`,
`in-progress`, `deferred: <reason>` and `awaiting-evidence`.
Row 1 never holds `skipped`. Each `awaiting-evidence` row has a matching
next-action item, which states what evidence is needed, who brings it, and by when.

## docs/PERFORMANCE.md (owner: overhaul, whole file)

```markdown
# Performance

## Baselines and targets
| Flow | Metric | Baseline | Target | Tool |
|---|---|---|---|---|

## Observed load
Mean and peak requests per second, data size, growth rate.

## Resource checks
| Resource | Utilization | Saturation | Errors |
|---|---|---|---|

## Hotspots
| Hotspot | Share of time | Candidate fix | Amdahl bound | Cost | Owner | Priority |
|---|---|---|---|---|---|---|

## Change log
| Date | Change | Metric | Before | After | Spread | Verdict |
|---|---|---|---|---|---|---|
```

Verdict is `keep` or `revert`. Example row for an index that does not help:
`| 2026-12-15 | add index on report.created | p95 /report | 820 ms | 815 ms | 30 ms | revert |`.

## docs/TESTING.md (owner: overhaul, whole file)

```markdown
# Testing

## Coverage map
| Flow or behavior | Tests | Kind |
|---|---|---|

## Coverage backlog
| Module | Why needed | Owner | Priority |
|---|---|---|---|

## CI checks
| Check | Guards | Threshold |
|---|---|---|
```

## docs/TECH-DEBT.md (shared)

```markdown
# Technical debt

## Debt
| Item | Impact | Owner | Priority |
|---|---|---|---|

## Smells
| Location | Smell | Named refactoring | Owner | Priority |
|---|---|---|---|---|

## New code beside untested code
| Location | Added | Risk | Owner |
|---|---|---|---|

## Debt allowance
## Conventions
```

All 5 sections are owner: overhaul. Add rows. Do not rewrite rows other
programs added.

## docs/ARCHITECTURE.md (shared)

```markdown
# Architecture

## System context
## Layer map
### Dependency violations
| From | To | Kind | Fix | Owner | Priority |
|---|---|---|---|---|---|
## Domain contexts
## Vocabulary
## Storage and data
## Decision log
| Date | Decision | Reason |
|---|---|---|
```

Owner: overhaul for Layer map, Dependency violations, Storage and data,
and its own rows in Decision log. Domain contexts and Vocabulary are
filled only by the optional domain stage. Cite load numbers from
PERFORMANCE.md. Do not copy them here.

## docs/RELIABILITY.md (owner: overhaul, whole file)

```markdown
# Reliability

## Outbound dependencies
| Dependency | Connect timeout | Read timeout | Breaker | Pool | Retry | Cleanup | Metrics and alerts |
|---|---|---|---|---|---|---|---|

## Resource audit
## Health probes and metrics
## Release practice
```

## Exit checklist

- [ ] No chosen stage is still open: each one reads `done`, or carries a
      reason as `deferred: <reason>` or `skipped: <reason>`.
- [ ] Each kept speed change has repeated before and after values from
      the same tool, workload and environment, with their spread.
- [ ] Each `revert` verdict has been undone with approval, or is listed as
      an open action.
- [ ] Open next actions are moved into the PERFORMANCE.md change log or
      the TECH-DEBT.md debt table.
- [ ] The tracker Status reads `closed`.
