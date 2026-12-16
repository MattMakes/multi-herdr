<!-- horch-workflow: 1 -->

# Workflow: wf-architecture-optimization

## Intake

1. What does the system do, and how does slow response hurt the business? [gates: 01, 05]
2. What proof of slowness exists: metrics, traces or complaints? [gates: 01, 05]
3. Which user flows are slowest, and which modules serve them? [gates: 01, 03, 04]
4. Does an automated test suite exist, does it pass today, and what is the test command? [gates: 01]
5. Which language, framework, query layer, database, cache and hosting does the app use? [gates: 01, 06]
6. What are the mean and peak requests per second, the data size and its growth? [gates: 05, 06]
7. Which outbound services does the app call in production? [gates: 07]
8. Which modules are in scope for this run, and which are frozen? [gates: all]

**Skip heuristics:**

- Include phase 06 only when the baseline profile shows time spent in the data layer, and then run the planner with `--include 06`: it leaves a conditional phase out without that flag.
- When the module layout is healthy and only speed hurts, phase 02 stays a read-only audit.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Pin behavior and capture baseline profile | general | `qa-engineer`, `opus` | `characterization-tests`, `seams-and-dependency-breaking`, `perf-triage` | `docs/PERFORMANCE.md`, `docs/TESTING.md` | scope | `{repo_check} && test -s docs/PERFORMANCE.md` | | | always |
| 02 | Audit drifted architectural boundaries | general | `staff-engineer`, `opus` | `architecture-review`, `book-clean-architecture` | `docs/ARCHITECTURE.md` | artifact | `{repo_check}` | 01 | operator: Confirm baseline measurements and pinned behavior before optimizing? | always |
| 03 | Deepen modules on hot paths | general | `staff-engineer`, `opus` | `codebase-design`, `book-software-design-philosophy` | `docs/opt/03-modules.md` | scope | `{repo_check}` | 02 | | always |
| 04 | Reshape hot-path code safely | general | `refactor-guru`, `opus` | `safe-swap`, `book-refactoring-patterns` | `docs/opt/04-hot-paths.md` | scope | `{repo_check}` | 03 | | always |
| 05 | Eliminate top measured bottleneck | general | `staff-engineer`, `opus` | `system-design`, `perf-triage` | `docs/opt/05-bottleneck.md` | scope | `{repo_check}` | 04 | operator: Confirm target latency/throughput budget from baseline? | always |
| 06 | Optimize data access and storage | backend | `database-dojo`, `opus` | `book-ddia-systems`, `perf-triage` | `docs/opt/06-data-layer.md` | scope | `{repo_check}` | 05 | | data layer appears in baseline profile |
| 07 | Preserve latency under failure | backend | `backend-developer`, `opus` | `book-release-it`, `service-observability` | `docs/RELIABILITY.md` | scope | `{repo_check}` | 05, 06 | | always |
| 08 | Lock performance budgets and habits | general | `qa-engineer`, `sonnet` | `book-pragmatic-programmer`, `perf-triage` | `docs/opt/08-budgets.md` | scope | `{repo_check}` | 04, 07 | | always |

## Phase briefs

### 01: Pin behavior and capture baseline profile
- Purpose: Pin the current behavior of the in-scope flows with characterization tests, and record a baseline profile for each flow.
- Rule: Log each bug found as debt and do not fix it here; use 1 measuring tool for every later comparison.
- Done when: `docs/TESTING.md` maps the covered flows, `docs/PERFORMANCE.md` holds each baseline with its tool, and `{repo_check}` passes.

### 02: Audit drifted architectural boundaries
- Purpose: Map the real import graph and list each place where business rules depend on a framework, a data access library or a vendor SDK.
- Rule: Change no code in this phase; give each violation a fix, an owner and a priority.
- Done when: `docs/ARCHITECTURE.md` holds a layer map and a dependency violations table.

### 03: Deepen modules on hot paths
- Purpose: Merge pass-through modules on the hot paths and give each repeated design decision 1 owner module.
- Rule: Merge only concerns that change together; the phase 01 tests stay green before and after each move.
- Done when: `docs/opt/03-modules.md` lists each merge and each owner module, and `{repo_check}` passes.

### 04: Reshape hot-path code safely
- Purpose: Apply named, behavior-preserving refactorings to the hot path, so that later speed work touches few lines.
- Rule: 1 refactoring per commit, kept apart from behavior and speed changes; extract a piece only when it has 1 job you can name.
- Done when: `docs/opt/04-hot-paths.md` records each refactoring and `{repo_check}` passes.

### 05: Eliminate top measured bottleneck
- Purpose: After the target approval, pick the speed-phase order from the baseline profile, then rank the candidate fixes across the whole profile, data layer included, by the overall gain that Amdahl's law bounds, then by cost and uncertainty, and apply the top fix.
- Rule: When most profiled time is in the data layer, do the phase 06 work here first, under the phase 06 rules, and leave phase 06 the remaining data findings. Keep a change only when repeated runs with the baseline tool, workload and environment show a gain larger than their spread and every other target still holds; revert it otherwise.
- Done when: `docs/opt/05-bottleneck.md` logs before and after values with a keep or revert verdict, and `{repo_check}` passes.

### 06: Optimize data access and storage
- Purpose: Read real query plans and fix per-row queries, missing indexes, unbounded lists and read-then-write races.
- Rule: Enable query statistics or slow logs off production, unless the operator approves production; use a plain EXPLAIN by default and time a write only on an approved disposable copy. Keep a change, an index included, only when repeated runs with the baseline tool, workload and environment show a gain larger than their spread and every regression budget, write latency included, still holds; revert it otherwise.
- Done when: `docs/opt/06-data-layer.md` records each query finding with its fix or a reason and each change with before and after values and a keep or revert verdict, and `{repo_check}` passes.

### 07: Preserve latency under failure
- Purpose: Give every outbound dependency timeouts, bounded retries, its own pool and metrics, so that 1 slow dependency cannot use up the app.
- Rule: Retry only operations that are safe to repeat.
- Done when: `docs/RELIABILITY.md` has a row for each outbound dependency with each field set or marked as an accepted gap, and `{repo_check}` passes.

### 08: Lock performance budgets and habits
- Purpose: Add 1 automated guard for each hot-path target, and record the debt allowance and the team conventions.
- Rule: A CI check that runs enforces each budget, or the file records an exception with a reason and an owner.
- Done when: `docs/opt/08-budgets.md` lists each target with its guard or its reason, and `{repo_check}` passes.
