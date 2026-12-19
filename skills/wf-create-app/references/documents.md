# Documents

Every planning file sits in `docs/` inside the project, named in capitals. When
you create a file, write every heading below, and leave a heading empty when
its owner has not run yet. Change only the sections your stage owns.

Each recommendation is a checkbox line such as
`- [ ] Add a read replica (owner: Sam, priority: P2)` or a row in a table that
has Owner and Priority columns.

## docs/JOURNEY-PLAN.md (progress file)

The helper `check` command parses this file. Keep this layout exactly:

```markdown
# Journey plan

## Intake

- Idea: ...
- Riskiest belief: ...
- Evidence so far: none | <observed behavior>; source: <file, link or record that holds it>
- Project kind: weekend experiment | funded build | forming team
- Native Apple client: no | iPhone | iPad | Mac (list each)
- Customers to talk to: yes | no
- Load estimate: <DAU> DAU x <actions> actions/day x <requests> requests/action = <n> req/s average
- Builders and release owner: ...

## Stages

| # | Stage | Gate | Status |
|---|---|---|---|
| 1 | Assumption test | yes | pending |
| 2 | Core-flow prototype test | no | pending |
| 3 | Dependency boundaries | yes | pending |
| 4 | Domain model | no | pending |
| 5 | Readable code and tests | no | pending |
| 6 | Lasting habits | no | pending |
| 7 | Capacity estimate | no | pending |
| 8 | Native Apple feel | no | skipped: no native Apple client |
| 9 | Fixed-time release rhythm | no | pending |
| 10 | Complexity review | no | pending |

## Decisions

| Date | Stage | Decision | Reason |
|---|---|---|---|

## Next actions

- [ ] ... (owner: ..., priority: ...)
```

Rules:

- Allowed Status cell values: `done`, `pending`, `skipped: <reason>`,
  `in-progress`, `deferred: <reason>`, `awaiting-evidence`.
- `deferred` and `skipped` always carry a reason after the colon.
- A row with Gate `yes` never holds `skipped`.
- Stage 3 always has Gate `yes`.
- Set Gate `no` on stage 1 only when the intake line Evidence so far names
  behavioral evidence and a `source:` where it is recorded. A line without a
  source is not evidence.
- While stage 1 has Gate `yes`, it is open until it is `done` and the last
  decisions row of stage 1 that starts with `Verdict:` reads
  `Verdict: go on`. While it is open, every later stage is `pending`,
  `deferred` or `skipped`. While stage 3 is not `done`, no later stage is
  `done`.
- An inserted optional stage gets its own row with a label such as `O1` in the
  `#` column.
- Decision rows use the date format YYYY-MM-DD.

## Planning documents and section owners

### docs/PRODUCT.md

- Vision: stage 1 (optional stage: product vision)
- First-release scope: stage 1
- Outcome roadmap: stage 9
- Habit loop: optional stage

### docs/EXPERIMENTS.md

- Experiment cards: stages 1 and 2, and any stage that waits for evidence
- Scripts and guides: any stage that waits for evidence
- Idea backlog (impact, confidence, ease): stage 1
- Ongoing discovery: optional stage

### docs/DESIGN.md

- Direction: stage 2
- Component decisions: stage 8
- Usability findings: stage 8 and optional stages

### docs/ARCHITECTURE.md

- System context: stage 3
- Layers and dependency direction: stage 3
- Domain contexts: stage 4
- Vocabulary: stage 4
- Storage choices: stage 7
- Decision log: stages 7 and 10 (add rows only, never edit old rows)

### docs/TESTING.md

- Strategy: stage 5
- Protected modules: stage 5
- Merge checks: stage 6

### docs/TECH-DEBT.md

- Budget and policy: stage 6
- Conventions: stage 6
- Design smells: stage 10

### docs/STRATEGY.md

- Not doing: stage 9

### docs/CUSTOMER.md

- Job to be done: optional stage
- Interview guide: optional stage
- Interview notes and scores: optional stage
