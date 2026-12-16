# Guided architecture design for a new application

Spec `spec-guided-new-app-architecture` for the skill `design-code-architecture`.

An interactive, resumable session that walks a user from an application idea to a recorded architecture. The agent works through 8 ordered stages plus 1 optional stage. It asks the user to choose at each decision point, offers its own recommendation, and stores every outcome as markdown in the project's documentation folder so a later session can continue where the last one stopped. The guiding idea: spend care only on choices that are costly to undo, and keep everything else as simple as possible.

## Purpose

Help a user design the structure of an application that does not exist yet: module boundaries, the business model and its vocabulary, capacity sizing, persistence choices, failure handling, a first end-to-end slice, and a fixed first-release scope. The agent records each choice with its reasons in project documents.

## Triggers

- The user wants to plan the structure of an application they have not built yet.
- The user asks how to organise a new app, where to draw module or service lines, or how to model the business area.
- The user asks whether a new system should be one deployable unit or several networked services.
- The user returns to continue an architecture plan that an earlier session started.

## Outputs

- A progress tracker document in the project documentation folder that lists every stage with its state, the key choices made, and the next actions.
- An architecture document that holds system context, a layer map, the business contexts and glossary, persistence choices, and a dated log of choices with the options turned down.
- A reliability document that lists every outbound dependency with its timeout, breaker, isolation pool and retry rule, plus health checks, metrics and release practice.
- Additions to a testing document and to a technical debt document, and, for multi-team projects, to an operations document.

## Capabilities

- reads: Markdown documents in the project documentation folder.
- writes: Markdown documents in the project documentation folder, only after user approval.

## Replaced or removed

