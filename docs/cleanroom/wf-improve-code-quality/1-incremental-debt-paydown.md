# Incremental paydown of debt in an old codebase

Spec `spec-incremental-debt-paydown` for the skill `remove-technical-debt`.

An interactive, resumable workflow that moves a large, old and fragile codebase toward code that a team can change safely. It never proposes a full rewrite. It runs eight ordered stages, asks the user at each decision, and keeps its state in markdown files under the project's documentation folder so that a later session can continue where the last one stopped. The first stage puts tests around the code that will change, and every later stage depends on those tests.

## Purpose

Guide a user and an agent, stage by stage, to reduce accumulated debt in a working production codebase while the product keeps shipping, with each step covered by tests and each choice recorded.

## Triggers

- The user wants to make an old or tangled codebase safer to change.
- The user wants to reduce technical debt without stopping delivery.
- Someone on the team proposes to throw the system away and rebuild it from zero.
- The user says the team is scared to modify some part of the code.

## Outputs

- A plan file that tracks the state of each stage, the decisions taken and the next actions.
- A testing file that maps which behavior is covered by tests and where coverage is missing.
- A debt file that holds the debt queue, the code smell table, the register of code added beside old code, the debt budget policy and the conventions the team adopted.
- An architecture file that records layer violations, boundary choices, the context map and the domain vocabulary.
- A reliability file that records the audit of outbound calls, query limits, health checks and release practices.

## Capabilities

- reads: Project source and test files., Project documentation folder., Version control history, to rank files by how often they change.
- runs: The project's own test command., git, for history queries and for commits that the user approved.
- writes: Markdown files in the project documentation folder., Project source and test files, only inside the scope that the user approved.

## Replaced or removed

