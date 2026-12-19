# Human-centered design principles review

Spec `spec-everyday-design-principles` for the skill `everyday-design-principles`.

An advisory skill that reviews a product, screen, device or interaction against the classic human-centered design principles: discoverability, affordances, signifiers, mappings, constraints, feedback, conceptual models, error design, the two gulfs and the seven stages of action. It explains why a design confuses people, gives a score from 0 to 10 with the failing checks, and proposes concrete design fixes. It keeps a short core guide always in view and loads deeper topic guides only when the analysis needs them.

## Purpose

Help the agent diagnose usability problems in physical or digital designs with the human-centered design principles, score the design, and propose fixes that change the design instead of blaming the user.

## Triggers

- The user asks why an interface, product or control is confusing or hard to use.
- The user reports that people repeatedly make the same mistake with a design.
- The user asks about affordances, signifiers, mappings, constraints, feedback, mental models or the seven stages of action.
- The user asks how to prevent or recover from user errors in a design.
- The user asks to reduce complexity or feature overload in a product from a usability view.

## Outputs

- A score from 0 to 10 with the failing diagnostic checks named.
- A list of problems, each tied to the principle it violates.
- Concrete design fixes for each problem, ordered by impact.
- On request, a filled analysis table: a gulf analysis, a seven-stage walkthrough, or a principle audit checklist.

## Capabilities

- reads: The skill's own bundled topic guides.

## Behaviors

- b1. Given A design to evaluate., when The agent scores it., then The agent checks 5 questions: can people tell what to do, can they tell what happened, can they recover from errors, does the control layout match what it controls, and are invalid options blocked or hidden. Each satisfied check earns 2 points, for a total out of 10. The agent reports the score and names each failing check.
- b2. Given A score has been computed., when The agent interprets it., then A score of 9 or 10 means people act without instructions, understand every result and recover from any error. A score of 5 or 6 means one gulf or one error path is broken. A score of 3 or less means people need a manual or routinely blame themselves.
- b3. Given A specific user task in a design., when The agent runs a gulf analysis., then The agent rates the execution side (can the person find, identify and perform the right action) and the evaluation side (can the person perceive, interpret and confirm the result) with several 1 to 5 questions each, averages each side, classifies each gulf as narrow, medium, wide or very wide from observed behavior, and lists fixes per gulf with high, medium or low severity.
- b4. Given A specific user task in a design., when The agent runs a seven-stage walkthrough., then The agent walks the task through goal, plan, specify, perform, perceive, interpret and compare. For each stage it states the question the person asks, what in the design helps or hinders, a severity, and a fix. It names the weakest stage and which side (stages 1 to 4 or stages 5 to 7) has more issues.
- b5. Given A control or element whose purpose is unclear., when The agent analyses affordances and signifiers., then The agent separates what action is possible (affordance) from the cue that shows where and how to act (signifier). It classifies affordances as real, perceived, hidden, false or anti-affordance, and signifiers as deliberate, accidental or social. It flags hidden and false affordances, icon-only controls, color-only cues and missing hover or focus states, and recommends adding a visible cue or a text label.
- b6. Given A set of controls and the things they affect., when The agent analyses mappings., then The agent judges spatial correspondence, proximity, direction, convention, sequence, labeling and consistency on a 1 to 5 scale and averages them. An average of 4.5 or more is excellent, 3.5 to 4.4 is good, 2.5 to 3.4 needs layout redesign, and below 2.5 needs a fundamental redesign. Any mapping that is arbitrary and unlabeled is a failure.
- b7. Given A design where people can take invalid or harmful actions., when The agent analyses constraints., then The agent classifies the needed constraint as physical, cultural, semantic or logical and recommends prevention over detection, for example pickers instead of free text, disabled actions with a stated reason, and forced order only when steps depend on each other. It also flags over-constraint, such as blocked paste, needless required fields and rigid order for independent steps.
- b8. Given An action whose result is unclear or slow., when The agent analyses feedback., then The agent applies response-time bands: under about 0.1 s needs a direct visual change, up to about 1 s needs a subtle cue, up to about 10 s needs a progress indicator, and longer needs progress with an estimate, background work and a completion notice. It matches feedback prominence to action importance and warns against both missing feedback and alert overload.
- b9. Given People hold a wrong belief about how a product works., when The agent analyses conceptual models., then The agent compares the designer's model, the person's model and what the product actually shows. It diagnoses the gap from the symptom (expected outcome differs, feature not found, repeated actions, fear to act), names its cause (unclear product signals, misleading metaphor, oversimplified model, habits from another product) and fixes what the product shows, for example by showing current state, target state and progress.
- b10. Given A reported user error., when The agent analyses the error., then The agent treats the error as a design fault. It classifies it as a slip (right goal, wrong action: action, memory lapse, mode or habit capture) or a mistake (wrong goal: rule-based, knowledge-based or memory lapse), and recommends prevention and recovery matched to that type.
- b11. Given A design that includes error messages or destructive actions., when The agent reviews error handling., then The agent checks that each message states what went wrong in plain words, how to fix it, does not blame the person, keeps the person's input, and offers another path. It reserves confirmation dialogs for irreversible, high-consequence or unusual actions and prefers undo, soft delete and autosave. For a critical action it asks for at least 3 layers of defense among prevention, warning, feedback, undo and recovery.
- b12. Given The analysis needs more depth on one principle., when The agent needs a worksheet, checklist or worked example., then The agent loads only the topic guide for that principle and uses its tables or checklists. It does not load all topic guides at once.
- b13. Given A user who wants to validate a design with people., when The agent advises on testing., then The agent recommends observing behavior instead of asking what people want, testing with about 5 real users, a 5-second recall test, a first-click test where under 70% correct first clicks marks a weak cue, think-aloud sessions and prediction tests.

