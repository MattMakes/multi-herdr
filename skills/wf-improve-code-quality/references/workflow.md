<!-- horch-workflow: 1 -->

# Workflow: wf-improve-code-quality

## Intake

1. What is the app for, and what can an outage or a bug cost (money, data, locked-out users)? [gates: 01, 07]
2. Which modules change next, change most, or hold the core business rules? [gates: 01, 02]
3. Do tests exist, do they pass locally, and what is the test command? [gates: 01]
4. Which web framework, data access layer and database engine does the app use? [gates: 05, 09]
5. Is the app live with real users, and what is its daily volume? [gates: 07, 08, 09]
6. Which outside services does the app call in production (payments, mail, queues, other APIs)? [gates: 07]
7. Which modules are in scope for this run, and which are frozen? [gates: all]

**Skip heuristics:**

- Include 09 when answer 4 names a data store or persistence layer, and then run the planner with `--include 09`: it leaves a conditional phase out without that flag.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Pin behavior and map quality hotspots | general | `qa-engineer`, `opus` | `characterization-tests`, `seams-and-dependency-breaking` | `docs/TESTING.md`, `docs/TECH-DEBT.md` | scope | `{repo_check} && test -s docs/TESTING.md` | | | always |
| 02 | Readability and complexity reduction | general | `refactor-guru`, `sonnet` | `complexity-sweep`, `code-review` | `docs/quality/02-complexity.md` | scope | `{repo_check}` | 01 | operator: Approve safety net and hotspot priority before code edits? | always |
| 03 | Safe named refactorings | general | `refactor-guru`, `opus` | `safe-swap`, `book-refactoring-patterns` | `docs/quality/03-refactorings.md` | scope | `{repo_check}` | 02 | | always |
| 04 | Deepen modules and simplify interfaces | general | `staff-engineer`, `opus` | `codebase-design`, `book-software-design-philosophy` | `docs/quality/04-deep-modules.md` | scope | `{repo_check}` | 03 | | always |
| 05 | Enforce dependency direction | general | `refactor-guru`, `opus` | `architecture-review`, `book-clean-architecture` | `docs/ARCHITECTURE.md` | scope | `{repo_check} && test -s docs/ARCHITECTURE.md` | 04 | | always |
| 06 | Engineering habits and patch-around audit | general | `refactor-guru`, `sonnet` | `patch-around-audit`, `book-pragmatic-programmer` | `docs/quality/06-habits.md` | scope | `{repo_check}` | 01 | operator: Approve safety net and hotspot priority before code edits? | always |
| 07 | Production resilience patterns | backend | `backend-developer`, `opus` | `book-release-it`, `service-observability` | `docs/RELIABILITY.md` | scope | `{repo_check}` | 01 | operator: Approve safety net and hotspot priority before code edits? | always |
| 08 | Size architecture for real load | general | `staff-engineer`, `opus` | `system-design`, `perf-triage` | `docs/quality/08-load-sizing.md` | scope | `{repo_check}` | 05 | | always |
| 09 | Audit data layer and consistency | backend | `database-dojo`, `opus` | `book-ddia-systems`, `data-migrations` | `docs/quality/09-data-layer.md` | scope | `{repo_check}` | 05 | | data store or persistence layer exists |

## Phase briefs

### 01: Pin behavior and map quality hotspots
- Purpose: Pin what the code does today with characterization tests on the code the next change touches, and rank the quality hotspots.
- Rule: A test asserts today's value, also when it looks wrong; a suspect value becomes a debt row, never a silent fix.
- Done when: `docs/TESTING.md` maps each pinned module and its gaps, `docs/TECH-DEBT.md` ranks the hotspots, and `{repo_check}` is green.

### 02: Readability and complexity reduction
- Purpose: Make the pinned hotspots readable: names that say what a thing is for, 1 job per function, errors handled where the code can act on them.
- Rule: Change only code the safety net pins; the project's analyzer sets the only numeric limits.
- Done when: `docs/quality/02-complexity.md` lists each fix as applied or logged, and `{repo_check}` passes.

### 03: Safe named refactorings
- Purpose: Remove named smells in the pinned code with behavior-preserving refactorings.
- Rule: 1 named refactoring per commit, tests run before and after each step, and structure commits carry no behavior change.
- Done when: `docs/quality/03-refactorings.md` records each smell with its refactoring and state, and `{repo_check}` passes.

### 04: Deepen modules and simplify interfaces
- Purpose: Merge shallow modules and leaked decisions into fewer modules whose small interfaces hide the work.
- Rule: Preserve public contracts unless the operator authorizes a change; do not join unrelated concerns.
- Done when: `docs/quality/04-deep-modules.md` documents each merge or its debt row, and `{repo_check}` passes.

### 05: Enforce dependency direction
- Purpose: Move business rules out of framework and vendor code so the rules depend on nothing outward.
- Rule: Each layer rule has an automated check or an import boundary.
- Done when: `docs/ARCHITECTURE.md` lists each layer violation with its fix and status, and `{repo_check}` passes.

### 06: Engineering habits and patch-around audit
- Purpose: Find patch-arounds, duplicated business rules and untracked hacks, and agree a debt budget so new debt does not pile up.
- Rule: Each habit rule is backed by an existing lint or CI check. Each hack gets a ticket, or a fix after a test pins the behavior that the fix changes: write and run that test before the source edit.
- Done when: `docs/quality/06-habits.md` holds the audit and the agreed budget, and `{repo_check}` passes.

### 07: Production resilience patterns
- Purpose: Audit every outbound call for timeouts, breakers, isolated pools and safe retries, and add health checks and metrics.
- Rule: Every external call has an explicit timeout, and only idempotent calls retry, with a bounded policy. Each behavior this phase changes (a timeout, a retry, a breaker) gets a test that shows the new behavior. Liveness checks only the process; dependency checks go to readiness or diagnostics, each with a timeout.
- Done when: `docs/RELIABILITY.md` has a row for every integration point, and `{repo_check}` passes.

### 08: Size architecture for real load
- Purpose: Measure or estimate the real load, name the first bottleneck, and order the scaling steps with their triggers.
- Rule: Base each step on measured numbers where they exist and mark every estimate as such; name the bottleneck resource and its measured capacity before any scaling step, and spend on a step only when it relieves that bottleneck and the load is past its trigger.
- Done when: `docs/quality/08-load-sizing.md` records the load numbers, the bottleneck and the triggers, and `{repo_check}` passes.

### 09: Audit data layer and consistency
- Purpose: Find read-then-write paths that concurrent requests can corrupt, and choose the protection for each.
- Rule: Name the isolation level the app's transactions really run at; every protected path has a test or a documented lock; a rule about absence (a unique name) uses a unique constraint or a serializable transaction with retry, not a row lock.
- Done when: `docs/quality/09-data-layer.md` records the isolation level, the protected paths and the other stores, and `{repo_check}` passes.
