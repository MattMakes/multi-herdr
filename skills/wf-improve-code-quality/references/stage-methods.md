# Stage methods

Each section below is the complete method for a stage. It is the only method
this skill uses. Do not look for, name, load or offer to install another
skill, tool or package to do a stage. At the start of each stage, say once:
"I run the built-in method of this skill for this stage."

Every section lists the choices that belong to the requester. Ask each one,
give options and your pick, wait, and add a decisions row.

---

## Safety net (stage 1)

Goal: tests that pin what the code does today, placed on the code the next
edit touches.

1. **Pick the starting module.** Prefer the module that changes next, has
   the most churn, or holds the core business rules. The requester confirms.
2. **Find change points.** Start at the entry point the next change will
   touch and follow calls and data outward. List each place where a result
   becomes visible: a return value, a write to storage, a call to an outside
   service, a log or a message.
3. **Open a seam.** When the code cannot run under test (it builds its own
   database client, reads the clock, calls the network), make the least
   invasive change that lets a test swap that part: pass it as a parameter,
   or extract it behind a small interface. Make no other change.
4. **Write characterization tests.** Call the code and assert the value it
   gives now, not the value it should give. Run the code once to learn the
   actual value, then put that value in the assertion.
5. **Bugs.** When today's value looks wrong, still assert today's value. Add
   a `Debt ledger` row (type `defect`, with owner and priority) and ask the
   requester to accept the pin now and the fix later. Example: a discount
   function yields `0.9` when a coupon takes 15 percent off, but `0.85` is right. The
   test asserts `0.9`, the ledger row names the function and the right
   value, and the requester is asked to accept.
6. **No time for full coverage.** Stage 1 adds no new behavior. When the
   host code cannot be pinned in time, write it as a gap in the `Safety net
   map`, add it to `Characterization backlog`, and defer the feature that
   needs it. When that feature is built later as new tested code beside the
   host, first write a test through the host's call site, then wire the new
   code in, and add the host to `Code added beside untested code` in
   `TECH-DEBT.md`.
7. **Fill the map.** For each module, write a `Safety net map` row: pinned
   behaviors, test files, gaps. Add the modules still to pin to
   `Characterization backlog` with risk and priority.

Requester choices: the starting module, acceptance of each pinned bug,
whether the new tests run in CI as a gate.

Exit: the starting module has passing pinning tests, the map row exists,
and every pinned bug has a ledger row.

---

## Readability (stage 2)

Goal: a score and an ordered fix list per module.

Review the module for:

1. Names: does each name say what the thing is for?
2. Functions: does each have 1 job that you can name? Extract a piece only
   when its name tells the reader more than its code. The limits of the
   project's analyzer are the only numeric limits.
3. Arguments: is there a flag argument, or a group of arguments that always
   travels together?
4. Commands and queries: does a function either change state or return data,
   not both?
5. Error handling: catch-all handlers, `null` returns used as errors, errors
   raised with no context, errors that are swallowed.

Give a score from 0 to 10, then the top fixes in priority order, each with
location and effort.

Requester choices: the fixes to make in this pass versus those that become `Debt ledger`
rows, which naming and error conventions to adopt (write them into
`Adopted conventions`), and if CI should fail below some score.

Exit: each listed fix is applied or logged.

---

## Refactoring (stage 3)

Goal: better structure with no change in behavior.

1. List the smells in the pinned code. Use common names: long function,
   large class, long parameter list, duplicated code, feature envy, data
   clumps, primitive obsession, switch on type, shotgun surgery, divergent
   change, message chains, middle man, speculative generality, dead code.
2. For each smell, name the behavior-preserving refactoring that removes it:
   extract function, inline function, extract class, move function, rename,
   introduce parameter object, replace conditional with polymorphism,
   replace primitive with object, split phase, remove dead code.
3. Run the tests. Apply one refactoring. Run the tests again. If they pass,
   go to the next. If they fail, follow `references/commits-and-undo.md`.
4. Add a `Smell inventory` row for each smell: smell, refactoring, location,
   status.

Requester choices: which smells to fix now and which to log.

Exit: each smell found has a row, and the tests pass after the last step.

---

## Complexity (stage 4)

Goal: fewer, deeper modules with simpler interfaces.

1. Find thin modules that are edited as a group every time.
2. Find leaked decisions: one design choice (a format, a rule, a protocol)
   that many modules must know about.
3. Find code split by the order in which things run (read, then parse, then
   save) instead of by what each part knows.
4. For each cluster, propose a merge into fewer modules with a smaller
   interface that hides the decision.
5. Warn when a merge would join unrelated concerns.
6. Log each cluster with its fix in the `Debt ledger` (type `design`), or
   apply it under the refactoring rules.

Requester choices: which merges happen now.

Exit: every cluster found has a fix applied or a row.

---

## Boundary (stage 5)

Goal: business rules that do not depend on frameworks, with framework and
vendor code in outer adapters.

1. List every import of the web framework, the data access library or a
   vendor SDK from code that holds business rules.
2. For each, propose: move the rule into plain business-rule code that owns
   the interface it needs (for example a repository or a payment port), and
   put the framework or vendor code in an outer adapter that implements it.
