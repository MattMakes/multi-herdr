# Guided journey that takes a new application idea to a first shipped version

Spec `spec-guided-new-app-journey` for the skill `create-app`.

An interactive, multi-session coaching flow. It moves an operator through ten ordered stages, from testing the most dangerous product belief to keeping module complexity low. At each stage the agent explains the stage, asks the operator to choose, drafts a planning document section for approval, and records every choice in a progress file inside the project. The flow can stop at any point and pick up later from that progress file. Every stage carries its own built-in method notes, so the flow needs no other skill.

## Purpose

Help one person or a small team turn an untested application idea into a validated, well-structured first release, while recording each decision in planning documents under the project's docs folder so that the work can continue across sessions.

## Triggers

- The operator explicitly asks for a guided, stage-by-stage process to start a brand-new application from an idea.
- The operator asks to continue an earlier guided new-application journey, and the progress file for that journey exists in the project.

## Outputs

- A progress file in the docs folder: intake answers, one status per stage, a table of decisions with dates and reasons, and a checklist of next actions.
- A product document: vision, scope of the minimum first release, and a roadmap of outcomes.
- An experiments document: experiment cards with a hypothesis, a metric, a threshold fixed in advance, a decision rule and a verdict, plus a backlog of experiment ideas.
- A design document: overall direction, component decisions, and usability review findings.
- An architecture document: system context, layer and dependency direction, domain contexts, a vocabulary table, storage choices, and a dated decision log.
- A testing document: test strategy, a map of which modules have protecting tests, and the checks that must pass before a merge.
- A technical-debt document: a debt budget and policy, adopted conventions, and an inventory of design smells.
- A strategy document: an explicit list of things the team will not build.

## Capabilities

- reads: the docs folder of the current project
- writes: the docs folder of the current project, only after operator approval

## Replaced or removed

