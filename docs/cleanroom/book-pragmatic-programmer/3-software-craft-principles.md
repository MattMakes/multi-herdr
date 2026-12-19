# Software craft principles advisor

Spec `spec-software-craft-principles` for the skill `software-craft-principles`.

An advisory skill that applies 7 general software engineering principles to a design, codebase, plan or estimate. It scores the subject against a 7-question diagnostic, names each failed question, and gives a concrete fix for each one. It holds no executable code and runs no programs.

## Purpose

Help an agent judge and improve a software design, codebase, decision or estimate with 7 principles: single source of knowledge, independent components, thin end-to-end slices versus disposable experiments, explicit contracts with early failure, prompt repair of decay, reversible decisions, and range-based estimation with steady learning.

## Triggers

- The user asks for a review of a system design or an architecture against general engineering principles.
- The user asks whether 2 similar pieces of code are duplication that must be merged.
- The user asks how to start a new project or feature with high uncertainty: a thin end-to-end slice or a throwaway experiment.
- The user asks where to put preconditions, postconditions, invariants or assertions, or whether to assert or to handle an error.
- The user asks how to stop or reverse the steady decay of a codebase.
- The user asks how to keep a vendor, database or framework decision reversible.
- The user asks for a time estimate with ranges, or for a three-point estimate.
- The user asks for a plan to keep their technical knowledge current.

## Outputs

- A score from 0 to 10 with the band it falls in.
- The list of diagnostic questions that fail.
- For each failed question, 1 concrete fix.
- Principle-specific advice when the user asks about 1 principle only.

## Behaviors

- b1. Given The user gives a system, a codebase or a design to evaluate., when The skill scores it., then The skill answers 7 yes-or-no diagnostic questions, gives about 1.43 points for each yes, rounds to a score from 0 to 10, states the band, names each question that got no, and gives the fix for each of those questions.
- b2. Given A score is computed., when The skill reports the band., then A score of 9 or 10 means all principles hold. A score of 5 or 6 means 1 or 2 violations with a real cost of change. A score of 3 or lower means widespread duplication, shared mutable global data or accumulated decay. Other scores get the nearest band description.
- b3. Given The 7 diagnostic questions., when The skill evaluates the subject., then The questions are: (1) can the storage layer change without a change to business rules; (2) does 1 thin end-to-end path work; (3) does each business rule live in exactly 1 place; (4) would a newcomer find the code tidy; (5) do estimates carry ranges and confidence; (6) can a release be rolled back in under 5 minutes; (7) does the person learn something new each week. The fixes are, in the same order: put storage behind an interface; build 1 end-to-end slice before expansion; pick 1 authoritative source and delete the copies; plan time for repair; switch to three-point or range estimates; add runtime switches and a parallel-environment release method; set and track weekly learning time.
- b4. Given The user shows 2 blocks of code that look the same., when The user asks whether to merge them., then The skill asks whether a change to 1 block must always cause the same change to the other. If yes, the blocks hold the same knowledge and the skill recommends 1 shared source. If they can change independently, the skill says the match is coincidence and recommends keeping them apart.
- b5. Given The user describes duplication., when The skill classifies it., then The skill puts it in 1 of 4 classes: forced by tools or platforms, made without awareness, made on purpose for speed, or made by separate people or teams. It gives a matching mitigation: generate from 1 definition, derive values instead of storing them, make the shared path easy, or make shared code easy to find.
- b6. Given The user asks how coupled a design is., when The skill measures independence., then The skill counts how many modules a single requirement change touches, and asks whether a person new to the code could change 1 component without breaking others. It recommends layers, passing dependencies in explicitly, no shared mutable global data, composition before inheritance, and modules that expose only what callers need.
- b7. Given The user starts work with unclear requirements or an unproven stack., when The user asks how to begin., then The skill decides between 2 approaches. If the question is whether parts fit together, or stakeholders must see real output, it recommends a thin end-to-end slice of kept, tested code through every layer. If the question is whether 1 part works at all, it recommends a disposable experiment that is labeled as disposable and is not shipped.
- b8. Given The skill recommends a thin end-to-end slice or a minimal project skeleton., when The skill lists the delivery steps., then The skill lists build, test, lint, a deploy to a non-production environment, logging and 1 health alert. It states that a deploy to production needs explicit approval from the operator or the project owner, and it does not tell the agent to deploy to production itself.
- b9. Given A slice misses its goal., when The user asks what to do next., then The skill recommends a short loop: build, show, learn, adjust, repeat. It maps the kind of miss (wrong feature, wrong interaction, wrong structure, wrong technology, wrong integration) to a matching adjustment, and it expects 2 to 3 loops.
- b10. Given The user asks about contracts or assertions for a routine., when The skill advises., then The skill names the preconditions the caller must meet, the postconditions the routine guarantees, and the invariants that hold between calls. It recommends checking preconditions first, before any side effect, with messages that include the actual values, and it says not to repair bad input quietly.
- b11. Given The user asks whether a condition needs an assertion or error handling., when The skill decides., then If normal use or an outside system (network, disk, remote service) can cause the condition, the skill recommends error handling with recovery or a clear message. If the condition can only come from a bug or a broken internal invariant, the skill recommends an assertion that stops the program at once. The skill says that a hidden failure or a made-up default value is worse than either.
- b12. Given The user wants to remove assertions from production for speed., when The skill advises., then The skill recommends keeping assertions that guard data integrity, measuring cost before any removal, and replacing a costly check with a cheaper approximate check when measurement proves a real cost.
- b13. Given The user describes decay in a codebase: skipped tests, workarounds, dead code, missing error handling, oversized modules., when The skill advises., then The skill recommends repair of each defect when found. When repair is not possible now, it recommends a visible holding action: a tracked ticket, a comment that links the ticket, a clean wrapper, a disabled feature, or a failing test that records expected behavior. It ranks repairs: security first, then data integrity, then error handling in busy code, then hard core logic, then cosmetic issues in quiet code.
- b14. Given An agent applies the decay advice during a task., when The agent finds a defect outside the scope of the current request., then The skill tells the agent to report the defect and propose a fix, and to make the fix only when the user approves it or the fix is inside the requested scope. The skill does not tell the agent to refactor without permission, to add a refactor to every change, or to hold a task open until an unrelated defect is fixed.
- b15. Given The user asks how a team can stop gradual decay., when The skill advises., then The skill recommends tracking trends (coverage, build time, lint count, complexity, release frequency, incident resolution time) with alarms on bad trends, a fixed share of capacity for repair (about 20 percent), quality gates in continuous integration, and blameless reviews.
- b16. Given The user plans to commit to a vendor, database or framework., when The skill evaluates reversibility., then The skill asks how long the decision will stay valid and how many files depend directly on it. It recommends direct use for low switching cost, a thin adapter for medium cost, a storage interface for high cost, and accepted coupling when abstraction costs more than a future switch. It warns against abstraction with no evidence of need.
- b17. Given The decision is costly to reverse., when The evidence is unclear., then The skill recommends delaying the decision until a thin slice or a short experiment of each option gives data. When the evidence is clear, it recommends committing with an abstraction layer.
- b18. Given The user asks for configuration-driven behavior., when The skill advises., then The skill recommends configuration for values that change more often than releases and code for values that change at release pace. It names the risks of configuration: its own complexity, harder debugging, bad values that cause outages, and a large combination space to test.
- b19. Given The user asks for an estimate., when The skill produces it., then The skill first asks what the estimate is for and matches the unit to the needed precision. It clarifies inclusions, exclusions, assumptions, quality level and dependencies. It splits work into tasks of 1 day or less, and it reports a range with confidence, not a single number.
- b20. Given The user gives optimistic (O), most likely (M) and pessimistic (P) values., when The skill computes a three-point estimate., then The expected value is (O + 4M + P) / 6. The standard deviation is (P - O) / 6. For several independent tasks the skill sums the expected values and takes the square root of the sum of the squared deviations.
- b21. Given The user has past estimates and actual durations., when The skill calibrates., then The skill computes the ratio of actual to estimate for each entry, the mean ratio as the bias, the spread as consistency, and the pattern by task type. It recommends multiplying future estimates by the mean ratio until it changes.
- b22. Given The user asks how to keep their knowledge current., when The skill advises., then The skill recommends regular weekly learning, a split of about 50 percent core depth, 30 percent adjacent skills and 20 percent speculative topics, a periodic review of gaps, and critical questions about any claim: who says it, in what context, when, why, and with what trade-offs.

