# Stage methods

Each stage below is complete on its own. Run it from this file. Each stage
lists its decisions (the requester picks, you recommend), its method steps
and the document sections it fills. All writes follow the approve-then-save
step of `SKILL.md`.

## Stage 1: Module boundaries (mandatory)

Goal: a dependency direction that keeps business rules free of tools.

Method:

1. Pick 1 concrete first feature from the interview (for a booking app:
   "a customer books a time slot").
2. Draw it as rings. Centre: business entities. Next ring: use cases that
   coordinate entities. Outer ring: adapters for the web, the database and
   each vendor.
3. Dependencies point inward only. A centre or use-case module never imports
   an adapter. The outer ring implements interfaces that the inner rings own.
4. Plan the core so its tests run with no database, no web server and no
   framework.
5. Add a full interface only where change is likely (a vendor, a store that
   may change). Elsewhere, a plain function or class is enough.

Decision: 1 modular deployable, or several networked services. Recommend the
modular single deployable. Name what would justify a split later (a context
with its own load profile, team or release cadence that has proved stable).

Output in `docs/ARCHITECTURE.md`:

- System context (the app, its users, outside services).
- Layer map: each ring, its modules, and the allowed direction.
- Layer violations table (empty at the start): module, wrong dependency, fix,
  owner, priority.
- First choice-log row: deployable shape, with rejected options.

## Stage 2: Business model (mandatory)

Goal: words and boundaries that match how the business talks.

Method:

1. Collect the terms that the people in the business use every day. Do not
   invent terms.
