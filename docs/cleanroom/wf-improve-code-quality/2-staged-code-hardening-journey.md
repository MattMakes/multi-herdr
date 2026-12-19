# Staged, resumable hardening of a young untested codebase

Spec `spec-staged-code-hardening-journey` for the skill `improve-code-quality`.

An interactive guide that takes a recently built application with few or no tests to a state that is safe to change and to run in production. It works in nine ordered stages: a test safety net first, then readability, small structural refactors, module consolidation, a boundary between business rules and frameworks, team habits, production resilience, load sizing and data correctness. It asks the user at each decision, records every outcome in markdown files in the project's documentation folder, and can resume in a later session from those files.

## Purpose

Guide a user, stage by stage, from a working but untested young codebase to one with a behavior-pinning test net, clearer code, a clean dependency direction and production hardening, with each decision confirmed by the user and recorded in project documentation.

## Triggers

- The user wants to make a quickly built or AI-generated prototype safe to change.
- The user wants tests in place before a refactor.
- The user says the app works but they are afraid to modify it.
- The user wants a production-readiness pass on a young codebase.
- The user asks to continue an earlier hardening plan that already has a tracker file.

## Outputs

- A plan tracker markdown file in the project documentation folder with the status of each stage, the key decisions and the next actions.
- A testing record markdown file that maps modules to pinned behaviors, test files and gaps.
- A debt record markdown file with a debt ledger, a smell inventory, a register of code added beside untested code, a debt budget policy and adopted conventions.
- Additions to an architecture record markdown file: layer violations, a decision log, system context with load numbers, and data and storage decisions.
- A reliability record markdown file with an audit of outbound dependencies, resource findings, health checks and metrics, and a deploy versus release plan.
- Code changes and tests in the user's repository, each made only after the user approves the stage and, for commits, the commit.

## Capabilities

- reads: The user's project source code and tests., The project documentation folder., The project's version control history, to find high-churn modules.
- runs: The project's own test command., git, read-only for history, and for commits only after user approval.
- writes: Markdown record files in the project documentation folder., Source and test files in the user's project, after user approval of the stage.

## Replaced or removed

