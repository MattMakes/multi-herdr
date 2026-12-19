# Resumable guided journey to fix a marketing site that does not convert

Spec `spec-site-conversion-journey` for the skill `improve-website`.

An agent skill that leads a user through eight ordered stages to turn an existing public site with weak results into a ranked list of fixes. Research about real visitors comes first and every later stage must trace its fixes to that research. The agent asks the user to choose at each decision, records the choices, and keeps its state in a set of markdown documents inside the project so that a later session continues where the last one stopped. Large changes are logged as experiments with a success metric chosen before the test runs.

## Purpose

Diagnose why visitors of a live site leave without acting, then plan usability, layout, type, message, speed, memorability and error-prevention fixes, each backed by evidence and each written down as a testable change.

## Triggers

- The user says a landing page or home page gets traffic but few sign-ups or sales.
- The user asks why visitors bounce or drop out of a page.
- The user wants a clarity or usability review of a public marketing site.
- The user reports that a past redesign did not improve results.
- The user returns to a project that already holds the journey tracker document and wants to continue.

## Outputs

- A tracker document that lists the eight stages, the state of each, a log of decisions with reasons, and open follow-up tasks.
- Additions to a site document: objection counters and a table of audit issues with severity, fix and state.
- Additions to a design document: usability issues, spacing and color tokens, component choices, type settings.
- Additions to a positioning document: the story framework, a one-sentence pitch, key messages per page area with memorability scores.
- Additions to a metrics document: the funnel, the main metric, and speed baselines with targets.
- Additions to an experiments document: a backlog of ideas scored for impact, confidence and ease, and full test cards for the strongest ideas.

## Capabilities

- reads: Markdown documents in the docs folder of the user's project, Assets the user pastes into the chat, such as page copy, style sheets and analytics captures
- writes: Markdown documents in the docs folder of the user's project, only after user approval

## Replaced or removed