2. Where 1 term means different things to different groups (for example
   "booking" for a customer and for a walker's schedule), draw a context
   line so that inside each context every term has 1 meaning.
3. Inside each context, define small consistency clusters: groups of objects
   that must change together in 1 transaction. A cluster refers to another
   cluster by its id, never by holding the object.
4. Class each context: core (the differentiator from question 1), supporting
   (needed, specific to you), or generic (anyone could supply it).

Decisions:

- Where 1 word keeps separate meanings in separate contexts.
- Which context gets deep modelling, and which uses a bought or library
  solution. Recommend deep work only on the core context.

Output in `docs/ARCHITECTURE.md`:

- Context map: contexts, their class, and how they talk to each other.
- Glossary table: term, meaning, code name, context.

## Stage 2T: Team alignment (optional)

Offer only when stage 2 is done and 2 or more teams own the app.

Method: list the teams, give each context exactly 1 owning team, and mark
contexts where ownership is shared or unclear as a risk.

Decision: the owner of each context, and how teams agree on changes at a
context line.

Output in `docs/OPERATIONS.md`: team structure table (team, contexts owned,
contact point for cross-team changes).

## Stage 3: Capacity sizing

Goal: know the numbers before choosing scaling tools.

Method:

1. Average load: `daily users x actions per user per day / 86400` requests
   per second.
2. Peak load: use a measured or expected peak when one exists. Without
   one, take the average multiplied by 2 at the low end and by 5 at the
   high end, and mark it as an unsourced estimate.
3. Retained raw data: `records per day x bytes per record x days kept`.
   Raw data written per year: `records per day x bytes per record x 365`.
   Both leave out indexes, replicas, backups and logs; say so next to the
   figures.
4. Name the first resource that will run out (usually the database
   connection count or a slow query), and at what load.
5. List scaling tools not needed yet: caching, read replicas, sharding,
   queues, a CDN.

Worked example: 1200 daily users with 30 actions each give
`1200 x 30 / 86400 = 0.42` requests per second on average, and a peak
between 0.83 and 2.1 requests per second. At this load 1 indexed database is enough.
Postpone sharding and replicas, and write a trigger number for each.

Decision: for each scaling tool, either use it now and say why, or postpone
it and write the number that reopens the question (for example "replicas when peak reads pass
200 per second").

Output in `docs/ARCHITECTURE.md`: the numbers, the first bottleneck, and 1
choice-log row per scaling tool with adopt or postpone.

## Stage 4: Persistence

Goal: the right store for each workload and no lost updates.

Method:

1. List each workload with its access pattern (lookups by key, ranges,
   joins, full-text search, append-only events).
2. Choose, per workload, the data model and the storage engine that suit
   its access pattern.
3. Write down the real default isolation level of the chosen database (for
   example read committed for PostgreSQL, repeatable read for MySQL InnoDB).
   Do not assume serializable.
4. Find every read-then-write path where 2 concurrent requests can break a
   rule (2 bookings for the same slot). Give each 1 fix that works when
   the row to protect does not exist yet: a unique constraint on the
   duplicate key (slot), a lock on an existing shared row (the slot or its
   resource, `SELECT ... FOR UPDATE`), or a serializable transaction with
   retry where the database supports it. A row lock alone cannot stop 2
   inserts of a new row.

Decisions:

- 1 store or several. Recommend 1 store unless a workload clearly needs
  another.
- Whether a read-side need (search, reporting) justifies a derived copy, and
  how it stays in sync (change events, a scheduled rebuild, dual write is
  not recommended).

Output in `docs/ARCHITECTURE.md`: persistence section with a workload table
(workload, pattern, model, engine), the isolation level, the concurrency
table (path, risk, fix) and choice-log rows.

## Stage 5: Module depth

Goal: modules that hide a lot behind a small surface.

Method:

1. Look for shallow modules: a module whose interface is about as large as
   its body, or that only forwards calls. Propose merging it into its
   caller or callee.
2. Look for 1 design fact (a format, a rule, a limit) that many modules
   each know. Propose 1 home for it.
3. Do not merge modules that serve unrelated concerns just to reduce count.

Decisions: the merges to carry out, and the conventions the team agrees on (naming,
error handling, where validation lives).

Output in `docs/TECH-DEBT.md`: smell list (smell, where, proposed fix, owner,
priority) and agreed conventions list.

## Stage 6: Failure handling

Mandatory if real people use the app and it depends on outside services.

Method:

1. For every outbound dependency (database, payment, email, maps, any
   vendor): set a connect timeout and a read timeout.
2. A critical dependency gets, in addition, a circuit breaker plus its own
   connection or thread pool, so 1 slow vendor cannot use up every worker.
3. Retries use exponential backoff with random jitter and a retry limit.
   Retry only operations that are safe to repeat.
4. Page every list endpoint, with a maximum page size.
5. Specify separate health checks: a liveness check that reports only
   whether the process itself works, a readiness check (where the platform
   routes traffic by it) that says whether the process can serve now, and
   dependency diagnostics with a time limit that report the database and
   critical dependencies. A dependency outage never fails liveness, so it
   cannot restart healthy processes.
6. Specify metrics per endpoint and per dependency: rate, errors, duration.
7. Release practice: schema changes in expand-then-contract steps, feature
   flags for risky features, and a written rollback path.

Decisions: breaker limits (failure ratio and open time), how pools are
split, and what the user sees when a dependency is down.

Advise against chaos experiments and multi-region failover at early user
counts. Log them as postponed with a trigger.

Output: create `docs/RELIABILITY.md` with the dependency table (dependency,
connect timeout, read timeout, breaker, pool, retry rule, degraded
behaviour), resource findings (pools, limits), the liveness, readiness and
dependency checks, the metric list, and the release practice.

## Stage 7: Thin end-to-end slice and team habits

Goal: prove the layer map with real code paths early.

Method:

1. Choose 1 thin, real request path that crosses every ring: from the web
   adapter through a use case and the entities to the database and back.
2. Design that path as the first full-stack test and the first CI check:
   name the test, its steps and the CI job. Building them is later
   implementation work, outside this plan.
3. Put every vendor behind an interface that the project owns, with a fake
   for tests.

Decisions: the policy for fixing small hacks soon after they appear, and the
debt budget per iteration (a share of capacity that the requester sets;
no sourced figure exists).

Output: `docs/TESTING.md` (test strategy, the initial end-to-end path, CI
checks) and `docs/TECH-DEBT.md` (the share of each iteration kept for debt).

## Stage 8: First-release scope

Goal: a release that fits a fixed time budget.

Method:

1. The requester fixes how much time the architecture work may take.
2. Cut scope to fit. For each speculative abstraction, choose remove,
   simplify, or defer with a revisit trigger.
3. Make sure the time limit removes no decision that is costly to undo. If
   one would be, say so and keep it.

Decisions: the time budget, and the fate of each speculative item.

Output: a "not built on purpose" entry in the choice log of
`docs/ARCHITECTURE.md`, and each deferred item in the ledger of
`docs/TECH-DEBT.md` with its trigger.
