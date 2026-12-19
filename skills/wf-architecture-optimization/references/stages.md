# Stage methods

Each stage below lists its decisions (put each to the requester with a
recommendation), its method, and its close rule. All methods are bundled
here. Do not reach for any outside skill or package.

## Stage 1: Safety nets and measurement

Decisions: which flows are in scope; the numeric target per metric; the
single measuring tool used for every later comparison; where realistic data
comes from.

Behavior net:

1. List the code points that stages 2 to 6 will change on the in-scope
   flows.
2. For each, open the smallest seam that lets a test reach it. Example:
   add a constructor parameter for a collaborator, defaulting to the
   current object, so a test can pass a stand-in.
3. Write characterization tests that pin what the code does now, bugs
   included. Log each bug found as a row in `docs/TECH-DEBT.md`. Do not
   fix it here.
4. Record covered flows in the `docs/TESTING.md` coverage map and the rest
   in its backlog.

Speed net:

1. Profile the real workload at a realistic data size. Prefer generated
   data. Before using a copy of production, the requester confirms that the
   copy has masked fields, or that its use of personal data is approved.
2. Per flow, record p50, p95 and p99 latency, throughput, and CPU, memory,
   I/O and connection use.
3. For each resource, note utilization, saturation and errors.
4. Settle with the requester on a number to hit for each metric and on 1 tool used for all measurements.

Close rule: record each net on its own in the tracker. Tests green opens
stages 2 to 4. Stages 5 and 6 need both a baseline and a target. While one net is
still missing, set the waiting stages to `awaiting-evidence` with a
next-action row (evidence, owner, due date).

## Stage 2: Boundaries and dependency direction

Decisions: which boundaries get full separation; the order of seams.

1. Map the real import graph, not the intended one.
2. List each place where business rules import a framework, a data access
   library or a vendor SDK. Put them in the violations table of
   `docs/ARCHITECTURE.md`.
3. Plan to lift hot-path business logic into use cases that import no
   framework. Every use case talks only to a port type declared by the
   core. Outer layers implement that port.
4. Recommend a complete separation at the spots that tend to change: the database,
   third-party services, and the delivery side (HTTP, UI, CLI). In other places a light
   split is enough.
5. Move 1 seam at a time with the stage 1 tests green before and after.

Healthy layout and only speed hurts: run this as a read-only review and
write the result.

## Stage 3: Module depth

Decisions: which merges to make; who owns each repeated decision.

1. For each hot-path module, compare the work it hides with the size of
   its interface. Deep is good: much hidden behind little.
2. Flag pass-through classes that only forward calls, the same design
   decision coded in several modules, and modules cut by the order steps
   run in rather than by what they know.
3. Propose merges, and 1 owner module per repeated decision.
4. Warn against merges of concerns that have no real link.

Write the findings to `docs/ARCHITECTURE.md` and the smells to
`docs/TECH-DEBT.md`.

## Stage 4: Refactoring the hot path

Decisions: which smells to fix now; which are logged as debt.

1. Name each smell (long function, duplicated code, feature envy, data
   clumps, primitive obsession, shotgun surgery, divergent change, long
   parameter list, and so on) and the standard refactoring that cures it
   (extract function, move function, introduce parameter object, replace
   conditional with polymorphism, inline class, and so on). Fill the smell
   table in `docs/TECH-DEBT.md`.
2. Apply 1 refactoring per step. Run the tests before and after. Extract
   a piece only when it has 1 job you can name and the name tells more than
   the code. Never split code to reach a line count: the limits of the
   project analyzer are the only numeric limits.
3. A red test: undo the step (with approval) and retry in a smaller step.
4. Commit structure changes apart from behavior or speed changes. Show
   each commit and wait for approval.
5. Where a speed change is planned, restructure that code first, so that
   the later optimization touches only a few lines.
6. Code added next to untested old code goes into the register in
   `docs/TECH-DEBT.md`.

## Stage 5: Bottlenecks

Decisions: which hotspot to attack; which fix level to try.

1. List the hotspots with their share of measured time, and 1 or more
   candidate fixes for each.
