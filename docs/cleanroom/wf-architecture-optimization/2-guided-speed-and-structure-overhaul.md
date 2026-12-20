# Guided overhaul of an existing codebase for speed, clean structure and readability

Spec `spec-guided-speed-and-structure-overhaul` for the skill `architecture-optimization`.

An interactive, multi-session program that takes a shipping application which has become slow and hard to change, and improves it in 8 ordered stages. The agent asks the operator before each choice, keeps a progress tracker plus several topic documents in the project's docs folder, and only keeps a speed change when a measurement proves it helped.

## Purpose

Lead a user, one stage at a time, from a working but slow and tangled codebase to one with measured speed targets met, dependency direction restored, deeper modules, and guards that stop regressions. Every stage asks the user to decide, and records results in durable markdown documents so a later session can continue.

## Triggers

- The user wants an existing application to respond faster.
- The user reports that specific endpoints, pages or database queries are slow.
- The user says module boundaries have drifted and changes feel risky in a system that already works.
- The user says the app works but gets slower over time.

## Outputs

- A progress tracker document that lists all 8 stages with a state for each, the context gathered at the start, a table of decisions, and a checklist of next actions.
- A performance document with measured starting numbers and targets, observed traffic and data volume, profiler hotspots, and a change log with before and after numbers and a keep or revert verdict.
- A testing document with a map of which behavior is covered by tests, a backlog of modules that still need covering tests, and the list of checks that run in continuous integration.
- A technical debt document with a debt table, a table of code smells and the named fix for each, a register of new code placed beside untested old code, a debt allowance policy, and team conventions.
- An architecture document with system context, the layer map with a table of dependency violations, optional domain context and vocabulary sections, storage and data decisions, and a dated decision log.
- A reliability document that audits each outbound dependency for timeout, breaker, isolated pool and retry settings, plus resource findings, health and metric design, and release practice notes.

## Capabilities

- reads: The user's project source code and tests., Markdown documents in the project docs folder.
- runs: The project's own test command., The project's own profiler, load test or benchmark tools, chosen with the user., Version control commands for commit and revert, only after user approval., Database query plan and statistics commands, after user approval and preferably on a non-production database.
- writes: Markdown documents in the project docs folder, only after user approval., The user's project source code and tests during refactoring and speed stages, only after user approval.

## Replaced or removed

