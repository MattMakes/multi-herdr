# Review a software design for avoidable complexity

Spec `spec-design-complexity-review` for the skill `software-design-philosophy`.

An advisory skill. It helps the agent judge a module, an interface or a proposed change by one question: does the change make the system easier or harder to understand and change? It names the symptom and the cause of each problem, rates the design on an eight-question checklist, and proposes concrete, scoped fixes. It gives advice only. It runs no programs and touches no files on its own.

## Purpose

Give the agent a repeatable method to find, explain and reduce unneeded complexity in code structure. The method covers module depth, hiding of design decisions, the right level of generality, comments that record intent, and how much design effort a task needs.

## Triggers

- The user asks if a class, module or function is too thin for the interface that it adds.
- The user says that an interface or API is hard to use, or asks to make a design simpler.
- The user thinks a design has too many layers or abstractions, or has too much engineering for its needs.
- The user asks the agent to review an interface for simplicity before it is merged.
- The user cannot decide if a comment adds value, or asks what a good comment for an interface says.
- The user must pick between one general operation and several operations that each serve one caller.
- The user asks how much time to spend on design versus delivery for a planned task.
- The user mentions a method that only forwards its arguments, or knowledge that two modules must keep in step.

## Outputs

- A numeric rating from 0 to 10 for the reviewed design.
- The checklist questions that failed, with one targeted fix for each.
- Named symptoms and causes of complexity, tied to the user's own code.
- Short suggested rewrites of interfaces or comments, in the user's language.

## Capabilities

- reads: The code, interfaces and design notes that the user names for review.

## Behaviors

- b1. Given The user asks for a design review of a module or a change., when The agent evaluates it., then The agent checks eight questions: each module has a one-sentence purpose; interfaces are simpler than what they hide; implementations can change without caller edits; interface comments state the promise; reviews discuss structure; each module owns one design decision; boundaries are clear without reading internals; design effort is in proportion to the task. The agent rates about 1.25 points for each pass, reports the total, lists each failed question and gives a fix for each.
- b2. Given A design has a rating., when The agent reports it., then The agent places it in a band. 9 to 10: deep modules, no leaks, intent documented. 6 to 8: mostly sound with 1 or 2 weak spots. 3 to 5: many thin classes, split by execution phase, or comments that restate code. 0 to 2: shortcuts everywhere with no recorded intent.
- b3. Given The user describes pain when changing code., when The agent diagnoses it., then The agent names 1 of 3 symptoms. Change amplification: one small idea needs edits in many files. Cognitive load: a person must know too much to make a safe edit. Unknown unknowns: it is unclear what to edit or what facts matter, which the agent treats as the worst case. The agent then names a cause: dependencies between parts, or obscurity of important facts.
- b4. Given A dependency is the cause., when The agent classifies it., then The agent says if a compiler or type check catches it, if it is an unchecked agreement about meaning or format, if it is an order of execution, or if it has no visible sign at all. The agent prefers dependencies that tools can check, and advises fewer and more visible dependencies.
- b5. Given The user weighs where to spend cleanup effort., when The agent estimates total complexity., then The agent weights each part by its own difficulty times the share of developer time spent on it. A hard part that nobody edits counts little. A medium part that people edit every week counts a lot.
- b6. Given A module offers a wide interface but does little behind it., when The agent judges its depth., then The agent calls it shallow. The agent explains that the interface is the cost callers pay and the hidden work is the benefit. The agent suggests a merge of related thin classes, removal of methods that only forward calls, and fewer parameters with defaults. The agent says that short methods are not a goal by themselves.
- b7. Given The same design decision appears in two or more modules, for example one file layout encoded by both a reader and a writer., when The agent reviews it., then The agent reports information leakage. The agent suggests that one module owns the decision, or that the two modules join, or that a third module takes over the knowledge they both hold.
- b8. Given Code is divided by the order of execution, such as separate load, transform and save modules that all know one format., when The agent reviews it., then The agent flags the split as decomposition by time and advises grouping by the knowledge each piece needs.
- b9. Given The user chooses between a narrow operation for one caller and a broader one., when The agent advises., then The agent asks for the simplest interface that covers every need that exists today. The agent favors a moderately general interface with an implementation that serves only the present cases. The agent warns against generality that no present need asks for.
- b10. Given A module asks callers to set many options., when The agent reviews it., then The agent treats each option as a decision moved up to the caller. It advises that the lower module detect or default the value, so that hard cases stay low in the stack and upper code stays plain.
- b11. Given The user asks what a comment should say., when The agent advises., then The agent separates 4 kinds: comments on an interface (most important), on fields of a data structure, inside an implementation, and across modules. It advises comments that give intent, invariants, units, assumptions and reasons, and not a restatement of the code. It suggests writing the interface comment before the body, and it treats a comment that is hard to write as a sign of a muddy design.
- b12. Given The user asks how much design effort a task needs., when The agent advises., then The agent contrasts a quick-fix mindset, which adds a little complexity with each shortcut, against an investment mindset that spends about a tenth to a fifth more time on structure. It accepts quick work for real throwaway code, for exploration of an unknown domain, or for a fixed deadline when a later design pass is planned, and it asks the user to record the debt.
- b13. Given The agent sees a design improvement outside the scope of the current request., when The agent is doing an edit task., then The agent reports the improvement as a suggestion with its reason. The agent does not widen the edit, refactor nearby code or add design changes that the user did not ask for.

## Errors

- When the user gives no code or design description, the agent asks for the module, interface or change to review, and gives no rating.
- When the agent cannot see the callers of a module, it states that the leakage and depth findings are partial and names what it would need to confirm them.

## Invariants

- The skill is advisory. It never runs programs, never edits files by itself, and needs no network access.
- Every finding names a concrete location or construct in the user's material and a concrete fix.
- The rating always comes with the list of failed checklist questions.
- The skill output contains no purchase links, referral tags or other monetized links. A book may be named as plain text only.
- The skill never tells the agent to add design work to every change. Design improvements outside the request are offered, not applied.
- The skill points to no other skill that is not installed. A related skill may be mentioned only as optional.

## Test scenarios

- t1. Thin wrapper classes. Expected: The agent reports shallow modules and a forwarding-only method, rates the design in the 3 to 5 band, and suggests one timesheet module with a single save operation.
- t2. Format knowledge in two places. Expected: The agent reports information leakage and advises that one module owns the column layout.
- t3. Option overload. Expected: The agent says the function moves decisions to callers and proposes defaults or detection for the profile, buffer and thread values.
- t4. Comment that restates code. Expected: The agent proposes an interface comment that states the result, the distance limit and what comes back when no slot qualifies.
- t5. Scope discipline during a bug fix. Expected: The agent fixes only the off-by-one error and lists the thin classes as an optional follow-up. It does not merge them.
- t6. Missing input. Expected: The agent asks for the code or a description and does not produce a rating.
- t7. Reading list request. Expected: The agent names the book and author as plain text, with no store link and no referral tag.

## Open questions

- The source rates with eight equal-weight questions. It is not certain if partial credit for a question is allowed.
