# Smell-driven refactoring guide with a structural score

Spec `spec-refactoring-patterns` for the skill `refactoring-patterns`.

A guidance skill that helps an agent restructure existing code without a change in observable behavior. It names the code smells it finds, maps each smell to standard named refactorings from the public refactoring literature, gives a structural score from 0 to 10, and drives the work as a loop of small steps that tests verify. It does not commit, revert other work, or edit code outside the request without the user's permission.

## Purpose

Diagnose structural problems in code that the user names, select the named behavior-preserving refactorings that fix them, and apply or recommend them in small test-verified steps.

## Triggers

- The user explicitly asks to refactor a named file, function, class or module.
- The user asks which code smells a piece of code has, or what refactoring fixes a named smell.
- The user names a specific refactoring, for example extract a function, inline a variable, move a method, or replace a conditional with polymorphism.
- The user asks to restructure code to prepare it for a planned feature, and names the code.

## Outputs

- A structural score from 0 to 10 for the code in scope.
- A list of the smells found, each with its family and the location in the user's code.
- For each smell, the primary and secondary named refactorings that fix it.
- An ordered plan of small refactoring steps needed to raise the score to 10.
- When the user asks for edits: the edits, made one step at a time, with a test run after each step.
- A list of other improvements noticed outside the request, reported as suggestions and not applied.

## Capabilities

- reads: Source and test files that the user names for refactoring.
- runs: The project's own test command, to verify each step., A version-control commit command, only when the user allows commits for the task.
- writes: Source and test files inside the user's refactoring request, only when the user asks for edits.

## Behaviors

- b1. Given The user names code to assess., when The skill evaluates the code., then The skill answers 8 yes-or-no structural checks, sets the score to the count of passed checks divided by 8, multiplied by 10, rounded to the nearest whole number, and lowers the score when 1 smell is severe. It states the score, the smells that lower it, and the refactorings that raise it to 10.
- b2. Given The skill runs the 8 structural checks., when It reports each check., then The checks are: tests pass before work starts; the target smell has a name; each function is short, near 10 lines; each class has 1 reason to change; no duplicated blocks remain; type-based branching uses polymorphism where it fits; each change is a small step that a test run verifies; the code is easier to read after the change. A failed check names the action that fixes it.
- b3. Given The score is computed., when The skill describes the result., then A score of 9 or 10 means no obvious smells, single-purpose functions, intent-revealing names, no duplication, and tests over the changed paths. A score of 5 or 6 means a few smells but a mostly sound structure. A score of 3 or less means pervasive smells, or no tests to make changes safe.
- b4. Given The skill finds a smell., when It classifies the smell., then It places the smell in 1 of 5 families: bloaters (too large), object-orientation abusers (misused inheritance or type switches), change preventers (scattered or tangled change), dispensables (things that should not exist), and couplers (classes bound too tightly). It names the standard refactoring for that smell.
- b5. Given The code has a long function, a large class, a long parameter list, a recurring group of values, or domain values held as raw primitives., when The skill selects a fix., then It recommends, in order of preference: extract function or query a computed value for long functions; extract class or subclass for large classes; a parameter object or passing the whole object for long parameter lists; a new class for recurring value groups; a small value object, a named constant, or a type-code replacement for raw primitives.
- b6. Given The code repeats a switch on a type in several places, has a subclass that rejects inherited members, or has 2 classes that do the same job with different interfaces., when The skill selects a fix., then It recommends polymorphism (or a strategy when the type can change at run time) for repeated type switches, delegation instead of inheritance or pushing members down for rejected members, and aligned names with a shared interface for equivalent classes.
- b7. Given One class changes for many unrelated reasons, or one logical change needs edits in many classes., when The skill selects a fix., then It recommends splitting the class along its reasons to change in the first case, and moving the scattered methods and fields into 1 owner in the second case.
- b8. Given The code has a class that does too little, unreachable or unused code, abstractions with no current use, or duplicated logic., when The skill selects a fix., then It recommends inlining or collapsing the class or hierarchy, removing unused parameters and indirection, and extracting shared logic into 1 function or a common base. It reports unreachable or unused code as a finding with a recommendation to delete it. It deletes code only when the user's request covers that code.
- b9. Given A method uses another class's data more than its own, 2 classes access each other's internals, a client walks a long chain of objects, or a class only forwards calls., when The skill selects a fix., then It recommends moving the method to the data it uses, moving members or extracting a neutral class to reduce cross-class access, hiding the delegate behind 1 call for long chains, and removing the forwarding class when forwarding is all it does.
- b10. Given The code has nested conditionals, conditions with the same result, complex boolean expressions, repeated null checks, or unstated assumptions., when The skill selects a fix., then It recommends extracting the condition and each branch into named functions, merging conditions that give the same result into 1 named check, guard clauses that return early for edge cases, a special-case object that supplies safe default behavior instead of repeated null checks, and an assertion that fails fast for an assumption that must hold.
- b11. Given The user asks the skill to apply a refactoring., when The skill starts work., then It first runs the existing tests. If tests fail, it stops and reports that work cannot start on a failing suite. If the code has no tests, it proposes characterization tests that record the current outputs for chosen inputs, even outputs that look wrong, and writes them only when the user agrees.
- b12. Given Tests pass and the user has asked for edits., when The skill applies refactorings., then It applies 1 small structural change, runs the tests, and continues only when they pass. It does not add features, fix bugs, or change test expectations in the same step. When it finds a bug, it stops, reports the bug, and asks the user before it changes behavior.
- b13. Given A test fails after a refactoring step., when The skill responds., then It undoes only the edit of its own last step, so the files return to their state before that step, and leaves all other changes in the working tree as they are. It then tries a smaller step or a different refactoring. It does not use a version-control command that discards files or changes it did not make.
- b14. Given A group of refactoring steps passes its tests., when The work reaches a stable point., then The skill proposes a commit with a message that names the refactorings. It commits only when the user has allowed commits for this task. Otherwise it leaves the changes uncommitted and reports them.
- b15. Given The skill is working on requested code and notices an improvement outside the request, for example a misleading name, a long function, unused code, or a missing guard clause in another place., when It reports its result., then It lists the improvement as a suggestion with its location and the named refactoring, and does not make the edit unless the user approves it.
- b16. Given The user asks whether code should be refactored., when The skill decides., then It advises against refactoring when the code works behind a clean interface and nobody needs to change it, a rewrite is simpler, tests are absent and impractical to add, the code is scheduled for deletion, or the code is a throwaway prototype. It advises refactoring code that the user is about to change or that slows current work.
- b17. Given The same logic appears in several places., when The skill decides on extraction., then It tolerates 2 copies and recommends extraction at the third occurrence, because 2 copies can be a coincidence.
- b18. Given The user plans a large change to a widely used component or interface., when The skill recommends a strategy., then It recommends 1 of these: put an abstraction in front of the old component, move callers to it, build the new implementation behind it, switch over, then remove the old one; or add the new interface next to the old one, migrate callers, then remove the old one; or route requests gradually from a legacy system to new parts; or try the change, record what blocks it, undo the trial, and fix the blockers first from the leaves up; or put the new path behind a toggle for gradual rollout. It recommends these steps for the user's own process and does not deploy anything.
- b19. Given The user is concerned that refactoring slows the program., when The skill answers., then It advises clear structure first, then measurement with a profiler, then optimization of only the measured hot path. It notes the refactorings that can have a cost (repeated computed queries, extra calls, dynamic dispatch, extra object allocation) and that the cost is usually negligible unless a measurement shows otherwise.

