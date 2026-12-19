# Guided, resumable experience-improvement journey for a working app

Spec `spec-product-experience-journey` for the skill `improve-app`.

An interactive, multi-session guide that takes an app which already runs and has users, and walks its owner through nine ordered improvement stages: first the customer's underlying goal, then usability friction, error-prone design, visual clarity, interaction feedback, in-product wording, honest upgrade persuasion, perceived speed, and last a harsh whole-product critique. Each stage asks the owner to choose at its decision points, shows a draft before it saves anything, and records results in a small set of markdown documents inside the project's documentation folder so that a later session continues where the last one stopped. Every stage runs from a method summary built into the skill.

## Purpose

Raise the quality of the user experience of an already-shipped application (not its code) through an ordered, owner-approved sequence of audits and fixes, with all state kept in project documents.

## Triggers

- The owner says the app works but feels clunky or rough to use.
- The owner wants to reduce friction or confusion in existing screens and flows.
- The owner wants clearer copy inside the product (onboarding, empty states, errors, buttons).
- The owner wants upgrade or paywall prompts reviewed for honest persuasion.
- A plan document from an earlier session of this journey exists and the owner asks to continue.

## Outputs

- A journey plan document holding stage statuses, a decision log and a to-do list.
- New or extended sections in the project's customer, design, positioning, experiments and product documents.
- Short chat summaries of journey state, stage announcements, questions with options and a recommendation, and drafts for approval.

## Capabilities

- reads: Markdown files in the project's documentation folder.
- writes: Markdown files in the project's documentation folder, only after owner approval.

## Replaced or removed