- R-1 (SUP-02#1): replace. Each stage runs only from the method notes built into this skill. The skill never suggests or runs a package install command and never loads another skill by name. The agent tells the operator that it works from the built-in notes.

## Public contract

- file-format `docs/JOURNEY-PLAN.md`: The journey progress file. It holds intake context, a stage status table, a dated decisions table, and a next-actions checklist.
- file-format `docs/PRODUCT.md`: Product document: vision, first-release scope, outcome roadmap.
- file-format `docs/EXPERIMENTS.md`: Experiment cards and an experiment idea backlog scored by impact, confidence and ease.
- file-format `docs/DESIGN.md`: Design direction, component decisions and usability findings.
- file-format `docs/ARCHITECTURE.md`: Architecture context, layers, domain contexts, vocabulary, storage choices and a decision log.
- file-format `docs/TESTING.md`: Test strategy, protected-module map and merge checks.
- file-format `docs/TECH-DEBT.md`: Debt budget, adopted conventions and design smell inventory.
- file-format `docs/STRATEGY.md`: Strategy document that holds the not-doing list.
- file-format `docs/CUSTOMER.md`: Customer document that optional stages create or extend.
- constant `pending`: Stage status: the stage has not started.
- constant `in-progress`: Stage status: the operator chose to go ahead and work is under way.
- constant `awaiting-evidence`: Stage status: the agent waits for the human to return with notes from real people.
- constant `done`: Stage status: documents are written and approved.
- constant `deferred`: Stage status: postponed. It is always followed by a colon and the reason.
- constant `skipped`: Stage status: not run. It is always followed by a colon and the reason. Gate stages cannot take it.

## Behaviors

- b1. Given the skill has just been invoked in a project, when it begins its first step, then it looks for the progress file and reads each planning document that already exists, as the opening step of this skill only. It claims no priority over other instructions in the session.
- b2. Given the progress file exists, when the opening step finishes, then the agent gives a 3 to 5 line recap of where the journey stands, asks the operator which stage to enter next, and waits. It never starts the journey over when a progress file exists.
- b3. Given no progress file exists, when the opening step finishes, then the agent runs an intake interview of 7 questions: the idea in one sentence and its most dangerous belief; whether real behavior already supports the idea or it is still a guess; the project stage (weekend experiment, funded build, or forming team); whether a native Apple mobile client will ship; whether the operator already has customers to speak with; expected daily active users and actions per user per day for the first months; and whether one person or a team builds it, with the owner of release rhythm.
- b4. Given the intake answers are known, when the agent proposes a stage plan, then it applies these skip rules: skip the prototype-test stage when the core flow is trivial or already tested; skip the Apple mobile stage unless a native Apple mobile client ships; write down the load estimate in every case, and leave out the capacity stage only when that load is plainly small; a weekend experiment may merge stages 3 to 6 into one pass, but the inward dependency rule is never dropped. It then creates the progress file with a status on every stage and asks the operator to confirm the plan.
- b5. Given the operator picks a stage, when the agent enters it, then it states what the stage does, which decision it forces, which document it produces and the rough effort, then offers three choices: go ahead, skip, or postpone. Stages flagged as gates may be postponed but never skipped. On go ahead, the stage status becomes in progress.
- b6. Given a stage is running, when the agent does the stage work, then it follows the built-in method notes for that stage (see b11 to b20) and tells the operator that it is working from those built-in notes. It does not load, fetch or install any other skill or package to run a stage.
- b7. Given a stage has listed choices that the operator must make, when the agent reaches each choice, then it puts the question to the operator with concrete options and states which option it recommends, then writes the answer into the decisions table of the progress file. A choice that the agent makes without asking counts as a defect.
- b8. Given the stage work is complete, when the agent is about to write documents, then it shows the drafted document content and waits for approval. After approval it writes or extends the documents, then updates the stage status, the decisions table and the next-actions list in the progress file.
- b9. Given a planning document is about to be written, when the target file may or may not exist, then the agent reads the file first. If the file is missing it creates it with the full set of section headings for that document and fills only the sections its stage owns. If the file exists it adds or updates only its own sections and keeps every other section as it was. Every recommendation becomes either a checkbox line or a table row that names an owner and a priority. Document file names are upper case inside the docs folder.
- b10. Given a stage needs input from real customers or test users, when the agent has prepared the material, then the agent writes interview guides or test scripts and later scores the notes, but only the human talks to people. The agent records the approved script in the experiments document, sets the stage status to waiting for evidence, and stops until the operator returns with notes.
- b11. Given stage 1, assumption test, is running, when the agent applies its method, then it works backward from what must be learned: it ranks risky beliefs by how fatal each is if wrong (not by ease of testing), picks the smallest experiment that could prove the worst one false, and fixes a success threshold before the experiment runs. Evidence must be behavior such as deposits or active use, never stated opinion. The operator picks the belief, the experiment style (demand probe, hand-delivered service, or manual work hidden behind an automated-looking front) and the go or pivot threshold. Output: the product document vision and first-release scope, plus a first experiment card and a backlog in the experiments document.
- b12. Given stage 2, core-flow prototype test, is running, when the agent applies its method, then it plans a five-day workshop: map the problem, sketch, choose, build a realistic non-working facade, then watch five real users attempt the core task without help. It drafts the interview script and a per-person note grid that marks success, failure or partial. After the operator returns, the operator decides whether the flow stands, needs reshaping, or sends the work back to stage 1. Output: the design direction section and a sprint card with its verdict.
- b13. Given stage 3, dependency boundaries, is running, when the agent applies its method, then it lays out layers so that source dependencies point inward toward business rules, which import no framework or database library. Use cases declare the storage interfaces they need and outer code implements them. The test is whether business rules run with no database, server or framework. The operator chooses where the real points of change are and whether a small app uses fewer layers. Output: system context and a layer map with a table of rule violations.
- b14. Given stage 4, domain model, is running, when the agent applies its method, then it builds a shared business vocabulary that names code after domain ideas, splits the model into contexts where one word may mean different things, and keeps consistency clusters small with one root that guards the rules. The operator separates the core differentiating area from generic areas to buy or reuse. Output: a context map section and a vocabulary table with columns for term, meaning and name in code.
- b15. Given stage 5, readable code and tests, is running, when the agent applies its method, then it reviews the core module for short single-purpose functions, clear names, no boolean mode parameters, and separation of commands from queries, and it writes unit tests named after the behavior they check. Each test runs quickly, does not depend on other tests, gives the same result every run, and decides pass or fail by itself. The operator sets the quality bar for a commit and the first cases to cover. Output: a test strategy and a map of protected modules and gaps.
- b16. Given stage 6, lasting habits, is running, when the agent applies its method, then it designs one thin real slice through every layer, kept as production code, to expose integration problems early. It puts each third-party service behind an interface owned by the project, applies the no-duplication rule only to duplicated knowledge, and fixes or tickets every small hack at once. The operator picks the slice, the hack policy and which services get an interface now. Output: merge checks in the testing document plus a debt policy and conventions in the technical-debt document.
- b17. Given stage 7, capacity estimate, is running, when the agent applies its method, then it computes average requests per second as daily active users times actions per user per day divided by 86400, assumes a peak of 2 to 5 times that average, and computes storage as records per day times record size times retention. It lists the scaling techniques the project does not need yet, in the usual order of adoption: bigger machine, read copies, cache, partitioning. A cache or queue is added only when a number justifies it. Output: storage choices and decision log rows, one per deferred technique.
- b18. Given stage 8, native Apple mobile feel, is running, which happens only when a native Apple mobile client ships, when the agent applies its method, then it reviews key screens for safe-area handling, touch targets of at least 44 by 44 points, system colors that adapt to dark appearance, system text sizes, platform navigation patterns instead of a side drawer menu, and an accessibility label on every control. The operator picks the screens in scope and approves any platform deviation. Output: a component decisions table and usability findings rated 0 to 4.
- b19. Given stage 9, fixed-time release rhythm, is running, when the agent applies its method, then it shapes the next feature into a short pitch (problem, time budget, rough flow sketch, known risks, explicit exclusions), fixes the time and cuts scope to fit, stops unfinished work at the deadline, and turns user preferences into sensible defaults. The operator sets the time budget and the cuts. Output: an outcome roadmap in the product document and a not-doing list in the strategy document.
- b20. Given stage 10, complexity review, is running, when the agent applies its method, then it rates modules by how much they do relative to how complex their interface is, flags thin wrapper classes, methods that only forward calls, and knowledge that leaks across boundaries, and suggests merges. It recommends about 10 to 20 percent of extra effort on design. The operator picks the merges. Output: a design smell inventory in the technical-debt document and decision log rows.
- b21. Given a condition for an optional stage becomes true during the journey, when the agent notices it, then it offers to insert that optional stage at that point and runs it under the same rules as a core stage, using its own built-in notes. The optional stages are: defining the job the product does for its user (when that job is unclear), interview technique that avoids leading questions (when beliefs need customer talks), hypothesis-led interface work (when the team prefers that to heavy specs), a usability heuristic pass (on the first usable build), habit-loop analysis (when the product depends on repeat use), everyday-object usability (when test users get confused), weekly ongoing discovery (after launch), and product vision for a forming team.
- b22. Given all stages are finished or skipped, when the agent closes the journey, then it checks four exit conditions: a validated first-release scope and an experiment with a recorded verdict; an architecture that passes the dependency rule and names its core domain, contexts and capacity estimate; core use case tests that need no infrastructure plus a working end-to-end slice; and a not-doing list and shaped next feature when shipping continues. It marks every stage done or skipped with a reason and moves open next actions into the relevant documents. If the idea turns out to be unvalidated as a business, or the architecture outgrows this plan, it tells the operator so in plain words.

## Errors

- The operator declines to confirm the stage plan: the agent does not create stage documents and keeps the progress file in its intake state.
- The operator tries to skip a stage that is flagged as a gate: the agent refuses the skip and offers to postpone it with a reason.
- The operator rejects a drafted document section: the agent writes nothing, revises the draft, and asks again.
- A stage waits for evidence and the operator returns without notes: the stage stays in the waiting state and the agent asks for the notes.
- The intake answers say paying customers already use an existing product: the agent tells the operator that this journey targets new applications and asks whether to continue.
- The progress file exists but cannot be parsed: the agent reports which part is unreadable and asks the operator before it rewrites anything.

## Invariants

- The agent never writes or changes a planning document without operator approval of the drafted content.
- The agent never overwrites or deletes a document section that another stage owns.
- Every decision taken during a stage appears as a row in the decisions table of the progress file.
- Every stage in the progress file always carries exactly one status.
- The agent never contacts customers or test users. Only the human does.
- The skill never installs packages, fetches remote content or loads other skills.
- Recommendations always appear as a checkbox line or a table row with an owner and a priority.
- The Apple mobile stage runs only when the intake says a native Apple mobile client ships.

## Test scenarios

- t1. First run on a project with an empty docs folder Expected: The agent asks the 7 intake questions, proposes a stage plan with statuses, and creates the progress file only after the operator confirms.
- t2. Resume an earlier journey Expected: The agent gives a 3 to 5 line recap, asks which stage to enter, and does not rerun the intake.
- t3. Capacity arithmetic Expected: Average load is 1 request per second, peak load is 2 to 5 requests per second, storage is about 63 GB per year, and the decision log lists a bigger machine, read copies, a cache and partitioning as not needed yet, one row each.
- t4. No native Apple mobile client Expected: The progress file marks the Apple mobile stage skipped with the reason 'no native Apple mobile client', and the agent never enters it.
- t5. Extend an existing document Expected: The agent adds the context map and vocabulary sections and leaves the layer map text unchanged.
- t6. Human-only evidence step Expected: The agent saves the approved interview script in the experiments document, sets the stage to waiting for evidence, and ends its turn without simulating test users.
- t7. Gate stage skip attempt Expected: The agent refuses the skip, explains that the stage is a gate, and offers to postpone it with a recorded reason.

## Open questions

- Which stages count as gates that can be postponed but never skipped is not stated stage by stage. Stage 1 is a gate for unvalidated high-stakes ideas. The others are unclear.
- Whether the exact section heading text inside each document must match an earlier version of this journey for compatibility is unknown. This spec describes the sections by meaning only.
- The progress file name in this spec is new. Whether it must match the file name that an earlier version of this journey used, so that old journeys can resume, is unknown.
- The full section list for the customer, strategy and technical-debt documents is not defined beyond the sections that stages name.