- R-1 (SUP-02#1): replace. Each stage runs from the method text that ships inside this skill. The skill never searches for, installs, loads or suggests another skill and never proposes a package install command. The tracker records no mode switch between installed and bundled methods.

## Public contract

- file-format `docs/SPEED-OVERHAUL-TRACKER.md`: The progress tracker. It holds context, a stage state table, a decision table and a next-actions checklist. A later session finds the program by this file name.
- file-format `docs/PERFORMANCE.md`: Measured baselines and targets, observed load, profile hotspots, and the before and after change log.
- file-format `docs/TESTING.md`: Test coverage map, backlog of modules to cover, and the list of continuous integration checks.
- file-format `docs/TECH-DEBT.md`: Debt table, smell table, register of code added beside untested code, debt allowance policy, and conventions. Other programs share this file.
- file-format `docs/ARCHITECTURE.md`: System context, layer map and violations, domain context and vocabulary, storage decisions, and the decision log. Other programs share this file.
- file-format `docs/RELIABILITY.md`: Outbound dependency audit, resource findings, health checks and metrics, and release practice.
- constant `pending`: Tracker state for a stage that has not started.
- constant `in-progress`: Tracker state for the stage the user chose to run now.
- constant `awaiting-evidence`: Tracker state for a stage blocked on measurements still being gathered. It always comes with a next-action row.
- constant `done`: Tracker state for a finished stage whose documents are written.
- constant `deferred`: Tracker state for a postponed stage. A reason follows after a colon.
- constant `skipped`: Tracker state for a stage the user chose not to run. A reason follows after a colon. Stage 1 can never take this state.

## Behaviors

- b1. Given The project docs folder already holds the progress tracker., when The skill starts., then The agent reads the tracker and every topic document first, gives the user a short summary of 3 to 5 lines about where the program stands, and asks which stage to enter. It continues the existing program and never starts a new one over it.
- b2. Given No progress tracker exists., when The skill starts., then The agent asks 7 opening questions: what the system does and what slowness costs the business; what evidence of slowness exists; which user flows hurt most and which modules serve them; whether automated tests exist and pass; the language, framework, data access layer, database, cache and hosting; real traffic figures for average and peak request rate, data size and growth; and how many stages the user wants now. It then creates the tracker with all 8 stages set to pending and asks the user to confirm the plan.
- b3. Given The user picks a stage to enter., when The stage opens., then The agent states the stage goal, the choice the stage will force, the document it will produce and a rough effort size. It offers 3 options: go ahead, skip, or postpone. On go ahead it marks the stage as in-progress in the tracker.
- b4. Given A stage is running., when The agent reaches a decision listed for that stage., then The agent puts the decision to the user with concrete options and names the option it recommends. It writes the answer, the date and the reason into the decision table of the tracker. The agent never makes a stage decision on its own.
- b5. Given A stage has produced its findings., when The stage closes., then The agent shows the user the proposed document text and waits for approval. After approval it writes or extends the named documents, sets the stage to finished, and updates the decision table and next actions.
- b6. Given A topic document is about to be written., when The file does not exist yet., then The agent creates it with every section heading of that document's skeleton, then fills only the sections the current stage owns. When the file exists, the agent adds or updates its own sections and leaves sections written by others unchanged.
- b7. Given Stage 1, the safety and measurement stage, is running., when The agent works on the in-scope hot flows., then The agent builds 2 independent nets. For behavior, it finds the code points that later stages will change, opens the smallest seam to put that code under test (for example by passing a dependency in through the constructor with the old value as default), and writes characterization tests that record what the code does today, including known bugs, which it logs as debt rather than fixing. For speed, it profiles the real workload with realistic data size, records 50th, 95th and 99th percentile latency, throughput and resource use per flow, checks each resource for utilization, saturation and errors, and agrees a numeric target per metric and 1 fixed measuring tool with the user.
- b8. Given Stage 1 has covering tests but the profile is not yet collected., when The agent updates the tracker., then The agent records the 2 nets separately. Passing tests open stages 2 to 4. A recorded baseline with a target opens stages 5 and 6. A stage that waits for evidence gets the awaiting-evidence state and a next-action row that names the evidence, the owner and the date.
- b9. Given Stage 2, the boundary stage, is running., when The agent maps dependencies., then The agent maps actual imports, lists each place where business rules depend on a framework, data access library or vendor SDK, and plans to move the hot-path business logic out into use cases with no framework import, each depending on an interface that the inner layer defines. It recommends full boundaries only where change is likely, such as the database, outside services and the delivery layer, and works seam by seam under the stage 1 tests.
- b10. Given Stage 3, the module depth stage, is running., when The agent reviews hot-path modules., then The agent rates each module by how much it does against how complex its interface is. It flags thin forwarding classes, design decisions repeated across several modules, and modules split by execution order instead of by knowledge. It proposes merges and single owners for each repeated decision, and warns against merging concerns that are not related.
- b11. Given Stage 4, the refactoring stage, is running., when The agent changes hot-path code., then The agent names each smell and the standard named refactoring that fixes it, and applies 1 refactoring at a time with the tests run before and after. A failing test causes the step to be undone and retried in a smaller step. Structure changes go in separate commits from behavior or speed changes. Before a planned speed change, the agent first reshapes the code at that spot so the speed change is small.
- b12. Given Stage 5, the bottleneck stage, is running., when The agent picks what to speed up., then The agent ranks hotspots by their share of measured time, using Amdahl's law to show the upper limit of any gain. It checks the gap against the target with real traffic numbers, or with an estimate of daily users times actions per day divided by 86400 seconds when no real numbers exist. It then proposes fixes cheapest first: algorithm and call shape, then pool and concurrency sizing using Little's law, then a larger machine, then a read cache with expiry and a named invalidation event, then moving slow work to a queue, then read replicas, and sharding only with evidence.
- b13. Given Stage 6, the data layer stage, is running., when The agent audits the database., then The agent reads real query plans with timing, looks for one query per row patterns, missing indexes on real access paths, unbounded lists, wide row selection and deep offset paging, and weighs each new index against its write cost. It finds the actual default transaction isolation level and fixes read-then-write paths with an explicit row lock, a constraint or a serializable transaction. It recommends a derived store fed from a change stream over writing to 2 stores from the application.
- b14. Given Stage 7, the failure resilience stage, is running., when The agent audits outbound calls., then The agent lists every outbound dependency and records for each a connect and read timeout derived from the flow target, a circuit breaker for critical ones, a dedicated pool, retry with exponential backoff and jitter on idempotent calls only, a cleanup policy for anything that grows, and per-endpoint rate, error and duration metrics with alerts on symptoms the user feels.
- b15. Given Stage 8, the habits stage, is running., when The agent locks in the gains., then The agent proposes a continuous integration check per hot path target, such as a query count assertion, a benchmark threshold or a nightly load test. It finds duplicated business knowledge and duplicated queries, untracked temporary hacks, and vendor choices without an owned interface. It asks the user for a per-iteration debt allowance and writes the team conventions down.
- b16. Given A speed change was applied to reduce a measured number., when The agent measures it again with the same tool., then The agent logs the before and after values in the performance change log. If the number did not improve, the agent recommends reverting the change. Resilience and gating work is judged by its own stage completion rule, not by latency.
- b17. Given A step calls for undoing code changes or making a commit in the user's repository., when The agent is about to act., then The agent shows what it will undo or commit and waits for the user's approval before it runs the action.
- b18. Given A stage would gain from a dedicated method skill that is not part of this skill., when The stage runs., then The agent runs the stage from the method text bundled inside this skill. It does not search for, install or load any other skill, and it does not suggest an install command.
- b19. Given Extra conditions appear during the program: poor readability across the whole codebase, boundaries that fight the business vocabulary, slowness that sits in the browser, or several teams sharing the system., when The condition first becomes true., then The agent offers an optional extra stage under the same rules: a naming, function size and error handling pass; a domain vocabulary and context map; a browser page speed audit covering load, interaction and layout shift metrics; or a team load and ownership review.
- b20. Given All chosen stages are finished, postponed with a reason or skipped with a reason., when The program closes., then The agent walks the exit checklist, moves any open next actions into the performance change log and the debt document, and closes the tracker. It may tell the user in plain words what kind of follow-up work fits next, without naming or loading other skills.

## Errors

- If the user asks to skip stage 1, the agent refuses the skip and offers to postpone it instead, because stage 1 gates every later stage.
- If the only evidence of slowness is user complaints, the agent makes adding measurement the first step before any speed change.
- If a stage needs the output of an earlier stage that does not exist yet, the agent says which document is missing and offers to run the earlier stage first.
- If no query-level statistics source is available on the database, the agent explains which source it needs and asks the user to enable it on a non-production database or to approve it for production explicitly.
- If the user wants a change on code that has no covering test, the agent declines the structural change until behavior is covered or the user records the risk as debt.
- If a cache path has no event that can be named for invalidation, the agent advises against caching that path.

## Invariants

- The agent never makes a stage decision silently. Each decision goes into the tracker with date and reason.
- The agent never writes a document before the user approves the proposed text.
- Stages run in their numbered order, except that stages 5 and 6 may swap when the profile shows the database dominates.
- If the code layout is healthy and only speed hurts, stages 2 and 3 may shrink to a review that changes no code. The review result is still written down.
- Stage 7 may be skipped only when an earlier reliability audit is checked and found current.
- Each proposal the agent writes down names an owner and a priority, either in a table or as a checklist item.
- Document files live in the project docs folder with upper-case names.
- Structural changes touch only code that tests cover and keep behavior the same.
- The agent never reverts code or commits without the user's approval.
- The agent asks the user before it enables logging or extensions on any database, and it prefers a non-production database.
- When a realistic data set is needed, the agent prefers synthetic data. If it uses a copy of production data, it asks the user to confirm the copy is masked or that personal data handling is approved.
- The skill loads, installs and suggests no other skill. All stage methods ship inside the skill.
- Load numbers live only in the performance document. The architecture document cites them and does not repeat them.

## Test scenarios

- t1. First run in a project with no docs folder. Expected: The agent asks the 7 opening questions, then proposes a tracker with 8 stages, all not started, and waits for the user to confirm before it writes the file.
- t2. Resume an existing program. Expected: The agent reads all documents, gives a summary of 3 to 5 lines, and asks which stage to enter. It does not repeat the opening questions.
- t3. User tries to skip the gate stage. Expected: The agent explains that stage 1 cannot be skipped, offers to postpone it, and does not open stage 5 until a baseline exists.
- t4. Speed change does not help. Expected: The agent logs before 820 ms and after 815 ms with a revert verdict, recommends reverting, and asks for approval before it undoes the change.
- t5. Database statistics not enabled. Expected: The agent asks whether a staging copy exists, recommends enabling the statistics source there, and does not change the production database without explicit approval.
- t6. Amdahl estimate. Expected: The agent reports an overall speedup of about 1.064 times and ranks the function below hotspots with a larger time share.
- t7. Little's law sizing. Expected: The agent computes 120 requests in flight, notes that 64 threads cannot hold them, and recommends sizing pools or cutting latency before adding a cache.
- t8. Existing document with foreign sections. Expected: The agent adds or updates only its own sections and leaves the other team's section unchanged.
- t9. No outside skill loading. Expected: The agent runs stage 4 from its bundled method text and does not propose an install command.

## Open questions

- Should the optional extra stages write to documents outside the 6 listed, such as a metrics, website or operations document, or should their findings go into the existing 6 documents?
- Should the closing hand-off name follow-up topics at all, given that the skill no longer routes the user to other skills?
- What exact section headings must each document keep so that other programs which share the debt and architecture documents stay compatible?