- R-1 (SUP-02#2): replace. Each stage runs from a method that the skill itself contains. The skill never offers or runs a package install command and never loads an outside skill. It tells the user once per stage that it uses its built-in method.

## Public contract

- file-format `IMPROVE-CODE-QUALITY-PLAN.md`: The plan tracker in the project documentation folder. Sections: context from intake, a stage status table (stage, method, status, record, date), a key decisions table (date, stage, decision, rationale), and next actions as checkboxes with owner and due date.
- file-format `TESTING.md`: The testing record. Sections: test strategy, a safety net map table (module, pinned behaviors, test files, gaps), a characterization backlog of checkboxes with risk and priority, and CI gates.
- file-format `TECH-DEBT.md`: The debt record. Sections: a debt ledger table (item, location, type, risk, effort, priority, status), a smell inventory table (smell, location, refactoring, status), a register of code added beside untested code, a debt budget and broken-windows policy, and adopted conventions.
- file-format `ARCHITECTURE.md`: The architecture record that the skill extends. Sections it owns: a layer map with dependency violations (violation, location, fix, status), a decision log, system context with load numbers, data and storage decisions, and for the optional stage bounded contexts and a domain glossary.
- file-format `RELIABILITY.md`: The reliability record. Sections: an integration-point audit table (dependency, timeout, circuit breaker, bulkhead, retry policy, status), query and resource findings, health checks and metrics, and deploy versus release.
- constant `stage statuses`: pending, in-progress, awaiting-evidence, done, deferred: <reason>, skipped: <reason>.

## Behaviors

- b1. Given The project documentation folder already contains the plan tracker., when The skill starts., then It reads the tracker and every record file that exists, gives a summary of 3 to 5 lines of where the journey stands, and asks which stage to enter. It does not restart the journey or overwrite the tracker.
- b2. Given No plan tracker exists., when The skill starts., then It asks the intake questions: what the app does and the worst result of a failure; which module changes next and which has the most churn or is core domain; whether tests exist and pass; the framework, data access layer and database; whether it is live with real users and at what volume; which outside services it calls; and how much of the journey the user wants now.
- b3. Given The intake answers are complete., when The skill builds the plan., then It proposes a status for each of the nine stages plus the optional domain-language stage, using these rules: suggest skipping load sizing and data-layer stages when real load is far below any scaling need; recommend against skipping the safety net stage; recommend against skipping the production resilience stage once real users exist. It shows the plan, and on user confirmation it creates the tracker from the full tracker skeleton.
- b4. Given The user asks to skip the safety net stage or the production resilience stage., when The skill handles the request., then It states the concrete risk of the skip (unverifiable later changes, or failures from outside services in production) and recommends deferral instead. If the user still chooses to skip, it records the stage as skipped with the user's reason and continues. It also records in the tracker that later stages run without a pinned safety net, when that is the case.
- b5. Given A stage is about to start., when The skill enters the stage., then It announces what the stage does, the decision the stage forces, the record it writes and a rough effort. It offers proceed, skip or defer. On proceed it marks the stage in-progress in the tracker.
- b6. Given A stage is in progress., when The skill does the stage work., then It uses its own built-in method for that stage. It does not load, require, name or offer to install any other skill or package. It states at the start that it runs the built-in method.
- b7. Given A stage has open choices for the user., when The skill reaches each choice., then It asks the user, gives concrete options and its recommendation, waits for the answer, and records the choice, the date and the rationale in the tracker's decisions table.
- b8. Given The stage work is complete., when The skill closes the stage., then It shows the draft content for the record files and asks for sign-off. On approval it writes or extends the record files and updates the tracker: stage status, decisions and next actions. The stage is done only when the files are written and the tracker row shows done.
- b9. Given A record file must change., when The skill writes it., then It reads the file first. If the file is missing, it creates it from the full skeleton with all section headings and fills only the sections of the current stage. If the file exists, it adds or updates only its own sections and keeps all other content. Every recommendation becomes a checkbox item or a table row with an owner and a priority.
- b10. Given The safety net stage is not done., when A later stage wants to change code., then The skill changes only code whose behavior the testing record lists as pinned. Code that is not listed, or that is listed only as a gap, is not changed until tests pin it.
- b11. Given The safety net stage runs on the starting module., when The skill writes tests., then It finds the change points, adds the least invasive seam needed to test them, and writes characterization tests that assert the current actual output. When it finds a bug, it pins the current behavior, adds a debt ledger row, and asks the user to accept this instead of a silent fix. When full coverage is not possible in time, it adds new code beside the untested code and records the untested code in the register.
- b12. Given The skill made a code change and a test fails., when The skill reacts to the failure., then It undoes only its own last change, which the skill made in this session, and tries again in a smaller step. It never discards uncommitted work that it did not make. If it cannot tell its own change from the user's, it stops and asks.
- b13. Given A change is ready to commit., when The skill prepares the commit., then It shows the proposed commit scope and message and asks the user before each commit. It keeps structure-only changes, behavior changes, new safety-net tests and documentation updates in separate commits.
- b14. Given The readability stage runs on a module., when The skill reviews the module., then It gives a score from 0 to 10 and a priority-ordered list of the top fixes for naming, function size and purpose, argument count, command and query separation, and error handling (broad catches, null returns, errors without context). It asks which fixes to apply now and which to log, which conventions to adopt, and whether the score becomes a CI gate.
- b15. Given The refactoring stage runs., when The skill changes structure., then It names each smell and the named behavior-preserving refactoring for it, applies one refactoring at a time, and runs the tests before and after each one. It records each smell, the refactoring and its status in the smell inventory.
- b16. Given The complexity stage runs., when The skill reviews module shape., then It finds shallow modules that always change together, design decisions that leak across many modules, and code split by execution order instead of by knowledge. It proposes merges into fewer modules with simpler interfaces, warns against merging unrelated concerns, and logs each cluster with its fix.
- b17. Given The architecture boundary stage runs., when The skill maps dependencies., then It lists each place where business logic imports a framework or data access library, proposes business-rule code that owns its interfaces with framework code in outer adapters, and asks how far to go now and which outside vendor to wrap first. It records violations and choices in the architecture record.
- b18. Given The habits stage runs., when The skill reviews the whole codebase., then It flags the same business rule written in more than one place (and ignores code that only looks similar), hacks and untracked to-do notes. It asks the user for a debt budget per iteration and a policy for what is fixed now versus ticketed, and records both.
- b19. Given The production resilience stage runs., when The skill audits outbound calls., then For each outside dependency it checks for connect and read timeouts, a circuit breaker, an isolated resource pool and a retry policy with exponential backoff and jitter. It proposes a deep health check, rate, error and duration metrics, and alerts on user-visible symptoms, plus feature flags and expand-then-contract migrations. It asks for breaker thresholds, pool assignments and alert thresholds.
- b20. Given The load sizing stage runs., when The skill estimates load., then It computes average requests per second as daily active users times actions per user per day divided by 86400, peak as 2 to 5 times the average, and yearly storage as records per day times record size times retention. It names the first bottleneck and orders scaling steps: a larger machine, then a cache with expiry and invalidation, then read replicas, then sharding last. Each step is applied or deferred with the number that triggers it written down.
- b21. Given The data layer stage runs., when The skill reviews data access., then It states the database's actual default isolation level and its anomalies, finds read-then-write paths that two concurrent requests can corrupt, and asks whether each uses a row lock or a serializable transaction. It records the isolation level, the protected paths and any second datastore with its sync method.
- b22. Given Business logic is tangled because the code does not use the domain's language., when The architecture boundary stage is done., then The skill offers the optional domain-language stage. It follows the same rules as a core stage and records bounded contexts and a domain glossary in the architecture record.
- b23. Given Every stage is done, skipped with a reason, or deferred., when The user closes the journey., then The skill checks the exit list against the record files, moves remaining next actions into the debt ledger, and closes the tracker. If the codebase is old and large, it may suggest the sibling skill for debt paydown in old codebases. It suggests no other skill.

## Errors

- When the project has no documentation folder, the skill asks before it creates one.
- When the test command does not run or fails before any change, the skill reports this, records it in the testing record, and does not start any code change until the user decides how to proceed.
- When the user gives no answer to an intake question, the skill records the answer as unknown and marks the stages that depend on it as awaiting evidence.
- When a record file exists but lacks a section that the current stage needs, the skill adds that section and changes nothing else.
- When a stage's exit conditions are not met, the skill leaves the stage in-progress or awaiting-evidence and lists what is missing.
- When the user declines a commit, the skill leaves the change uncommitted and records it as a next action.

## Invariants

- The skill makes no decision without asking the user. Each decision is in the tracker.
- The skill never overwrites content in a record file that another stage or person wrote.
- The skill never restarts a journey whose tracker exists.
- A structural change and a behavior change are never in the same commit.
- The skill never commits without user approval for that commit.
- The skill never discards or reverts changes that it did not make in this session.
- The skill does not install, fetch or require any package or other skill. Each stage's method is part of the skill.
- Record file names are uppercase and live in the project's documentation folder.
- Every stage status is one of: pending, in-progress, awaiting-evidence, done, deferred with a reason, skipped with a reason.
- A skip of any stage is the user's choice. The skill states the risk first and records the reason.

## Test scenarios

- t1. First run with no tracker. Expected: The skill asks all intake questions, proposes stages 1 to 7 active and stages 8 and 9 skipped for low load, recommends keeping stage 7 because real users exist, and creates the tracker only after the user confirms.
- t2. Resume from an existing tracker. Expected: The skill gives a summary of 3 to 5 lines, asks which stage to enter, and does not create a new tracker.
- t3. User insists on skipping the safety net. Expected: The skill explains that later changes cannot be verified, recommends defer, and on a second confirmation marks stage 1 as skipped with the user's reason and notes the missing net in the tracker.
- t4. Bug found while pinning behavior. Expected: The test asserts 0.9, a debt ledger row records the wrong discount, and the skill asks the user to accept pinning instead of fixing now.
- t5. Test fails during a refactor with user edits present. Expected: The skill undoes only the helper extraction, keeps the settings edit, and retries with a smaller step.
- t6. Commit approval. Expected: The skill shows a structure-only commit proposal and waits for approval before it commits.
- t7. Extend an existing record file. Expected: The skill adds the smell inventory section with its rows and leaves the teammate's row unchanged.
- t8. Load sizing arithmetic. Expected: Average about 0.93 requests per second, peak about 1.9 to 4.6, storage about 8.8 gigabytes over 3 years, and a recommendation to defer replicas and sharding.
- t9. Outbound call audit. Expected: A reliability audit row for the shipping-rate service with missing timeout, breaker and retry marked open, and questions to the user for the thresholds.
- t10. No outside skill loading. Expected: The skill states it uses its built-in method and does not attempt to install or load another skill or package.

## Open questions

- Whether the rewrite must keep the exact section headings of each record file for compatibility with records that the original skill wrote, or whether equivalent headings are enough.
- Whether the built-in method for each stage needs more depth than a short paragraph, now that it is the only method and not a fallback.
- Whether the closing suggestion of the sibling debt paydown skill is wanted when both skills install together.