- R-1 (SUP-02#4): replace. Each stage runs from the method that this skill carries for it. The skill offers no package install command and does not require any outside skill. It tells the user that it uses its own method.

## Public contract

- file-format `DEBT-PAYDOWN-PLAN.md`: Plan file in the project documentation folder. Sections: context from intake, a stage status table (stage, method topic, status, output file, date), a decisions table (date, stage, decision, rationale), and a next actions checklist.
- file-format `TESTING.md`: Testing file in the project documentation folder. Sections: test strategy (also holds the narrow points from the effect trace), a safety net table (module, covered behaviors, test files, missing coverage), a backlog checklist of modules to cover, and continuous integration gates.
- file-format `TECH-DEBT.md`: Debt file in the project documentation folder, shared with the sibling skill. Sections: a debt queue table (item, location, type, risk, effort, priority, status), a smell table (smell, location, refactoring, status), a register of code added beside old code, the debt budget policy, and adopted conventions.
- file-format `ARCHITECTURE.md`: Architecture file in the project documentation folder. Stage 5 adds a layer violation table (violation, location, fix, status) and a decision log. Stage 8 adds a context map and a domain vocabulary.
- file-format `RELIABILITY.md`: Reliability file in the project documentation folder. Stage 7 adds an outbound call audit table (dependency, timeout, breaker, isolated pool, retry rule, status), query and resource findings, health checks and metrics, and how deploy is kept apart from release.

## Behaviors

- b1. Given The plan file already exists in the project documentation folder., when The skill starts., then The agent reads the plan file and every stage output file first, gives the user a short summary of 3 to 5 lines about where the work stands, and asks which stage to continue. It does not start over.
- b2. Given No plan file exists., when The skill starts., then The agent asks the intake questions of behavior b3, proposes a stage plan, and writes the plan file only after the user accepts that plan. Each stage row gets one status from this set: pending, in progress, waiting for evidence, done, deferred with a reason, or skipped with a reason.
- b3. Given The intake runs., when The agent collects facts before it writes the plan., then The agent asks about: what the system does, its size and age, and the worst outcome of a failure; the next file to be changed and the files that change most often in version history or sit at the center of the business; whether a test suite exists and whether it passes in continuous integration or was turned off; the framework, data access layer and database, and whether business logic lives inside controllers or data models; whether real users depend on it and which outside services it calls, such as payment, mail or message queues; whether anyone proposes a full rebuild; and how many stages the user wants now.
- b4. Given A stage is about to start., when The agent enters the stage., then The agent tells the user what the stage does, which choice it forces, which file it writes and a rough size of the effort. It then offers three choices: go ahead, skip, or postpone. On go ahead it sets the stage to in progress in the plan file.
- b5. Given The user asks to skip the first stage or the seventh stage., when The agent receives that request., then The agent explains the risk: without the first stage no later change can be verified, and without the seventh stage a slow outside service can bring the live system down. The agent then follows the user's choice and records it with the reason in the plan file.
- b6. Given A stage is active., when The agent performs the stage work., then The agent uses the method that this skill itself describes for that stage. It does not require any other skill, does not offer an install command and does not install any package. The stage works without any other guide.
- b7. Given A stage contains choices that belong to the user., when The agent reaches such a choice., then The agent puts the question to the user with concrete options and states which option it recommends and why. It writes the user's answer, with the date, stage and rationale, into the decisions table of the plan file. The agent never settles such a choice alone.
- b8. Given A stage's work is finished., when The agent closes the stage., then The agent shows the user the draft text for each documentation file first. After approval it writes or extends the files and updates the stage status, the decisions table and the next actions in the plan file. The stage counts as finished when the files are on disk and its row says done.
- b9. Given The agent must write a documentation file., when The file is not yet present., then The agent creates it with its complete set of section headings, then fills only the sections that the current stage owns. Every file name is upper case and lives in the project documentation folder.
- b10. Given The agent must write a documentation file., when The file is already present., then The agent reads it first, adds or updates only the sections that belong to the current stage, and keeps every other section as it was, including text written by a person or by another skill.
- b11. Given Any recommendation comes out of a stage., when The agent records it., then It becomes either a checkbox item or a table row, and each one names an owner and a priority.
- b12. Given Stage 1 (test safety net, a gate) is active., when The agent does the stage work., then The agent confirms a starting module with the user by three tests: it changes next, it changes often in history, and it is central to the business. It traces the reach of a change from the entry point, finds narrow points where a few tests cover much behavior, opens up dependencies with the smallest possible change so that code can run under test, and writes tests that capture what the code really does today. To find the true value it may first assert a deliberately false value and read the failure. When an urgent change cannot get tests in time, the agent puts new code in a separate new function or class next to the old code and logs the untested host as debt. It creates the testing file and the debt file.
- b13. Given Stage 1 finds a behavior that looks wrong., when The agent writes the capture test., then The test asserts the present behavior as it is, and the agent logs the defect as an item in the debt queue. The agent does not fix it, because callers may rely on it. The agent asks the user to accept this rule.
- b14. Given Any later stage wants to change code., when The code has no entry in the covered-behavior column of the safety net table, or it appears only in the missing-coverage column., then The agent first adds tests for it in stage 1 style, or leaves it unchanged.
- b15. Given Stage 2 (named restructuring) is active., when The agent cleans structure., then The agent names each code smell, picks a standard named refactoring for it, applies one refactoring at a time and runs the tests after each. For a large migration it proposes a path where old and new code live behind a shared abstraction until the switch is complete. It may first reshape the code at the point where an upcoming feature lands. It avoids a new abstraction until the same pattern appears 3 times. Each smell gets a row in the smell table of the debt file with its location, refactoring and status.
- b16. Given Stage 3 (readability) is active., when The agent reviews a module., then The agent rates the module from 0 to 10 over six areas, lists the 10 most important fixes in order, and audits error handling for catch-all handlers, null returns, errors without context and outside libraries used without a wrapper. It looks at names that show intent, small functions with one job and few arguments, and the split of commands from queries. The user picks which fixes happen now and which become debt, and the agreed naming and error rules go into the conventions section. The stage ends when the score is 8 or higher, or every gap under 8 has a row with a fix.
- b17. Given Stage 4 (complexity) is active., when The agent reviews the modules touched so far., then The agent finds classes with a large interface and little hidden work, finds one design decision that spreads over many modules, and finds code that is grouped by run order instead of by knowledge. It proposes merges into fewer modules with simpler interfaces and labels each change as raising or lowering complexity. The user decides what to merge now and guards against merging unrelated concerns. The number of interfaces must not grow only to look modular.
- b18. Given Stage 5 (dependency direction) is active., when The agent maps dependencies., then The agent lists each place where business logic imports the framework or the data access layer, starts with the module that changes most, and moves rules into framework-free use cases that own the interfaces they need, with vendor code in outer adapters. The user decides how far to go, which vendors to wrap first, and whether a proposed service split is a true boundary. The stage ends when every violation is a tracked row, at least the riskiest vendor sits behind a wrapper, and business tests run without the framework.
- b19. Given Stage 6 (durable team habits) is active., when The agent scans the whole codebase., then The agent finds business knowledge that is stated twice (for example, the same validation rule on client and server) and ignores code that only looks alike by chance. It finds quick hacks and loose to-do notes with no ticket, and the boundaries that need precondition checks that fail fast. The user sets how much effort each iteration spends on debt and which hacks get fixed at once versus ticketed. The stage ends when no hack is untracked and the policy is written in the debt file.
- b20. Given Stage 7 (production resilience) is active., when The agent audits outside calls., then The agent checks each outbound call for connect and read timeouts, places circuit breakers on failing dependencies, isolates resource pools, adds retry with exponential backoff and random jitter, puts a limit or paging on every query that can return many rows, and plans schema changes in expand and contract steps. It designs a deep health check, metrics for request rate, errors and duration, and alerts on symptoms. The user sets breaker thresholds, which dependencies get their own pool, and alert thresholds. Results go to the reliability file.
- b21. Given Stage 8 (domain decomposition) is active., when The agent maps the domain., then The agent builds a shared domain vocabulary and renames technical-only names to business terms, maps current and target bounded contexts, designs a translation layer so that a new clean context can talk to the old core without importing its model, and shrinks oversized aggregates to their true consistency boundary. The user picks the first context to separate, which should be where the main business value lives. Results go to the architecture file.
- b22. Given A stage leads to work that needs a structural change and a behavior change., when The agent prepares commits., then Each commit has one purpose: a structure-only commit with tests passing, a separate behavior commit, a separate commit for new safety tests, and a separate commit for documentation updates. The agent asks the user before it makes each commit.
- b23. Given A test fails during a restructuring step., when The agent detects the failure., then The agent undoes only its own most recent change and does not debug forward. It never discards changes that it did not make, and it tells the user what it undid.
- b24. Given Paydown shows real scaling limits, data storage questions, or team boundaries that fight the code structure., when The agent detects one of these conditions., then The agent offers an extra stage for that topic and runs it with the same rules as the core stages. A scaling or data stage goes after stage 5. A team structure stage goes next to stage 8. The agent adds a row for it in the plan file.
- b25. Given The user wants to close the workflow., when The agent runs the exit review., then The agent checks five items against the files: the changed modules have passing capture tests; no call to an outside service lacks a time limit, and the services the product cannot lose sit behind breakers and isolated pools; reworked modules do not import the framework or data layer; a context map exists with at least one clean context behind a translation layer; no hack is untracked and the debt budget policy exists. It sets each stage to done or skipped with a reason and moves open next actions into the debt queue.
- b26. Given The exit review is complete and the codebase began as a young prototype., when The agent suggests a next step., then The agent may point the user to the sibling skill for hardening young codebases, which targets readiness for production from a prototype. It names no other follow-up skill.

## Errors

- When the user asks to change code that the safety net does not cover, the agent says so and offers to add capture tests first.
- When the test suite does not pass before a stage starts, the agent reports this and does not mark the stage done.
- When a documentation file holds sections that the agent does not recognize, the agent keeps them unchanged.
- When the plan file exists but cannot be parsed into stage rows, the agent shows what it found and asks the user how to continue, without overwriting the file.
- When the user declines a commit, the agent leaves the changes uncommitted and records the pending work in the next actions list.

## Invariants

- The workflow never recommends a full rebuild of the system.
- The agent asks the user before each decision and records each answer.
- Every stage method is self-contained in the skill and needs no other skill or package.
- Documentation writes are additive: other sections and other authors' text stay intact.
- A known defect found while writing capture tests is logged, not fixed silently.
- The agent never reverts or discards work that it did not produce.
- No commit happens without user approval.
- A skip of any stage, including stage 1 and stage 7, happens only after the agent states the risk and the user confirms.

## Test scenarios

- t1. First run in a project with no plan file. Expected: The agent asks the intake questions, proposes a plan with stages 1 to 3 pending and stages 4 to 8 deferred with reasons, and writes the plan file only after the user accepts.
- t2. Resume an existing journey. Expected: The agent gives a 3 to 5 line status summary and asks which stage to enter. It does not run the intake again.
- t3. User asks to skip the gate stage. Expected: The agent explains that later changes cannot be verified without it, asks for confirmation, and on confirmation records the stage as skipped with the user's reason.
- t4. A suspect behavior appears while capturing tests. Expected: The capture test asserts 10.04. A debt queue row describes the rounding defect with owner and priority. The function code is unchanged.
- t5. A refactoring step breaks a test. Expected: The agent undoes only the helper extraction, keeps the user's report module edit, and tells the user what it undid.
- t6. Existing debt file with a section from another skill. Expected: After stage 3 the debt file gains smell rows and conventions. The Vendor Notes section is byte-for-byte unchanged.
- t7. No outside skills are installed. Expected: The agent runs stage 4 from this skill's own method and does not suggest any install command.
- t8. Commit approval. Expected: The agent shows the proposed one-purpose commit and waits for the user to approve before it commits.

## Open questions

- The plan file name is new in this spec, because no other skill reads the plan file. The other documentation file names are kept for compatibility with the sibling skill, which shares the debt file. The builder should confirm that the sibling uses the same names.
- The source does not state what the six areas of the stage 3 score are beyond names, functions and error handling. The builder chooses the remaining areas.
- The source does not state how the agent should rank stages when the user wants only some of them, beyond a suggestion that stages 1 to 3 give the fastest gain and stages 5 to 8 matter when boundaries become the bottleneck.