## Errors

- When the user gives no concrete design, screen or task, the agent asks for one before it scores anything.
- When the agent cannot observe a property, for example timing or real user behavior, it marks that check as unknown instead of passing or failing it. An unknown check earns 0 points, and the agent asks for the missing detail.
- When the request is a platform-specific style question or a general heuristic scoring request outside these principles, the agent says so and answers only the part these principles cover.

## Invariants

- The score is always an even integer from 0 to 10, built from exactly 5 checks of 2 points each.
- Every problem the agent reports names the principle it violates and at least 1 fix.
- The agent never attributes a recurring error to user fault. It looks for the design cause.
- Fixes change the design itself where possible. A sign or a manual is the weakest fix.
- The skill contains no purchase links, affiliate links or other external links.
- The skill does not name, point to or ask the agent to load any other skill.
- The skill description states its scope in neutral words and does not list long quoted trigger phrases.
- The skill runs no programs, makes no network calls and writes no files.

## Test scenarios

- t1. Score a design with 2 failing checks. Expected: Score 6 out of 10. Failing checks: people cannot tell what to do, and people cannot tell what happened. Fixes include a labeled upload button and a visible error with a retry action.
- t2. Mapping failure on a physical control panel. Expected: The agent names a mapping failure of the arbitrary, unlabeled kind and proposes a 2 by 3 switch layout or a switch next to each vent.
- t3. Conceptual model mismatch. Expected: The agent identifies a wrong mental model, explains that the heating rate does not depend on the target, and proposes showing current temperature, target temperature and estimated time.
- t4. Error classification. Expected: The agent classifies an action slip, because the person pressed a similar control next to the intended one. It proposes separating and restyling the destructive action plus an undo or soft delete.
- t5. Feedback timing. Expected: The agent places the delay in the long-wait band and recommends a progress bar with percentage or estimate, the option to continue in the background, and a notice on completion.
- t6. Seven-stage walkthrough on request. Expected: A 7-row table, one row per stage, each with the person's question, what helps or hinders, a severity and a fix, plus the weakest stage.
- t7. Missing input. Expected: The agent asks for the design, screen or task before it scores anything.

## Open questions

- The mitigation plan lists no supply-chain or opaque-content entries for this skill, so replace_or_remove is empty. The writer applies the low and info findings through the invariants on links, other skills and the description.
- The 5 high-severity injection findings for this skill match ordinary design prose about hidden system behavior. The spec leaves out that prose and its examples. The controller confirms that this treatment is enough.
- The writer decides how to split the content between the core guide and the topic guides. The source uses 1 core guide plus 10 topic guides: 9 for single principles or models, and 1 for worked examples.
