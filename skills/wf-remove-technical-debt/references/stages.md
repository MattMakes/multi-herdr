# Stage methods

Each stage below is complete on its own. Nothing here needs another skill, a
guide or a package. Each stage lists its work, what the user must decide,
the files it writes, and when it ends.

Each `Effort` line says what to measure in the project. Before a measurement
exists, ask the team for its own estimate and label it as one. Quote no figure
that neither source gave.

Every finding becomes a checkbox (`- [ ] <action> — owner: <name>, priority: P1`)
or a table line that names who owns it and how urgent it is.

## Stage 1: Test safety net (gate)

Effort: time the first module, then scale by the modules that still need tests.

1. Pick the start module. Propose a module that passes 3 checks, and let the
   user confirm it:
   - the next planned change touches it,
   - it is near the top of the `churn` ranking (`references/script-debt-docs.md`),
   - the business depends on it.
2. Trace effects. Start at the entry point of the planned change and follow
   what the change can affect: return values, fields it mutates, callers,
   writes to storage and outside calls. Mark pinch points: places where a
   small number of tests observe a large amount of behavior. Write them under
   `Test Strategy` in `TESTING.md`.
3. Break dependencies with the least edit that lets the code run in a test:
   pass a collaborator as a parameter, extract an interface, subclass and
   override 1 method, or wrap a static call. Change no logic in this step.
4. Write capture tests. A capture test records what the code does now, not
   what someone thinks it should do. To learn the real value, assert a value
   that you know is wrong, run the test, and copy the actual value from the
   failure message into the assertion.
5. Suspect behavior. When the present output looks wrong, the test still
   asserts the present output. Add a row to the debt queue with owner and
   priority, and leave the code as it is: callers can depend on the odd
   result. Get the user's agreement to this policy once, when the stage opens.
   Example: an input of `10.045` rounds to `10.04`, but the spec wants `10.05`. The
   test keeps `10.04`, a rounding row joins the debt queue, and the code is left
   unchanged.
6. Urgent change with no time for tests: put the new logic in a new function
   or class beside the old code (sprout), call it from the old code, test only
   the new part, and add a row to `Code Added Beside Old Code` that names the
   untested host.
7. Fill the `Safety Net` table with one line per module: what behavior is covered, in
   which test file, and the coverage gap. Modules that still need tests go to `Coverage Backlog` as
   checkboxes. Note which test command runs in CI under `CI Gates`.

User choices: the start module, the suspect-behavior rule, which urgent
changes get a sprout.

Writes: `TESTING.md`, `TECH-DEBT.md`.

Ends when the start module has passing capture tests in CI and its row is in
the `Safety Net` table.

## Stage 2: Named restructuring

Effort: time the first smell, then scale by the smells the user picked.

1. Name each smell with a standard name: long function, large class, long
   parameter list, duplicated code, feature envy, data clumps, primitive
   obsession, switch on type, shotgun surgery, divergent change, message
   chains, middle man.
2. Pick a standard named refactoring for each: extract function, inline
   function, move function, extract class, introduce parameter object, replace
   conditional with polymorphism, replace primitive with object, split phase.
3. Apply 1 refactoring, run the tests, then the next one. A red test means you
   undo your last step (see `SKILL.md`, commits and undo).
4. Where a planned feature will land, reshape that area first, so the feature
   becomes a small edit.
5. Large migration: put an abstraction in front of the old code, make callers
   use it, build the new code behind the same abstraction, switch over, then
   delete the old code. Each step leaves the system working.
6. Remove a repeated decision. Two pieces of code that look the same and
   change for different reasons stay apart.
7. Log every smell as one line of `Smell Table`, with where it sits, the recipe
   used, and its current state.

User choices: which smells to fix now, and whether to start a large migration.

Writes: `TECH-DEBT.md`.

Ends when each chosen smell row is `done` or has a debt queue row.

## Stage 3: Readability

Effort: time the first module, then scale by the modules in scope.

Rate the module on a 0 to 10 scale across 6 areas:

1. Names: a name says what the thing is for, with no need to read its body.
2. Functions: 1 job that you can name, and no flag arguments. Extract a piece
   only when its name tells the reader more than its code. The limits of the
   project's analyzer are the only numeric limits.
3. Error handling: no catch-all handler that swallows errors, no `null`
   returned in place of an error, every error carries context, and outside
   libraries sit behind a wrapper that converts their errors.
4. Commands and queries: a function either changes state or returns a value,
   not both. Side effects are visible in the name.
5. Layout: related code is close together, a file puts its highest-level
   function first and the details below it, and formatting is consistent.
6. Tests: each test shows 1 behavior, with a name that states it.

Then rank the fixes, highest value first. The user picks the
fixes for now. The rest become debt queue rows. The naming and error rules
that the user accepts go under `Conventions` in `TECH-DEBT.md`.