3. Write each violation into `Layer map and violations`: violation,
   location, fix, status. Write each choice into `Decision log`.

Requester choices: the scope for this pass, and the third-party service that gets an adapter first.

Exit: each violation is a row, and the chosen scope is done or logged.

---

## Domain (optional, after stage 5)

Offer this stage when the business logic is hard to untangle since code names
differ from the terms the business speaks in.

1. Build a glossary with the business's terms and map code names to them.
2. Give purely technical identifiers their business names, under the refactoring
   rules.
3. Group the code into bounded contexts: which part of the business each
   owns, and how they talk.
4. Write `Bounded contexts` and `Domain glossary` in `ARCHITECTURE.md`.

Requester choices: the terms to adopt, the context boundaries.

---

## Habits (stage 6)

Goal: stop new debt from piling up.

1. Find one business rule that is coded twice or more. Ignore code
   that only looks alike but means different things.
2. Find hacks, workarounds and TODO or FIXME comments that no ticket tracks.
3. Ask the requester what share of each iteration goes to debt, and which
   problems get an immediate fix versus a ticket.
4. Record each item in the `Debt ledger` and the policy in
   `Debt budget and fix-now policy`.

Requester choices: the budget, the fix-now versus ticket policy.

Exit: every hack has a ledger row, and the agreed policy is on file.

---

## Resilience (stage 7)

Goal: one failing outside service cannot take the app down.

1. List each outbound call: HTTP clients, SDKs, queues, mail.
2. For each, check:
   - a connect timeout and a read timeout,
   - a circuit breaker that stops calls while the service fails,
   - its own connection or thread pool (bulkhead), so it cannot use up the
     shared one,
   - a retry rule with exponential backoff and jitter, only for calls that
     are safe to repeat.
3. Write one `Integration point audit` row per dependency. Mark each missing
   item `open`. Example: a call for shipping rates that lacks both a timeout and retries
   gets a row with timeout, breaker and retry all `open`, and the requester
   is asked for the thresholds.
4. Write slow or unbounded queries and pool sizes into
   `Queries and resource use`.
5. Propose health checks with separate jobs. Liveness checks only the
   process itself, so a dependency outage never restarts it. Readiness
   includes a dependency only when the instance cannot serve without it, with
   a short timeout. Deep dependency checks go on a diagnostic endpoint, each
   with a timeout. Also propose metrics for rate, errors and duration of
   requests, and alerts on what users feel (error rate, slow responses).
   Write these into `Health checks and metrics`.
6. Separate deploy from release: feature flags for risky changes, and schema
   changes in expand-then-contract steps (add the new shape, move readers
   and writers, then remove the old shape). Write this into
   `Deploy versus release`.

Requester choices: breaker thresholds (failures and open time), the services
that receive a dedicated pool, and the alert levels.

Exit: every dependency has a row, and each `open` item has a fix or a
ledger row.

---

## Load sizing (stage 8)

Goal: know the real load before spending on scaling.

1. Collect: daily active users, actions per user per day, server requests
   per action over the action mix (from request logs, or counted per
   action type and weighted by its share), records written per day, record
   size, retention.
2. Run `references/script-load-estimate.md`:
   - average requests per second = users x actions x requests per action
     / 86400,
   - peak = average x 2 at the low end, average x 5 at the high end (an
     unsourced rule of thumb: use a measured peak when one exists),
   - storage per year = records per day x size x 365.
3. Find the first bottleneck by measurement (CPU, database reads, database
   writes or storage), and measure the load that resource serves before it
   saturates. Give both to the script as `--bottleneck` and
   `--capacity-rps`. Until both are measured, recommend no scaling step.
4. Consider only the steps that relieve that bottleneck, cheapest first: a
   bigger host, caching with a TTL and a clear invalidation rule, read
   replicas for database reads, and shards only for database writes or
   storage.
5. Apply or defer each candidate step. For each deferred step, write the
   utilization that triggers it into `System context and load`.

Example: 4000 users, 20 actions each, 1 request per action, 4000 records of 2 kB per day, kept 3
years. The mean is near 0.93 requests each second, the peak falls between 1.9 and 4.6, and
3 years of data take near 8.8 GB. With no measured capacity, the script
answers `measure` for every step, so recommend none yet.

Requester choices: which steps to apply now, the trigger numbers.

---

## Data layer (stage 9)

Goal: concurrent requests cannot corrupt data.

1. Name the isolation level the app's transactions really run at: the
   engine default, unless the connection settings or the code set another.
   Confirm it in the config or with a query at runtime. Name the anomalies
   it allows (for example lost updates and write skew under read committed).
2. Find read-then-write paths: code that reads a value, decides, then writes
   (balances, stock counts, unique names). Describe how two requests at the
   same time can break each one.
3. For each path, ask which protection to use. A row lock (`SELECT ... FOR
   UPDATE` or the mapper's equivalent) protects only rows that already
   exist. A rule about absence (a unique name, no second booking of a slot)
   needs a unique constraint, or a serializable transaction that retries on
   a serialization failure.
4. If a second datastore (cache, search index) exists, record how it is kept
   in sync.
5. Write the level, the protected paths and the stores into
   `Data and storage decisions`.

Requester choices: the protection for each path.
