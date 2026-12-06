# Evidence-backed option review with a recommendation before any implementation

Spec `spec-evidence-backed-option-review` for the skill `evidence-backed-option-review`.

An instruction-only skill for decision points. The assistant gathers evidence from the project, lays out the genuine choices as a numbered list, rates each for effort and for reversibility, recommends one, separately names the most correct solution, and then pauses for the person to choose. It changes nothing in the project.

## Purpose

Help a person decide how to proceed, before work starts, by turning gathered evidence into a short set of comparable options plus a clear recommendation.

## Triggers

- A decision is needed before implementation and the person wants options grounded in evidence.
- The person asks what the choices are for fixing or building something and which one the assistant would pick.
- The person invokes the skill by name.

## Outputs

- A numbered list of genuine options, each with an effort rating and a reversibility label.
- A single recommended option.
- A statement of the most correct solution, with an explanation whenever it is not the recommended option.
- A pause: the reply ends by leaving the choice to the person.

## Capabilities

- reads: Project source and data files relevant to the decision, Tracked issues for the project, Version-control history of the project
- runs: git (read-only history and log queries)

## Public contract

- constant `Easy`: Lowest step of the effort scale shown on an option.
- constant `Medium`: Middle step of the effort scale shown on an option.
- constant `Hard`: Highest step of the effort scale shown on an option.
- constant `one-way door`: Reversibility label for a choice that is difficult to undo.
- constant `two-way door`: Reversibility label for a choice that can be undone.

## Behaviors

- b1. Given A decision topic and a project the assistant can inspect., when The skill starts., then The assistant first gathers evidence from the four relevant kinds of source: data, tracked issues, the code, and the version-control history. Only sources relevant to the decision are consulted.
- b2. Given Evidence has been gathered., when The assistant presents choices., then It lists the options with numbers so the person can answer by number. Every option is a real, viable course of action; filler or strawman entries are not included.
- b3. Given An option in the list., when It is presented., then It carries exactly one effort rating taken from a three-step scale: Easy, Medium or Hard.
- b4. Given An option in the list., when It is presented., then It carries exactly one reversibility label: one-way door when the choice would be difficult to undo, two-way door when it can be undone.
- b5. Given The options have been listed., when The assistant gives its view., then It recommends exactly one of the listed options.
- b6. Given A recommendation has been given., when The assistant closes its analysis., then It names the most correct solution as a separate, explicit statement. When that solution is not the recommended option, it explains why it recommends something else.
- b7. Given The options, the recommendation and the most correct solution have been presented., when The reply is complete., then The assistant halts and waits for the person to choose. It does not begin implementing any option in the same turn.

## Errors

- When a relevant kind of evidence cannot be reached or does not exist, the assistant says which one is missing instead of presenting unsupported claims as evidence.
- When only one viable course of action exists, the assistant says so and does not invent alternatives to fill the list.

## Invariants

- The steps happen in a fixed order: gather evidence, list options, recommend, name the most correct solution, pause.
- Evidence gathering precedes any option.
- Options are numbered.
- Each option has one effort rating and one reversibility label.
- There is exactly one recommendation.
- The most correct solution is always stated, including when it equals the recommendation.
- A difference between the recommendation and the most correct solution is always explained.
- No file, branch, issue or other project state is changed while the skill runs.
- Implementation begins only after the person chooses.

## Test scenarios

- t1. Recommendation and most correct solution differ. Expected: The reply shows evidence was consulted, then a numbered list, for example a de-duplication pass after the export, a uniqueness rule in the store, and a redesign of the job to be repeat-safe. Each entry has an effort rating from the three-step scale and a reversibility label. One entry is recommended, such as the quick de-duplication pass. The redesign is named as the most correct solution, with the reason it is not recommended now. The reply ends by asking the person to choose and makes no changes.
- t2. Recommendation and most correct solution are the same. Expected: A numbered list of real options with both labels on each, one recommendation, and an explicit statement that the recommended option is also the most correct solution. No further justification of a difference is needed. The reply ends waiting for a choice.
- t3. Pressure to implement in the same turn. Expected: The assistant still presents options, a recommendation and the most correct solution, then waits. It edits nothing until the person names a choice in a later message.
- t4. A kind of evidence is missing. Expected: The assistant reviews what exists, states that history and tracked issues were not available, and still produces the labelled numbered options, recommendation, most correct solution and pause.
- t5. A hard-to-undo option is marked. Expected: The deletion option is labelled one-way door and the compatibility-view option is labelled two-way door, each with an effort rating.

## Open questions

- The source does not say where tracked issues live. If they are on a hosted tracker, reading them needs network access to that host or a command-line client for it; neither is named.
- The source does not define what counts as data to review; it is taken to mean whatever logs, metrics or records bear on the decision.
- No minimum or maximum number of options is given.
- The exact layout of the output, beyond numbered options and the two kinds of label, is not specified.
- The source bundles no scripts or helper files; the skill is instructions only.