2. Bound the gain of each candidate fix with Amdahl's law: overall speedup
   is `1 / ((1 - p) + p / s)` for time share `p` and the local speedup `s`
   that the fix can reach. Rank the candidate fixes by this overall gain,
   then by cost and by how uncertain `s` is. A large share with a small `s`
   can rank below a smaller share with a large `s`.
3. Check the gap to target with real traffic. With no real figures,
   use an estimate: multiply daily users by the actions each one does per
   day, then divide by 86400 seconds to get requests per second.
4. Propose fixes, cheapest first:
   1. algorithm and call shape (batching, fewer round trips);
   2. pool and concurrency sizing: measure the busy workers and the
      queue wait separately, and size the pool from measured occupancy
      and saturation;
   3. a bigger machine;
   4. a read cache that has a time-to-live and a known event that clears it (no
      nameable event: advise against caching that path);
   5. pushing slow work onto a background queue;
   6. read replicas;
   7. sharding, only with evidence that nothing above suffices.
5. Apply the keep or revert rule of `SKILL.md` to each change.

Examples: a function with 8 percent of request time made 4 times faster
gives `1 / (0.92 + 0.02) = 1.064` times overall. Little's law gives the mean
number of requests in the system: at 40 requests per second and 3 seconds
mean time in the system, 120 requests are in the system, queued ones
included. That is not a thread count. The threads needed follow from the
arrival rate times the mean time a request holds a thread, checked against
the measured busy threads and queue wait.

## Stage 6: Data layer

Decisions: which indexes to add; how to fix each race; whether a derived
store is needed.

1. Ask before enabling query statistics, slow logs or extensions. Prefer a
   staging copy. Production needs explicit approval.
2. Read query plans with a plain `EXPLAIN` by default. A timed plan (for
   example `EXPLAIN ANALYZE`) runs the statement: time a read only with
   approval, and time a write only on an approved disposable copy.
3. Look for: a query per row (N+1), indexes missing on access paths that
   are really used, lists with no limit, selection of all columns, and
   deep offset paging (prefer keyset paging).
4. Measure each new index on reads and on writes, then apply the keep or
   revert rule of `SKILL.md`: write latency is one of the targets that must
   still hold.
5. Find the default transaction isolation level that is really in effect.
   Where code reads a row and then writes based on it, protect it with a row
   lock, a unique or check constraint, or serializable isolation.
6. When data must exist in 2 stores, recommend a derived store fed by a
   change stream, not application code that writes to both.

## Stage 7: Failure resilience

Decisions: which dependencies are critical; timeout and retry budgets.

This stage can be skipped only if a prior reliability audit exists and is confirmed as
current.

For every outbound dependency, record in `docs/RELIABILITY.md`:

- a timeout for connecting and a timeout for reading, both set from the flow's target;
- a circuit breaker for each critical dependency;
- a dedicated connection or thread pool;
- retries only on calls that are safe to repeat, with growing waits and random spread;
- a retention or purge rule for each store that keeps growing (queues, tables, logs, caches);
- request rate, error count and latency for each endpoint, with alerts on symptoms
  that users feel.

Also record resource findings, health check design and release practice.
Close rule: every outbound dependency has a row with each field set or
marked as an accepted gap.

## Stage 8: Habits and guards

Decisions: which CI guard per target; the per-iteration debt allowance.

1. For each hot-path target, add 1 automated CI check that runs and fails
   when the budget is exceeded: a test that caps the number of queries, a
   benchmark limit, or a nightly load run. List them in `docs/TESTING.md`.
   A proposed check that does not run yet is not a guard.
2. Find duplicated business knowledge, duplicated queries, temporary hacks
   with no tracking entry, and vendor choices with no owned interface.
   Log them in `docs/TECH-DEBT.md`. Code that looks alike but changes for
   different reasons is not duplication: leave it apart.
3. Ask the requester for a debt allowance per iteration. Write it and the
   team conventions into `docs/TECH-DEBT.md`.

Close rule: each target has a guard that runs in CI, or a recorded
exception with a reason and an owner.

## Optional extra stages

- Readability: naming, function shape, error handling. Output: TECH-DEBT.
- Domain vocabulary: glossary and context map. Output: ARCHITECTURE.
- Client-side speed: page load time, input response and visual stability per page.
  Output: PERFORMANCE.
- Team load: ownership map and team cognitive load. Output: ARCHITECTURE.