- R-1 (SUP-02#3): replace. The agent runs each stage with the method text that ships inside this skill. It does not load another skill by name and does not offer to install anything from an outside source. It tells the user which built-in method it uses for the stage.

## Public contract

- file-format `journey tracker`: A markdown file in the project docs folder, owned by this journey only and named after the journey: context from intake, a stage table with state and date, a decision log with date, stage, choice and reason, and a follow-up checkbox list.
- file-format `docs/WEBSITE.md`: Shared markdown site document. This skill extends only its objection-counter table and its audit-issue table.
- file-format `docs/DESIGN.md`: Shared markdown design document. This skill extends the usability issues, tokens, components and type sections.
- file-format `docs/POSITIONING.md`: Shared markdown positioning document. This skill extends the story frame, the pitch and the key message sections.
- file-format `docs/METRICS.md`: Shared markdown metrics document. This skill extends the funnel, the main metric and the speed baseline sections.
- file-format `docs/EXPERIMENTS.md`: Shared markdown experiments document with a scored idea backlog table and a list of full test cards.
- constant `stage states`: The tracker uses six states for a stage: pending, in-progress, awaiting-evidence, done, deferred with a reason, skipped with a reason.

## Behaviors

- b1. Given The project already holds the journey tracker document., when The skill starts., then The agent reads the tracker and every document the journey writes, sums up the current state in 3 to 5 lines, and asks the user which stage to open. It never starts the journey again from the beginning.
- b2. Given The project has no tracker document., when The skill starts., then The agent asks the intake questions (b3), then creates the tracker with all eight stages in the pending state, and asks the user to confirm the stage plan before work begins.
- b3. Given A first run is in intake., when The agent gathers context., then The agent asks about: the page or flow in scope and the single action it must drive; the problem as the user sees it plus any numbers they hold; whether real visitor feedback exists or can be gathered; rough weekly visits; the most frequent complaint; any existing brand or positioning notes; and whether the user can share live assets such as URLs, copy, style sheets or analytics captures.
- b4. Given Intake answers show a stage is already in good shape., when The agent proposes the plan., then The agent may propose to skip the type stage when body text already meets the size, line length and line spacing targets; the speed stage when the public page-speed scores already pass; and the message or memorability stage when the copy is already proven. It never proposes to skip the research stage.
- b5. Given The user picks a stage to work on., when The stage begins., then The agent states what the stage does, which choice it will force, which documents it changes and the rough effort. It offers three paths: go ahead, skip, or postpone. A gate stage may be postponed but never skipped. On go ahead, the tracker marks the stage as in progress.
- b6. Given A stage is in progress., when The agent runs the stage., then The agent applies the stage method described in this skill itself, in its own session (see R-1). It tells the user that it runs the built-in method.
- b7. Given A stage has open choices for the user., when The agent reaches each choice., then The agent puts the choice to the user with concrete options and its own recommendation, waits for an answer, and logs the answer with a date and reason in the tracker decision log. It does not make a choice on its own.
- b8. Given A stage has produced draft content for the documents., when The stage ends., then The agent shows the draft to the user and writes nothing until the user approves. After approval it writes or extends the documents, sets the stage to done in the tracker, and updates the decision log and the follow-up task list.
- b9. Given A target document must change., when The agent writes to it., then The agent reads the file first. If the file does not exist, it creates it with the full set of section headings from its own skeleton and fills only the sections the stage owns. If it exists, it adds or updates only the sections the stage owns and keeps all other content as it was. Each recommendation becomes a checkbox item or a table row with an owner and a priority.
- b10. Given Any stage after the research stage proposes a visual or copy change., when The agent records the change., then The change must point to a finding from the research stage, or the agent sends it back to research. Each change goes into the experiment backlog with a success metric fixed in advance. A large change with no planned test stays in the backlog.
- b11. Given Stage 1, the research stage, is open. It is the gate stage., when The agent runs it., then The agent maps the visitor funnel, finds busy steps that underperform and steps that are missing, fixes one target action per page, lists visitor objections about trust, price, fit, timing and effort in the visitors' own words with a counter for each, and ranks fix ideas by impact, confidence and ease. Choices for the user: the one action per page and which extra calls to action to remove; whether to attack the costliest weak step or a missing step first; and, at low traffic, whether to accept qualitative and heuristic evidence. Only when this stage is done do stages 2 to 8 open.
- b12. Given Stage 2, usability review, is open., when The agent runs it., then The agent reviews the pages against the ten Nielsen usability heuristics and rates each issue from 0 to 4 by how often it happens, how much it hurts and whether it persists. It checks that inner pages tell a visitor which site and page they are on, where they can go and how to search. It cuts needless words and flags unlabeled icon menus. Choice for the user: which severity 3 and 4 issues to fix now. Fix order follows severity, not ease.
- b13. Given Stage 3, visual hierarchy, is open., when The agent runs it., then The agent first checks the layout without color, using size, weight and contrast to set one clear focal point. It applies a fixed spacing scale where space between groups is larger than space inside a group, keeps text blocks to roughly 45 to 75 characters wide, and adds color last with several shades per hue and slightly tinted grays. Choices for the user: work inside the current design system or add new tokens, and confirm that color waits until the gray layout works.
- b14. Given Stage 4, readable type, is open., when The agent runs it., then The agent targets body text of at least 16 px (18 px on long-read pages), line length near 66 characters within a 45 to 75 range, line spacing of 1.5 to 1.7 for body and 1.1 to 1.25 for headings, a modular size scale, and a font loading plan that swaps fonts, preloads one, subsets them and stays under 200 KB. Choices for the user: keep or change the typeface pairing, and confirm the font size budget that stage 6 will check.
- b15. Given Stage 5, message, is open., when The agent runs it., then The agent builds a seven-part story frame in which the customer is the hero and the brand is the guide: what the customer wants, the problem on its external, internal and philosophical levels, a guide who shows both that it understands the pain and that it has the skill to help, 3 or 4 safe steps for the customer to follow, one direct and one transitional call to action, and what is at stake on failure and success. It drafts one-sentence pitches that name who is helped, their struggle and the result. Choices for the user: which pitch a listener can repeat after one hearing, and which internal problem the copy must name.
- b16. Given Stage 6, speed, is open., when The agent runs it., then The agent treats round trips as the main cost and targets the public page-speed scores: largest paint under 2.5 s, interaction delay under 200 ms, layout shift under 0.1, first byte under 800 ms. It looks for the largest visible element to preload, space to reserve for media, scripts to defer, critical styles to inline, long cache rules for fixed assets, and old HTTP/1.1 workarounds that hurt on HTTP/2. Choices for the user: whether to fix the largest-paint problem first when the page barely renders, and which fixes ship directly versus need a test.
- b17. Given Stage 7, memorability, is open., when The agent runs it., then The agent scores each key message on six qualities. A message is easy to grasp in one core idea. It breaks an expectation so that it gets noticed. It uses details a reader can picture. It gives a reason to believe it. It makes the reader feel something. It is carried by a short narrative. The agent then rewrites abstract claims as specific concrete details, names the one idea a visitor must remember, and turns statistics into human-scale comparisons with exact rather than round numbers. Choices for the user: the single core message, and which abstract claims become which concrete details.
- b18. Given Stage 8, error prevention, is open., when The agent runs it., then On the flows that lead to conversion, such as sign-up, checkout and account setup, the agent checks that controls show clearly what they do, that input limits make wrong entries impossible, that feedback comes within about 0.1 s, that risky actions sit apart and can be undone, and that error text says what failed and how to fix it without blame. Choices for the user: where an input limit replaces an error message, and where undo replaces a confirmation dialog.
- b19. Given A condition for an optional stage becomes true during the journey., when The agent notices it., then The agent offers the optional stage at that point and runs it under the same rules as a core stage. The optional stages are: ethical persuasion assets such as social proof and real scarcity at objection points; small interaction feedback when the page feels unresponsive; a signature design moment when a redesign calls for one; and a strict end-to-end review before a relaunch.
- b20. Given Every stage is done or skipped with a reason., when The agent closes the journey., then The agent checks that each fix is a table row with owner and priority, that each high-scoring change is a designed split test with a metric fixed in advance, and that each key page has one clear action. It then designs the bold tests: sample size set before the start, a run of one full business cycle, 95% confidence required, no early look at results. It moves them from the backlog to the test cards, closes the tracker and carries open tasks into the documents.
- b21. Given The journey is complete or the user's real problem is outside this skill., when The agent suggests a next step., then The agent tells the user in plain words what kind of work fits next: getting more qualified traffic once the site converts, fixing friction inside a product app, fixing one single leaking flow, or building a site when none exists. It does not load or run any other skill to do it (see R-1).

## Errors

- When the user has no visitor feedback at all, the agent asks whether the user can collect some. Without it, the agent marks the objection list as based on assumptions and keeps the research stage open in a state that waits for evidence.
- When the user asks to skip the research stage, the agent refuses and offers to postpone it, and it keeps stages 2 to 8 locked.
- When a proposed fix has no link to a research finding, the agent does not record it as ready and routes it back to research.
- When the user declines the draft at the end of a stage, the agent writes nothing and asks what to change.
- When weekly traffic is too low for a split test to reach significance, the agent says so and leans on qualitative and heuristic evidence after the user agrees.

## Invariants

- The agent writes to the project documents only after the user approves the shown draft.
- The agent never removes or rewrites sections of a document that its current stage does not own.
- A tracker that exists is always resumed, never replaced.
- Each user choice is logged with a date and a reason.
- Stage order is fixed: research, usability, hierarchy, type, message, speed, memorability, error prevention.
- The skill runs entirely in the agent's own session. It installs nothing, runs no package manager and loads no other skill.
- The document skeletons are written fresh by this skill and are not copies of any outside template.

## Test scenarios

- t1. First run in a project with no tracker. Expected: The agent asks the intake questions, then shows a tracker draft with eight pending stages and asks the user to confirm before it writes the file.
- t2. Resume with an existing tracker. Expected: The agent sums up the state in 3 to 5 lines and asks which stage to open. It does not run intake again.
- t3. User asks to skip the gate stage. Expected: The agent declines the skip, offers to postpone research, and states that the layout stage stays locked until research is done.
- t4. Skip proposal for type stage. Expected: The agent proposes to skip the type stage with a reason and records the skip only after the user agrees.
- t5. Extending an existing design document. Expected: The agent adds its usability issue rows and leaves the brand color section exactly as it was.
- t6. Low traffic case. Expected: The agent says split tests cannot reach significance at this level and asks the user to accept qualitative and heuristic evidence.
- t7. Close of the journey. Expected: The agent designs a split test card for each of the 3 ideas with a fixed sample size and a 95% confidence rule, moves them to the test cards, and closes the tracker.

## Open questions

- The exact section headings of the shared documents are a contract with sibling skills that this source does not ship. The rewrite authors its own headings, so other skills may not find the same section names.
- The source does not say how the agent should act when two journeys write the same shared document at once.
- The source does not define the exact skeleton for the positioning and metrics documents. It only names the sections that stages extend.
