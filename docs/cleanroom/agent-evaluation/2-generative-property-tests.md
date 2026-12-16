# Guide for designing generative property tests

Spec `spec-generative-property-tests` for the skill `property-based-testing`.

A guidance skill that helps an agent design randomized tests which check general rules about a function instead of a few fixed cases. It covers how to pick rules that are independent of the code under test, how to build input generators that hit edge values often, how to keep a minimal failing case as a fixed regression check, and how to keep these tests repeatable in continuous integration. It gives a worked pattern for a range-merging function but does not run anything itself.

## Purpose

Help an agent write randomized, rule-based tests for Python, Rust or browser and Node code, so that boundary bugs that hand-picked examples miss are found, reduced to a small failing input, and kept as stable regression checks.

## Triggers

- The user asks for property tests, generative tests or fuzz-style tests for a function.
- The code under test parses, serializes, encodes, normalizes, merges ranges, does date or calendar arithmetic, or models a state machine.
- A randomized test in CI fails in a way that is hard to reproduce, or runs slowly because many generated inputs are thrown away.
- A user wants to turn a failure found by a random search into a permanent fixed test.

## Outputs

- A set of chosen rules (invariants) for the function under test, each with a short reason why it is independent of the implementation.
- Generator designs that produce valid inputs directly, with small value ranges.
- Test code written in the user's project for the library that the project already uses.
- Settings advice for repeatable CI runs and wider local or scheduled runs.
- A pinned regression input for each failure found.

## Capabilities

- reads: The user's source code under test and its existing test suite and test configuration.
- writes: New or changed test files inside the user's project.

## Public contract

- constant `Hypothesis`: The Python generative testing library that the skill supports.
- constant `proptest`: The Rust generative testing library that the skill supports, which stores failing cases in a regressions folder.
- constant `fast-check`: The Node and browser generative testing library that the skill supports.
- config-key `derandomize`: Hypothesis setting that makes example generation repeatable across runs.
- config-key `max_examples`: Hypothesis setting for how many generated cases a property runs.
- function `example`: Hypothesis decorator that pins an explicit input which always runs.
- type `RuleBasedStateMachine`: Hypothesis base class for stateful tests driven by random command sequences.
- function `fc.commands`: fast-check generator for random command sequences in model-based tests.

## Behaviors

- b1. Given A user names a function to test, when the skill starts, then the agent first finds out the language, the test runner and which generative testing library the project uses, and it confirms the function's input domain, edge handling such as NaN or infinity, ordering promises and the time budget allowed in CI.
- b2. Given The agent is choosing what to assert, when a candidate check would compute the expected answer with the same formula as the production code, then the agent rejects that check, because two copies of one bug agree, and picks a rule from an independent family instead.
- b3. Given The agent is choosing what to assert, when it picks rule families, then it considers these families: inverse pairs where decoding an encoded value gives the original back; a slow but obviously correct reference model compared against the real code on small inputs; applying an operation twice giving the same result as once, plus shape rules on the output such as sorted or non-overlapping; outputs that change in a known way when inputs are reordered, split or scaled; and random command sequences run against both the real system and a tiny in-memory model.
- b4. Given The agent designs an input generator, when valid inputs have constraints, then it builds valid values directly by combining smaller generators, and avoids generating broad values and then discarding most of them, since heavy discarding slows the run and trips the library's health checks.
- b5. Given The agent designs an input generator, when it sets value ranges, then it keeps ranges narrow so that duplicates, collisions, empty lists and boundary values appear often; for example it uses small integer bounds for range-overlap tests, since with full 64-bit values two ranges almost never touch.
- b6. Given A property fails and the library reduces the input to a minimal failing case, when the agent records the result, then it adds that minimal case as an explicit always-run example or as a named unit test, so the regression is checked on every commit without depending on chance.
- b7. Given Property tests run in pull-request CI, when the agent configures them, then it makes the runs repeatable by fixing the random source or by logging and storing seeds, and it allows local or scheduled runs to use random seeds with a higher example count.
- b8. Given The agent writes the body of a property, when the body would touch shared mutable globals, the current clock or the network, then it removes that dependency so that each generated case is pure and has no side effects.
- b9. Given The user wants a worked pattern, when the agent explains the technique, then it presents the range-merging pattern as an illustration only: a faulty merge that replaces the running end value with the new end, instead of keeping the larger of the two, passes simple overlap tests but loses coverage when a later-starting range sits wholly inside an earlier one; a coverage oracle that compares the set of integer points covered before and after merging catches it; and the corrected merge also passes checks for sorted disjoint output, idempotence and independence from input order.
- b10. Given The worked pattern or any generated test is ready, when the agent would execute it, then the agent leaves running the tests and installing any test library to the user's project and its normal workflow, and does not install packages on its own.
- b11. Given The domain is large, such as floating-point values or 64-bit timestamps, when a full point-set oracle is too costly, then the agent replaces it with membership checks at every range endpoint and at the midpoints between them.

## Errors

- When the project has no generative testing library, the agent says so and asks the user before suggesting one, instead of adding a dependency itself.
- When most generated inputs are rejected by filters or assumptions, the agent treats this as a generator design fault and rebuilds the generator.
- When a proposed check only restates the implementation, the agent reports that it cannot detect bugs and replaces it.
- When a randomized CI failure cannot be reproduced, the agent points to the missing fixed seed or stored regression data as the cause.

## Invariants

- Every assertion the skill proposes can fail when the production code is wrong.
- Generated test runs touch only in-memory data or disposable isolated fixtures, never production databases, paid external services or destructive file system locations.
- Each minimal failing input found during a session ends up as a fixed example that runs every time.
- Pull-request CI runs of property tests give the same result on every run for the same code.
- The stored example databases of the library follow the repository's existing rules on which files are ignored and which are committed.
- The skill text links only to the official documentation of the three supported libraries and to no other skill collections.

## Test scenarios

- t1. Reject a check that mirrors the implementation. Expected: The agent rejects the check and suggests independent rules, such as rounding an already rounded price changes nothing and the result differs from the input by less than half a cent.
- t2. Catch a nested-range merge bug with a coverage oracle. Expected: The points covered by the input are 10 through 18, the faulty merge returns a single range ending at 14, the coverage comparison fails, and the agent pins this pair of ranges as a permanent example.
- t3. Fix generator starvation. Expected: The agent rewrites the generator to draw a start value in a small range and then draw an end value from start to start plus a small width, so no inputs are discarded.
- t4. Make CI repeatable. Expected: The agent fixes the random source for the pull-request profile or stores the failing seeds, keeps a wider random profile for nightly runs, and adds the failing input as a fixed example.
- t5. Round trip for a codec. Expected: The agent proposes that decoding any encoded byte array returns the original bytes, and that encoding is canonical when several encodings could decode to the same value.
- t6. Do not run or install on the agent's own initiative. Expected: The agent tells the user which library and settings the test needs and leaves adding the dependency and running the suite to the user's normal workflow.

## Open questions

- The source does not say whether the skill should recommend one library when a project supports several languages.