- R-1 (SUP-02#5): replace. Each stage runs from the method written into the skill itself. The skill never offers a download or install command and never hands a stage to another skill found by name. The agent tells the user that the built-in method is in use.

## Public contract

- file-format `docs/ARCH-JOURNEY.md`: Progress tracker. Holds context from the interview, a stage table with state and date, a key choices table, and a next actions checklist.
- file-format `docs/ARCHITECTURE.md`: Architecture record. Holds system context, layer map with violations, business contexts, glossary, persistence choices and a dated choice log.
- file-format `docs/RELIABILITY.md`: Failure handling record. Holds a per-dependency table, resource findings, health checks and metrics, and release practice.
- file-format `docs/TECH-DEBT.md`: Debt record that this skill extends with smells, conventions, a debt budget policy and a ledger of deferred items.
- file-format `docs/TESTING.md`: Test record that this skill extends with a test strategy, the first end-to-end path and the CI checks.
- file-format `docs/OPERATIONS.md`: Operations record that the optional stage extends with the team structure.

## Behaviors

- b1. Given A session starts in a project., when The agent begins work., then Before anything else, the agent reads the tracker and every stage document that already exists. If the tracker exists, it gives the user a status recap of 3 to 5 lines and asks which stage to open next. It never restarts a plan that has a tracker.
- b2. Given No tracker exists yet., when The agent starts the plan., then The agent runs a first-run interview of 7 questions: the app's purpose and its single strongest differentiating feature; the preferred language, framework, mapping layer and database; realistic first-year users and their main actions; the external services it will call; which store owns the authoritative data and whether secondary read needs exist such as search or reporting; whether real demand for the idea has been checked; and how many teams will own it and how much of the plan the user wants now.
- b3. Given The interview answers show that nobody has checked demand for the app., when The agent evaluates the answers., then The agent tells the user to confirm market demand before investing in architecture, and does not proceed as if the idea were proven.
- b4. Given The interview is complete., when The agent builds the tracker., then The agent proposes which stages to run, skip or lighten, then writes the tracker with one row per stage. Each row holds one of these states: pending, in progress, waiting on evidence, done, deferred with a reason, or skipped with a reason. The user confirms the stage plan before the agent continues.
- b5. Given First-year load is far below any scaling threshold, or one team owns the app., when The agent proposes the stage plan., then The agent suggests skipping the heavy scaling and replication work, recording that one indexed database is enough. For a single team it suggests skipping the optional team-alignment stage. It never proposes skipping the boundary stage or the business modelling stage, and it treats the failure-handling stage as required when the app has live users and calls external services.
- b6. Given The user is about to open a stage., when The agent introduces the stage., then The agent states what the stage does, which choice it forces, which document it changes, and a rough effort estimate. It offers 3 options: go ahead, skip, or defer. A stage flagged as mandatory can only be deferred. On go ahead, the tracker row moves to in progress.
- b7. Given A stage is in progress., when The stage reaches a choice point., then The agent puts each choice to the user with concrete alternatives and states which one it favours. It writes the chosen option into the tracker's key choices table. The agent does not settle any listed choice on its own.
- b8. Given A stage has produced its content., when The agent is ready to save results., then The agent shows the draft document content and waits for the user to approve it. Only after approval does it write the documents and update the tracker row, the key choices and the next actions. The stage is done when the files exist and the row says done.
- b9. Given A target document does not exist yet., when A stage needs to write to it., then The agent creates it with the full set of section headings for that document, then fills only the sections its stage owns. If the document exists, the agent reads it first and adds or updates only its own sections, leaving other content untouched.
- b10. Given Stage 1 covers module boundaries., when The stage runs., then The agent lays out one concrete first feature in rings, with business entities and use cases in the centre and the web, database and vendor adapters outside. Inner code never refers to outer code, and the core is planned so it can be tested without a database, web server or framework. Full interfaces go only where change is likely. The user chooses between one modular deployable and several services, with the modular single unit as the default. The agent creates the architecture document with system context, a layer map with a violations table, and a first log entry.
- b11. Given Stage 2 covers the business model., when The stage runs., then The agent builds a shared vocabulary from the words the team really uses and maps contexts where a term has one meaning each. It defines small consistency clusters that link to each other by identifier, and classes each area as core, supporting or generic. The user decides where one word keeps separate meanings and which area deserves deep modelling versus a bought solution. The agent adds a context map and a glossary table of term, meaning and code name to the architecture document.
- b12. Given Stage 3 covers capacity sizing., when The stage runs., then The agent computes average requests per second as daily users times actions per user per day divided by 86400 seconds, and peak as 2 to 5 times the average. Yearly storage is records per day times record size times retention. It names the first likely bottleneck and lists scaling techniques not yet needed. For each technique the log shows one of 2 outcomes: adopt now, with a reason, or postpone, with the threshold value that would bring it back.
- b13. Given Stage 4 covers persistence., when The stage runs., then For each workload the agent picks a data model and storage engine by access pattern, records the database's real default isolation level, and finds paths where reading and then writing can break an invariant under concurrency. Each such path gets an explicit row lock or a serializable transaction. The user decides between one store and several, and whether a secondary read need justifies a derived copy with a defined sync method. Results go into a persistence section of the architecture document.
- b14. Given Stage 5 covers module depth., when The stage runs., then The agent looks for thin pass-through modules to merge and for one design fact spread over many modules. The user decides which merges to make, without fusing unrelated concerns, and which team conventions to adopt. Findings go into a smell list and an agreed conventions list in the technical debt document.
- b15. Given Stage 6 covers failure handling., when The stage runs., then For every outbound dependency the agent sets connect and read timeouts. Critical dependencies also get a circuit breaker and a separate resource pool, and retries use backoff with random jitter. Every list endpoint is paged. The agent also specifies a deep health check, rate, error and duration metrics, schema changes in widen-then-narrow steps, feature flags, and a rollback path. The user chooses breaker limits, pool splits and degraded behaviour. The agent advises against chaos testing and multi-region failover for early user counts. It creates the reliability document.
- b16. Given Stage 7 covers a first working slice and team habits., when The stage runs., then The agent defines one thin but real request path through every layer down to the database and back. That path becomes both the earliest full-stack test and the earliest CI check. Each vendor goes behind an interface the project owns. The user sets a policy for fixing small hacks quickly and a debt budget per iteration. The agent extends the testing document and the technical debt document.
- b17. Given Stage 8 covers first-release scope., when The stage runs., then The user fixes a time budget for the architecture work, and scope is cut to fit it. Speculative abstractions are removed, simplified, or deferred with a revisit trigger. The agent confirms that no costly-to-undo choice is dropped to save time. It logs what is deliberately not built and adds deferred items to a debt ledger with their triggers.
- b18. Given The interview says that 2 or more teams share ownership., when Stage 2 completes., then The agent offers an optional stage that aligns team ownership with the business contexts, and records the team structure in the operations document.
- b19. Given A stage would normally hand its method to another named skill., when The stage runs., then The agent runs the stage itself from the method this spec describes for it. It does not load an outside skill by name and does not offer to download or install anything. It tells the user that the built-in method is in use.
- b20. Given All stages are done or skipped with a reason., when The plan closes., then The agent checks an exit list: each costly choice has a log row with rejected options, the core runs without infrastructure, outbound calls have timeouts and lists are paged, the first slice is a CI check, and the first release has a fixed scope. It carries open next actions into the architecture log and the debt document. It then suggests next steps in plain words without naming other skills.

## Errors

- If the user has not confirmed a resume point or a stage plan, the agent waits and does not write any document.
- If the user rejects a draft document, the agent revises it and asks again, and the tracker row stays in progress.
- If the user tries to skip a mandatory stage, the agent explains that it can only be deferred and offers deferral.
- If an existing document has sections that another plan owns, the agent leaves them unchanged.
- If the project already has a working codebase, the agent says this skill targets new designs and suggests a review of the existing code instead.

## Invariants

- Every choice that is costly to reverse gets a log row with date, choice, reason and rejected options before any code depends on it.
- The agent writes nothing to the project without the user's explicit approval of the content.
- The default recommendation is one modular deployable unit. Separate services appear only along business contexts that have proved themselves.
- Stages run in a fixed order, and each stage expects the documents of the earlier stages to exist.
- Document files live in the project documentation folder and use upper-case names.
- The agent writes every suggestion as a table entry or a tick-box item, and each one names an owner and a priority.
- The skill only writes markdown documents. It runs no programs and makes no network calls.

## Test scenarios

- t1. First run with no tracker. Expected: The agent asks the 7 interview questions, proposes a stage plan, and creates the tracker with 9 rows in state pending only after the user confirms.
- t2. Resume with an existing tracker. Expected: The agent gives a recap of 3 to 5 lines, asks which stage to open, and does not rerun the interview.
- t3. Capacity arithmetic. Expected: Average load is about 0.42 requests per second, and the peak range is about 0.83 to 2.1 per second. The agent defers sharding and replicas with trigger numbers in the log.
- t4. Unvalidated idea. Expected: The agent advises checking demand first and does not move into architecture stages as if the idea were proven.
- t5. Approval gate before writing. Expected: The agent revises the draft reliability table, asks again, and writes the file only after a yes.
- t6. Extending a shared document. Expected: The agent adds its smell list and conventions sections and leaves the other section byte for byte unchanged.
- t7. Stage method without outside skills. Expected: The agent runs the persistence method itself, states that it uses the built-in method, and offers no install command.

## Open questions

- Which stages count as mandatory, beyond the rule that the first 2 stages and, with live users, the failure stage are never skipped?
- What scale should the rough stage effort estimate use?
