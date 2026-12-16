<!-- horch-workflow: 1 -->

# Workflow: wf-remove-technical-debt

## Intake

1. What is the worst recent production failure or defect class in this repository? [gates: 01, 07]
2. Which files or modules have the highest change churn over the last 90 days? [gates: 01, 02]
3. Does the test suite currently pass locally, and what is the test command? [gates: 01]
4. What is the primary language and runtime stack? [gates: 01, 03]
5. Which external APIs, databases, or queues does this service call in production? [gates: 07]
6. Is a rewrite off the table, or are bounded-context splits acceptable later? [gates: 05, 08]
7. Which modules are in scope for this run, and which are frozen? [gates: all]

**Skip heuristics:**

- Include 08 only when domain boundaries are entangled across teams or modules, and then run the planner with `--include 08`: it leaves a conditional phase out without that flag.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Build safety net and debt ledger | general | `qa-engineer`, `opus` | `characterization-tests`, `seams-and-dependency-breaking`, `change-impact-map` | `docs/TESTING.md`, `docs/TECH-DEBT.md` | scope | `{repo_check} && grep -q '## Safety Net' docs/TESTING.md` | | | always |
| 02 | Named structural refactorings | general | `refactor-guru`, `opus` | `safe-swap`, `book-refactoring-patterns` | `docs/debt/02-refactorings.md` | scope | `{repo_check}` | 01 | operator: Approve the safety-net map and prioritized debt ledger before refactoring? | always |
| 03 | Legibility and complexity pass | general | `refactor-guru`, `sonnet` | `complexity-sweep`, `code-review` | `docs/debt/03-legibility.md` | scope | `{repo_check}` | 02 | | always |
| 04 | Deepen shallow modules | general | `staff-engineer`, `opus` | `codebase-design`, `improve-codebase-architecture`, `book-software-design-philosophy` | `docs/debt/04-deep-modules.md` | scope | `{repo_check}` | 03 | | always |
| 05 | Repair dependency boundaries | general | `refactor-guru`, `opus` | `architecture-review`, `book-clean-architecture` | `docs/ARCHITECTURE.md` | scope | `{repo_check} && grep -q '## Layer Violations' docs/ARCHITECTURE.md` | 04 | | always |
| 06 | Sustainable debt habits | general | `refactor-guru`, `sonnet` | `patch-around-audit`, `book-pragmatic-programmer` | `docs/debt/06-habits.md` | scope | `grep -q '## Debt Budget' docs/debt/06-habits.md` | 01 | | always |
| 07 | Harden integration points | backend | `backend-developer`, `opus` | `book-release-it`, `service-observability` | `docs/RELIABILITY.md` | scope | `{repo_check}` | 01 | | always |
| 08 | Strategic bounded-context split | ddd | `ddd-strategize`, `opus` | `ddd-understand`, `ddd-decompose`, `ddd-strategize` | `ddd/strategize.json` | artifact | `test -s ddd/strategize.json` | 05 | operator: Proceed with DDD strategic decomposition? | domain boundaries are entangled across teams or modules |

## Phase briefs

### 01: Build safety net and debt ledger
- Purpose: Map change impact, pin existing behavior with characterization tests, and record prioritized debt hotspots.
- Rule: Characterization tests record the observed behavior and stay green, also where that behavior looks wrong. Track each wanted bug fix as its own row in `docs/TECH-DEBT.md`, and do not mix bug fixes into structural commits.
- Done when: `docs/TESTING.md` contains `## Safety Net`, `docs/TECH-DEBT.md` ranks hotspots, and `{repo_check}` is green.

### 02: Named structural refactorings
- Purpose: Apply behavior-preserving refactorings to top hotspots with structure-only commits.
- Rule: One named refactoring per commit; tests stay green after every commit.
- Done when: Target hotspots are refactored, `docs/debt/02-refactorings.md` records moves, and `{repo_check}` passes.

### 03: Legibility and complexity pass
- Purpose: Reduce cognitive complexity and remove dead paths without changing observable behavior.
- Rule: Follow repository comment and dead-code rules.
- Done when: Complexity checks pass and `docs/debt/03-legibility.md` records resolved hotspots.

### 04: Deepen shallow modules
- Purpose: Consolidate pass-through layers and pull complexity downward into deep, testable modules.
- Rule: Preserve public contracts unless explicitly authorized.
- Done when: `docs/debt/04-deep-modules.md` documents interface changes and `{repo_check}` passes.

### 05: Repair dependency boundaries
- Purpose: Invert or isolate leaky dependencies so domain logic does not depend on delivery or infrastructure details.
- Rule: Every layer rule has an automated check or import boundary.
- Done when: `docs/ARCHITECTURE.md` contains `## Layer Violations` with closed violations and `{repo_check}` passes.

### 06: Sustainable debt habits
- Purpose: Audit patch-arounds and establish a lightweight debt budget and regression checks so debt does not re-accumulate.
- Rule: Every debt-budget rule is backed by an existing lint or CI check.
- Done when: `docs/debt/06-habits.md` contains `## Debt Budget`.

### 07: Harden integration points
- Purpose: Audit outbound calls, timeouts, retries, circuit breakers, and backpressure on every external dependency.
- Rule: Every external call has an explicit timeout and bounded retry policy.
- Done when: `docs/RELIABILITY.md` documents every integration point and `{repo_check}` passes.

### 08: Strategic bounded-context split
- Purpose: Partition entangled subsystems into bounded contexts with a core-domain chart.
- Rule: Produce strategic artifacts only; implementation waits for operator approval.
- Done when: `ddd/strategize.json` is written and valid.
