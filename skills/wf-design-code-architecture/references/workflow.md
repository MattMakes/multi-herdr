<!-- horch-workflow: 1 -->

# Workflow: wf-design-code-architecture

## Intake

1. What is the app for, and which feature sets it apart from others? [gates: 01, 02]
2. Which language, framework, data mapping layer and database are preferred? [gates: 01, 04]
3. How many users are expected in year 1, and what do they mostly do? [gates: 04]
4. Which outside services will the app call? [gates: 04, 07]
5. Which store holds the source of truth, and is a search or reporting copy needed? [gates: 05]
6. Which teams will own the app? [gates: 02, 03, 06]
7. What evidence shows that people want the app: checked, or not checked? [gates: 01, 09]
8. What time budget does release 1 have? [gates: 08, 09]

**Skip heuristics:**

- When year-1 load is far below any scaling limit, phase 04 records that 1 indexed database is enough and postpones the rest.
- Include 03 only when 2 or more teams own the app, and then run the planner with `--include 03`: it leaves a conditional phase out without that flag.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Set inward dependency boundaries | general | `staff-engineer`, `opus` | `book-clean-architecture`, `architecture-review` | `docs/arch/01-boundaries.md` | artifact | `test -s docs/arch/01-boundaries.md && grep -q '^Demand: ' docs/arch/01-boundaries.md` | | operator: Is demand for the app checked? If not, do you explicitly authorize the architecture work, recorded as a risk? | always |
| 02 | Define domain splits and language | ddd | `ddd-decompose`, `opus` | `ddd-understand`, `ddd-decompose`, `ddd-strategize` | `docs/arch/02-domain-splits.md` | artifact | `test -s docs/arch/02-domain-splits.md` | 01 | | always |
| 03 | Align owning teams to contexts | general | `staff-engineer`, `opus` | `ddd-decompose`, `architecture-review` | `docs/OPERATIONS.md` | artifact | `test -s docs/OPERATIONS.md` | 02 | | 2 or more teams own the app |
| 04 | Size least system and threat model | general | `staff-engineer`, `opus` | `system-design`, `threat-model` | `docs/ARCHITECTURE.md` | artifact | `test -s docs/ARCHITECTURE.md` | 03 | | always |
| 05 | Design data model and consistency | backend | `database-dojo`, `opus` | `book-ddia-systems`, `schema-design-relational` | `docs/arch/05-data-model.md` | artifact | `test -s docs/arch/05-data-model.md` | 04 | | always |
| 06 | Shape deep modules and boundaries | general | `staff-engineer`, `opus` | `codebase-design`, `book-software-design-philosophy` | `docs/arch/06-modules.md` | artifact | `test -s docs/arch/06-modules.md` | 05 | | always |
| 07 | Plan graceful degradation | backend | `backend-developer`, `opus` | `book-release-it`, `service-observability` | `docs/RELIABILITY.md` | artifact | `test -s docs/RELIABILITY.md` | 05 | | always |
| 08 | Define reversible thin slice | general | `staff-engineer`, `opus` | `book-pragmatic-programmer`, `create-plan` | `docs/arch/08-thin-slice.md` | artifact | `test -s docs/arch/08-thin-slice.md` | 06, 07 | | always |
| 09 | Cut to v1 appetite and finalize decisions | product | `product-lead`, `opus` | `book-37signals-way`, `product-requirements` | `docs/arch/09-v1-cut.md` | artifact | `test -s docs/arch/09-v1-cut.md` | 08 | | always |
| 10 | Approve the v1 architecture | product | `product-lead`, `opus` | `book-37signals-way`, `architecture-review` | `docs/arch/10-approval.md` | artifact | `grep -q '^Approved: yes$' docs/arch/10-approval.md` | 09 | operator: Approve the finished scope cut, choices and revisit triggers in docs/arch/09-v1-cut.md and the decision log? | always |

## Phase briefs

### 01: Set inward dependency boundaries
- Purpose: Draw the first feature as rings of entities, use cases and adapters, and fix a dependency direction that points inward only.
- Rule: Record the demand status from the intake as 1 line, `Demand: checked` or `Demand: not checked, work authorized by <name> as a risk`. Recommend 1 modular deployable; add a full interface only where change is likely.
- Done when: `docs/arch/01-boundaries.md` holds the demand line, the layer map, the allowed direction and the deployable-shape decision with its rejected options.

### 02: Define domain splits and language
- Purpose: Collect the terms the business uses and draw a context line wherever 1 term has 2 meanings.
- Rule: Invent no terms; model in depth only the core context.
- Done when: `docs/arch/02-domain-splits.md` holds the context map with the class of each context and a glossary.

### 03: Align owning teams to contexts
- Purpose: Give each business context of phase 02 exactly 1 owning team, and agree how teams change a context line.
- Rule: Mark each context with shared or unclear ownership as a risk.
- Done when: `docs/OPERATIONS.md` holds the team table: team, contexts owned and the contact point for cross-team changes.

### 04: Size least system and threat model
- Purpose: Compute average and peak load, retained raw data and raw data written per year, name the first resource that runs out, and list the main threats.
- Rule: State what the storage figures leave out. Postpone each scaling tool and write the trigger number that reopens it.
- Done when: `docs/ARCHITECTURE.md` holds the load figures, the first bottleneck, 1 decision row for each scaling tool and the threat list.

### 05: Design data model and consistency
- Purpose: Choose a data model and an engine for each workload, record the real default isolation level, and fix each read-then-write race.
- Rule: Recommend 1 store unless a workload clearly needs another; never assume serializable isolation. A race on a row that may not exist yet gets a unique constraint, a lock on an existing shared row, or a serializable transaction with retry.
- Done when: `docs/arch/05-data-model.md` holds the workload table, the isolation level and 1 fix for each race.

### 06: Shape deep modules and boundaries
- Purpose: Find shallow and pass-through modules and design facts that many modules know, and give each fact 1 home.
- Rule: Do not merge unrelated concerns to lower the module count.
- Done when: `docs/arch/06-modules.md` lists the merges, the homes and the agreed conventions.

### 07: Plan graceful degradation
- Purpose: Plan timeouts, bounded retries, breakers, pools, pagination, liveness, readiness and dependency checks, and metrics for every outbound dependency.
- Rule: Retry only operations that are safe to repeat; a dependency outage never fails liveness; postpone multi-region failover with a trigger.
- Done when: `docs/RELIABILITY.md` has a row for each dependency and a release practice section.

### 08: Define reversible thin slice
- Purpose: Design 1 thin request path through every ring as the first end-to-end test and the first CI check.
- Rule: Put every vendor behind an interface that the project owns, with a fake for tests. This phase designs the test and the check; building them is later work.
- Done when: `docs/arch/08-thin-slice.md` names the path, its test and its CI check.

### 09: Cut to v1 appetite and finalize decisions
- Purpose: Fit release 1 to its time budget, and decide remove, simplify or defer for each speculative item.
- Rule: The cut removes no decision that is costly to undo.
- Done when: `docs/arch/09-v1-cut.md` lists the cut, and each deferred item has a revisit trigger.

### 10: Approve the v1 architecture
- Purpose: Record the operator's approval of the finished scope cut, the choices and the revisit triggers.
- Rule: Write `Approved: yes` only after the operator approved the finished phase 09 text; on changes, list them and do not write the line.
- Done when: `docs/arch/10-approval.md` holds `Approved: yes`, the date and the approved file versions.