Writes: `TECH-DEBT.md` (smell rows, debt queue rows, `Conventions`).

Ends when each fix the user picked is applied, and each other low-scoring
area is logged with a planned fix.

## Stage 4: Complexity

Effort: time the first module, then scale by the modules that earlier stages
touched.

Review only the modules that earlier stages touched.

1. Shallow modules: a class with a wide interface that hides little work.
2. Leaked decisions: 1 design decision (a format, a protocol, a rule) that
   several modules must all know.
3. Time-order split: code split by the order the steps run in, not by the
   knowledge each part owns.

For each, propose combining them into a smaller set of modules whose interfaces are narrower. Label
each proposal `lowers complexity` or `raises complexity`. Do not add
interfaces only to make code look modular: the interface count must not rise
for that reason. The user picks the merges for this pass, and checks that a merge
does not join concerns that have nothing to do with each other.

Writes: `TECH-DEBT.md` (debt queue rows for merges not done now).

Ends when each finding is merged or has a debt queue row.

## Stage 5: Dependency direction

Effort: in slices. Time the first one, then scale by the open
`Layer Violations` rows.

1. In code that holds business rules, find every import of the web framework, the ORM or
   another data access library. Each one gets a row in `Layer Violations`
   (violation, location, fix, status) in `ARCHITECTURE.md`.
2. Begin where the churn ranking is highest.
3. Move the business rule into a use case with no framework import. The use
   case defines the interface it needs (for example a repository or a mail
   port). An adapter in the outer layer implements it with the vendor code.
4. Test the use case with no framework running.
5. Record each boundary choice in `Decision Log`.

User choices: the scope, the third-party service that gets an adapter first, and if a
planned move to its own service marks a true boundary or just a folder.

Writes: `ARCHITECTURE.md`.

Ends when each violation is a row, the riskiest vendor is behind a wrapper,
and the business tests run with no framework.

## Stage 6: Durable team habits

Effort: time the scan of 1 module, then scale by the modules in the codebase.
The budget policy sets the share of each later iteration.

Scan the full codebase:

1. Duplicated knowledge: the same business rule written by hand in 2 places,
   so that the copies can drift apart. A server check that repeats a client
   check is needed, because the server cannot trust the client: keep it, and
   give both checks one source where the stack allows it. Code that only looks
   the same by accident is not duplication. Leave it.
2. Hacks and loose `TODO` or `FIXME` notes with no ticket.
3. Boundaries that need a precondition check that fails early with a clear
   message.

User choices: the share of each iteration spent on debt, and the hacks that get a
fix now and which get a ticket.

Writes: `TECH-DEBT.md` (`Debt Budget Policy`, debt queue rows, `Conventions`).

Ends when each hack has a ticket or a fix, and the budget policy is written.

## Stage 7: Production resilience

Effort: time the first dependency, then scale by the outbound dependencies.

1. Outbound calls: each call to another service has a connect timeout and a
   read timeout.
2. Circuit breakers on dependencies that fail or slow down.
3. Isolated resource pools (separate connection or thread pools) so that 1
   slow dependency cannot use up the pools of the others.
4. Retries whose wait doubles each time plus a random offset, only for idempotent
   calls.
5. Queries: any query with no fixed bound on its result size gets a limit or pagination.
6. Schema changes: first add the new form, migrate,
   then remove the old form in a later release.
7. Health: a deep health check that tests real dependencies, counts of
   requests, failures and latency, and alerts on what users notice.
8. Deploy apart from release: feature flags or a dark launch, so code can ship
   before users see it.

User choices: breaker thresholds, the services that receive a dedicated pool,
and the alert levels.

Writes: `RELIABILITY.md`.

Ends when each outbound call has a row in `Outbound Call Audit`.

## Stage 8: Domain decomposition

Effort: in slices. Time the first context slice, then scale by the slices that
remain.

1. Build a shared vocabulary with the people who know the business. Rename
   names that are only technical (`DataManager`, `Processor`) to business
   terms. Add each term to `Domain Vocabulary`.
2. Draw the current bounded contexts and the target ones in `Context Map`.
3. Design a translation layer between them: the new clean context reaches the legacy core
   through it and never imports the legacy model.
4. Shrink aggregates that are too large to the smallest set of data that must
   change together in 1 transaction.

User choice: the first context to separate. Recommend the one that holds the
main business value.

Writes: `ARCHITECTURE.md`.

Ends when the context map exists and 1 clean context sits behind a translation
layer.

## Extra stages

Offer an extra stage when the work shows 1 of these:

- Scale limits or questions about data storage: put the stage after stage 5.
- Team boundaries that work against the code structure: put the stage beside
  stage 8.

Write the extra stage with the same parts as the stages above: work, user
choices, files, end condition. Add its row to the plan before it starts.