- R-1 (SUP-02#1): replace. Each stage runs from the method summary built into the skill. The skill tells the owner it is using its built-in method. It never names a remote package source, never offers an install command, and never loads another skill to run a stage. Optional stages follow the same rule.

## Public contract

- file-format `docs/APP-EXPERIENCE-JOURNEY.md`: Journey plan owned by this skill alone (no other journey reads it, so the rewrite may choose this name): context from intake, a table with one row per stage (number, method, status, target documents, date), a decision log table (date, stage, decision, reason), and a checkbox list of next steps.
- constant `pending`: Stage status: not started yet.
- constant `in-progress`: Stage status: the owner chose to proceed and work is under way.
- constant `awaiting-evidence`: Stage status: paused until the owner supplies data.
- constant `done`: Stage status: results approved and saved.
- constant `deferred: <reason>`: Stage status: postponed, with the stated reason.
- constant `skipped: <reason>`: Stage status: not run, with the stated reason. Not allowed for stage 1.
- file-format `docs/CUSTOMER.md`: Shared customer document. Stage 1 writes its goal statement, goal dimensions and alternatives sections.
- config-key `## Job Statement`: Customer document heading for the one-sentence goal that leaves out the product name.
- config-key `## Job Dimensions`: Customer document heading for practical, emotional and social sides, each with a shortfall note.
- config-key `## Competing Alternatives`: Customer document heading for a table of each alternative, why people pick it, and where it falls short.
- file-format `docs/DESIGN.md`: Shared design document. Stages 2, 3, 4, 5, 8 and 9 add to it.
- config-key `## UX Audit Findings`: Design document table: issue, heuristic or source, severity from 0 to 4, fix, status.
- config-key `## Tokens`: Design document heading for spacing steps, color shades and shadow values.
- config-key `## Components`: Design document table: component, decision, status.
- config-key `## Microinteraction Inventory`: Design document table: interaction, its four-part audit, fix, status.
- file-format `docs/EXPERIMENTS.md`: Shared experiments document. Every stage from 2 on adds fixes to its backlog.
- config-key `## Experiment Backlog`: Experiments document table: idea, impact/confidence/ease score, status.
- file-format `docs/POSITIONING.md`: Shared positioning document. Stages 6 and 7 add rows to its messages table.
- config-key `## Key Messages`: Positioning document table: surface (the in-product screen), message, status.
- file-format `docs/PRODUCT.md`: Shared product document. Stage 9 and some optional stages add to it.
- config-key `## Outcome Roadmap`: Product document table: outcome or problem, goal served, priority, status.

## Behaviors

- b1. Given A session starts and the project documentation folder may already hold a journey plan., when The skill begins., then It first reads the plan and every document the journey touches. If a plan exists, it gives a status recap of 3 to 5 lines and asks the owner which stage to enter. It never starts a fresh journey over an existing plan.
- b2. Given No journey plan exists yet., when The skill begins., then It asks seven intake questions: what the app is and the goal its users bring to it in their own words; where it feels worst; what evidence exists (recordings, tickets, reviews, funnel data, analytics); which platforms it runs on; which screens sell or upsell and whether their urgency and popularity claims are true now; which flow loses the most users or causes the most tickets; and whether customer, design or positioning documents already exist.
- b3. Given Intake answers are in hand., when The skill proposes the plan., then It suggests which stages to skip: perceived speed when there is no browser surface and native speed is fine; persuasion when there are no upsell screens; visual clarity when the interface already reads well without color on a consistent spacing scale; wording when copy is already plain and concrete. It never offers to skip stage 1. It writes the plan with one status per stage and asks the owner to confirm it.
- b4. Given The owner is about to enter a stage., when The skill announces that stage., then It states what the stage does, the choice it forces, the document it will change, and a rough effort size, then offers proceed, skip or defer. Stage 1 may be deferred but not skipped. On proceed, the stage status becomes in progress.
- b5. Given A stage is in progress., when The skill does the stage work., then It applies the method summary built into the skill for that stage and tells the owner that it is working from that built-in method. It does not load, fetch or install any outside skill or package.
- b6. Given A stage reaches one of its listed decision points., when A choice is needed., then The skill puts the question to the owner with concrete options and states which option it recommends and why. It writes the owner's answer, with date, stage and reason, into the plan's decision log. It does not decide on the owner's behalf.
- b7. Given A stage's work is complete., when The skill is ready to save results., then It shows the draft document content and waits for approval. After approval it creates or extends the target documents and updates the plan: stage status set to done, new decisions logged, follow-up actions listed.
- b8. Given A target document already exists., when The skill writes to it., then It reads the file first, then adds or updates only the sections its stage owns and keeps all other sections unchanged. A missing document is created with the full set of section headings that the skill defines for it, then only the stage's sections are filled.
- b9. Given Any stage produces a recommendation., when The recommendation is recorded., then It becomes a checkbox item or a table row that has an owner and a priority.
- b10. Given Stage 1 (customer goal) is active., when The skill runs it., then It helps write a goal statement of the form: in a given situation, a user wants some motivation, to reach some outcome, without naming the product. It covers the practical, emotional and social sides of that goal and notes where the app falls short on each. It separates the first-time choice to adopt from the repeat choice to keep using, and lists alternatives, including doing nothing and makeshift workarounds. Questions: does the statement avoid the product name, which side is weakest, and is the failure at adoption or in daily use. Stages 2 to 9 stay locked until stage 1 is done.
- b11. Given Stage 2 (usability friction) is active., when The skill runs it., then It runs a heuristic review of the leakiest flow against the well-known ten usability heuristics of Jakob Nielsen. Each issue gets a severity from 0 to 4 and is ranked by severity multiplied by how often users meet it. It checks whether each key screen tells the user what app and screen this is, what they can do, where they are and how to search. It cuts word counts sharply and rewrites form labels and error text to say what failed, why, and how to fix it. Question: which severity 3 and 4 issues are fixed now and which wait, ranked by impact rather than ease. Findings go to the design document audit table and each fix goes to the experiment backlog with an impact, confidence and ease score.
- b12. Given Stage 3 (error-proof design) is active., when The skill runs it., then It treats each user error as a design failure. On onboarding, the main action and destructive actions it looks for weak cues about what is possible, places where a constraint can make the error impossible (for example a picker in place of free text, or a disabled submit until input is valid), missing or slow feedback (target under 0.1 s), and visible system state. It separates slips from wrong intentions, prefers undo over confirmation dialogs, and rewrites errors so they explain and never blame. Question: where a constraint replaces an error message, and where undo replaces a confirmation. Results go to the same audit table and backlog.
- b13. Given Stage 4 (visual clarity) is active., when The skill runs it., then It first sets hierarchy without color, using size, weight and contrast, and uses all three together only on the single most important element. It applies a fixed spacing scale (for example 4, 8, 16, 24, 32, 48, 64 px) with wider gaps between groups than inside them, keeps text lines near 45 to 75 characters and forms near 300 to 500 px wide, and adds color last as 5 to 9 shades per hue with slightly tinted grays in place of pure black. Question: keep the current design system or add new tokens, and confirm that color waits for a working grayscale layout. Results go to the design document token and component sections and to the backlog.
- b14. Given Stage 5 (interaction feedback) is active., when The skill runs it., then It picks the interactions people use most often, for example storing a record, switching a setting on or off, or removing an item. For each it audits four parts: what starts the interaction, its rules, its feedback, and its repeat and mode behavior. Direct actions must respond within 100 ms, preferably on the touched element itself. It maps every state a view can be in: nothing yet, data still arriving, some data, all data, a failure, and unavailable for input. It sizes feedback to how important the event is. Questions: which interactions come first, and which single moment deserves special craft, kept only if the product would feel clearly worse without it. Results go to the design document interaction inventory and the backlog.
- b15. Given Stage 6 (in-product wording) is active., when The skill runs it., then It scores onboarding text, empty states, error strings, calls to action and tooltips against the six qualities of the Heath brothers' sticky-ideas model. Each piece of text is checked for a single clear core, for a surprise that holds attention, for tangible detail, for believability, for a feeling it creates, and for whether it tells a small story. The skill then replaces abstract phrases with specific numbers or facts, removes jargon that insiders no longer notice, and names the one point each screen must get across. Question: which abstract phrases become which specifics, and what each screen must convey. Results go to the positioning document messages table by screen, and copy tests go to the backlog.
- b16. Given Stage 7 (honest persuasion) is active., when The skill runs it., then On paywalls, upgrade prompts, trial reminders, badges and social proof it chooses, for each decision point, among Cialdini's seven persuasion principles. Those are: giving first so users want to return the favor; building on a small earlier yes; showing what similar people do; citing real expertise; being likeable; limited supply, only when real; and shared identity. It then writes honest copy, and checks that the user can reverse the decision. Any invented proof, false urgency or hidden cost disqualifies a tactic. Questions: which principle leads at each screen, and whether each urgency or popularity claim is true today; a false claim is cut or made true before release. Results go to the positioning document messages table, and each change is queued in the backlog with the metric it should move.
- b17. Given Stage 8 (perceived speed) is active., when The skill runs it., then It treats round-trip latency as the main cost and targets the public Core Web Vitals field thresholds: Interaction to Next Paint below 200 ms, Largest Contentful Paint below 2.5 s, Cumulative Layout Shift below 0.1. Typical fixes are splitting long tasks, deferring non-critical script, preloading or raising priority of the hero element, and reserving space with fixed dimensions. Where latency remains it hides it with placeholder skeletons and optimistic updates. Question: what to measure first, and confirmation of the targets. Baselines and fixes go to the design document audit table as performance rows ordered by impact, and to the backlog.
- b18. Given Stage 9 (final critique) is active, after stages 1 to 8., when The skill runs it., then It walks the whole product as a brand-new user, names the single thing the product must do, counts the steps until the user gets value, and gives a yes-or-no verdict on whether the experience is excellent, with a ranked list of features to remove and a ranked list of fixes. It also holds less visible surfaces (empty states, error text, not-found pages, billing, cancellation, receipt emails) to the same standard as the main screen. Questions: which removals the owner accepts, and which of the hidden-surface fixes ship now. Results go to the product document roadmap table as prioritized rows, with hidden-surface fixes added to the design audit table and shippable fixes queued in the backlog.
- b19. Given An optional condition becomes true during the journey., when The skill reaches the first point where it applies., then It offers an extra stage under the same rules, run from a built-in method summary: native iOS interface guidance when the app ships on iOS; a cheap lean experiment before a costly build; a habit of weekly user contact when ideas come from opinion; first-run activation fixes when the audits show onboarding drop-off; reading comfort for text-heavy apps; and outcome-based backlog framing when the backlog is only a feature list.
- b20. Given Every stage is done, skipped with a reason, or deferred with a reason., when The skill closes the journey., then It checks that the customer, design, positioning, experiments and product documents hold the expected results, moves open follow-up actions into the documents that own them, and closes the plan. It may then suggest a next focus in plain words: growth and retention, code quality or technical debt, or the marketing website, without loading any other skill.

## Errors

- If the owner asks to skip stage 1, the skill refuses and offers to defer it.
- If the owner asks to start any of stages 2 to 9 before stage 1 is done, the skill explains the lock and offers stage 1 or a deferral.
- If a proposed interface or copy change has no finding from stages 1 to 3 behind it, the skill sends it back to the audit stages and does not record it as a fix.
- If an urgency, popularity or testimonial claim cannot be confirmed as true, the skill marks it for removal or replacement with a claim backed by real evidence.
- If the owner rejects a draft at stage exit, the skill writes nothing and the stage stays in progress.
- If a document cannot be read or written, the skill reports the problem to the owner and does not mark the stage done.
- If the project has no documentation folder, the skill asks before creating one.

## Invariants

- Stages run in the fixed order of goal, friction, error-proofing, visuals, feedback, wording, persuasion, speed and critique unless the owner skips or defers a stage.
- No file is created or changed before the owner approves the draft content.
- Existing sections written by other journeys are never removed, renamed or reordered.
- Each owner choice is recorded in the plan's decision log with date, stage and reason.
- Each recorded recommendation has an owner and a priority.
- Each change that ships is tracked in the experiments document with a success metric chosen in advance.
- Every persuasion claim in the product is true at the time it is recorded.
- The skill reads and writes only inside the project's documentation folder.
- The skill never fetches, installs or loads other skills or packages, and never runs shell commands.

## Test scenarios

- t1. First run with no plan. Expected: The skill asks the seven intake questions, proposes the nine stages with skip suggestions, and creates the plan file only after the owner confirms.
- t2. Resume an existing journey. Expected: The skill reads all journey documents, gives a recap of 3 to 5 lines, and asks which stage to enter. It does not run intake again.
- t3. Owner tries to skip the goal stage. Expected: The skill declines the skip, explains that later stages need stage 1, and offers to defer stage 1 or run it now.
- t4. Extend an existing design document. Expected: After approval, the skill adds 4 rows to the audit table with severities 0 to 4, keeps the typography section unchanged, and adds 4 backlog rows with impact, confidence and ease scores.
- t5. False scarcity claim. Expected: The skill flags the claim as untrue, asks whether to cut it or make it true, and proposes an honest replacement such as a real end date for a launch price.
- t6. No outside skill loading. Expected: The skill states that it uses its built-in method, runs the four-part interaction audit, and makes no install offer and no fetch.
- t7. Draft rejected at stage exit. Expected: No file changes. The stage stays in progress. The skill revises the draft and asks again.
- t8. Skip speed stage for a native-only app. Expected: The plan proposes stage 8 as skipped with a reason, and proposes the optional iOS interface stage.

## Open questions

- The full heading skeletons for the shared customer, design, positioning, experiments and product documents are owned by sibling journeys that are not part of this source. The rewrite must author its own skeletons, so heading compatibility with other journeys beyond the headings listed in the contract is not confirmed.
- The source gives no rule for what happens when two stages want to edit the same table row. The rewrite may need to choose one.
- The source names the optional stages only by topic and condition. Their method summaries must be written new for the rewrite.