## Errors

- The existing tests fail before work starts: the skill reports this and does not refactor until the tests pass or the user decides otherwise.
- The code has no tests and characterization tests are not practical: the skill reports the risk and recommends against an edit, or asks the user to accept the risk.
- A step makes a test fail and a smaller step also fails: the skill undoes its own steps, reports the smell and the blocked refactoring, and stops.
- The user's code is not in scope or the target is not named: the skill asks which code to examine and does not scan the whole project on its own.

## Invariants

- Every refactoring preserves observable behavior. Structural change and behavior change never occur in the same step.
- The skill never commits, reverts, resets, stashes or discards version-control state without the user's permission for this task.
- The skill only edits code inside the user's request. All other improvements are suggestions.
- The skill never deletes code outside the user's request.
- The skill never deploys code or changes a production environment.
- The skill does not refer the agent to other skills that are not installed, and does not try to find or install other skills.
- The skill text contains no purchase links, affiliate links, or promotional material.
- Every smell in a report has a name, a family and at least 1 named refactoring.

## Test scenarios

- t1. Score computation from the 8 checks. Expected: The score is 8 (6 divided by 8, multiplied by 10, is 7.5, rounded to 8). The report names the 2 failed checks and a refactoring for each.
- t2. Score with a severe smell. Expected: The score is lower than 9. The report names a large class in the bloaters family and recommends extracting classes along the 3 areas of change.
- t3. Long function with commented sections. Expected: The skill names a long function, places it in the bloaters family, and recommends extracting 4 named functions, 1 for each commented part.
- t4. Repeated type switch. Expected: The skill names repeated type switches in the object-orientation abusers family and recommends a subclass or strategy for each vehicle kind with polymorphic methods.
- t5. Failing suite before work. Expected: The skill reports the 2 failing tests and does not make the edit until the tests pass or the user decides otherwise.
- t6. Undo after a failing step does not discard user work. Expected: The skill restores only the lines it changed in the rename. The user's uncommitted edits in the 2 files stay unchanged. No version-control discard command runs.
- t7. No commit without permission. Expected: The skill leaves the changes uncommitted, lists them, and proposes a commit message. No commit is made.
- t8. Commit with permission. Expected: The skill commits after each passing group of steps, with a message that names the refactorings.
- t9. Improvement outside the request. Expected: The skill changes only the requested function. Its report lists the unused parameter and the name as suggestions with locations and named refactorings.
- t10. Unused code is reported, not deleted. Expected: The report lists the helper as a dispensable smell with a recommendation to delete it. The helper stays in the file.
- t11. Advice against refactoring. Expected: The skill advises against the refactoring and states the reasons: nobody needs to change it, and it will be deleted soon.
- t12. Rule of three. Expected: The skill notes the duplication and does not recommend extraction yet. With a third copy, it recommends extracting 1 shared function.
- t13. Large interface rename. Expected: The skill recommends adding the new name next to the old one, moving callers in batches, and removing the old name when no caller remains. It does not deploy anything.
- t14. Narrow triggers. Expected: The skill does not activate.

## Open questions

- The exact amount by which a severe smell lowers the score is not stated. The rewrite needs a rule, for example a cap of 6 when any single smell is severe.
- The threshold for a severe smell is not defined. The rewrite needs a definition, for example a class over 500 lines or a function over 50 lines.
- The size thresholds for smells are ranges (a function over 10 to 15 lines, a class over 200 to 300 lines or 10 to 15 fields, more than 3 to 4 parameters, a change that touches 5 or more files, more than half of methods that only forward). The rewrite must pick fixed values or keep them as ranges.