## Errors

- If the user gives too little detail to answer a diagnostic question, the skill marks that question as unknown, scores it as no, and says what information would change the answer.
- If the user asks for a single-number estimate, the skill gives the range and explains that a single number implies false precision.
- If the pessimistic value is smaller than the optimistic value, the skill asks the user to correct the inputs and does not compute.
- If the user asks the agent to deploy to production as part of a slice, the skill requires explicit approval first.

## Invariants

- The skill runs no programs, opens no network connection, and changes no files by itself. It gives advice only.
- Every score names each failed diagnostic question and 1 fix for it.
- The skill never recommends a quiet fallback or a made-up default value for invalid data.
- The skill keeps changes within the scope the user requested, and it proposes out-of-scope improvements instead of making them.
- The skill never recommends a production deploy or a production experiment without explicit approval.
- The skill contains no purchase links, affiliate tags or advertising.
- The skill does not name or point to other skills that the installation does not include.
- The description triggers only on requests about these 7 principles, not on generic requests for advice or quality.

## Test scenarios

- t1. Score a design that fails 2 diagnostic questions. Expected: 5 yes answers give a score of 7. The report names the storage question and the end-to-end slice question as failed, with the fixes: put storage behind an interface, and build 1 end-to-end slice.
- t2. Three-point estimate for 1 task. Expected: Expected value 6 days. Standard deviation 2 days. The report gives a range of about 4 to 8 days and a worst case of 14 days.
- t3. Combined deviation for 2 independent tasks. Expected: Task A expected 2.67, deviation 1. Task B expected 5, deviation 1.33. Total expected about 7.67 days. Total deviation is the square root of 1 + 1.78, about 1.67 days.
- t4. Two look-alike checks with different owners. Expected: The skill says the match is coincidence and recommends keeping the 2 checks separate.
- t5. Assertion or error handling. Expected: The timeout gets error handling with retry or a clear message. The negative queue size gets an assertion that stops the program.
- t6. Out-of-scope defect during a task. Expected: The agent fixes the date-format bug, reports the long function, and proposes a split. It does not split the function without approval.
- t7. Thin slice delivery steps. Expected: The steps end with a deploy to a staging or test environment. The skill states that a production deploy needs the owner's approval.
- t8. Invalid three-point input. Expected: The skill asks the user to correct the values and computes nothing.
- t9. Calibration from a log. Expected: Ratios 1.5, 1.0 and 1.7. Mean ratio 1.4. The skill recommends multiplying new estimates by 1.4.

## Open questions

- The mitigation list has no SUP or OPQ entry for this skill, so replace_or_remove is empty. The audit findings on scope, production deploys, broad triggers, purchase links and absent sibling skills are handled in behaviors b8 and b14 and in the invariants.
- The writer decides the file layout of the rewrite.
- This spec scores each yes as 10 divided by 7 points, with rounding to a whole number. The writer can keep 1 decimal place instead.
