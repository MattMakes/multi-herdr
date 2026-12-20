---
name: property-testing
description: Use when code needs property-based (generative) tests - parsers, encoders and decoders, normalizers, interval merging, date or calendar arithmetic, state machines - or when a randomized CI job fails now and then, or a found failure must stay in the suite. Chooses rules that expose real defects, shapes generators toward boundary values, pins each shrunk counterexample and makes CI runs repeatable, with the generative library the project already has.
---

# Property testing

A property test states a rule that must hold for every valid input, lets a
library invent many inputs, and shrinks any counterexample to a small one.
This skill guides the design of such tests in the user's own project. It writes
test code. It does not install libraries.
In a fleet session, "the user" means the orchestrator: send each question or
choice to it as a message, and do not wait for a person.

Use the generative library that the project already has. Examples:

- Python: Hypothesis
- Rust: proptest, when the crate already lists it in `[dev-dependencies]`
- Node and browser JavaScript or TypeScript: fast-check

## When to use

- The user asks for property-based, generative or fuzzing tests of some code.
- The code turns text into structure or back, converts between formats,
  normalizes values, joins overlapping ranges, works out dates and calendars,
  or acts as a state machine.
- A randomized CI check breaks on some runs and the break cannot be repeated,
  or the check is slow since its generator discards most of what it makes.
- A failure found by random search must become a permanent test.

## What this skill touches

- Reads: the source of the code under test, its existing tests and its test
  configuration. The skill needs them to learn the function's contract and the
  library and runner the project already uses.
- Writes: test files in the user's repository, new ones or edits. These files are
  the result the user asked for.
- Network: none. The skill uses no network.
- Runs: the project's own test command for the new tests, when the
  project's rules ask for test runs after edits and the environment can run
  it. Otherwise nothing, and the hand-over labels the tests unverified.
  Adding dependencies stays with the user's normal workflow.

## Workflow

1. **Survey before writing.** Find which language, which runner and which
   generative library the project already depends on. Confirm with the user,
   or from the code and its docs, the input domain of the function, how it
   treats edge values (NaN, infinities, empty input, maximum values), any
   ordering it promises, and how much time CI allows for these tests.
   - No generative library in the project: say so, and ask the user before
     recommending one. Do not add the dependency yourself.
   - Several languages in the project: use the library that belongs to the
     language of the function under test. Do not add a second library for
     the same language.
2. **Choose the rules.** Pick rules from the families in
   [references/rule-families.md](references/rule-families.md). For each rule,
   write one line on why it does not depend on how the code computes its
   answer. Refuse any check that recomputes the expected value with the
   production formula: a copied bug agrees with itself, so the check cannot
   catch it. Tell the user this when they propose such a check, and offer
   independent rules in its place.
3. **Design the generators.** Follow
   [references/generators.md](references/generators.md). Build valid values
   by construction, keep value ranges small so collisions and boundaries are
   common, and treat a high rejection rate as a broken generator to rebuild,
   not as noise to suppress.
4. **Keep each case pure.** The body of a property must not read or write
   shared mutable globals, the wall clock, randomness outside the library, the
   network, or real files and databases. Inject a fixed clock, a fresh
   in-memory store or a temporary isolated fixture instead.
5. **Write the tests** with the library the project already uses, in the
   project's test layout and naming style.
6. **Make CI repeatable.** Set up a fixed-seed profile for pull requests and a
   wider random profile for local or nightly runs, as described in
   [references/ci-and-regressions.md](references/ci-and-regressions.md).
7. **Pin every failure.** Once a rule breaks and the library has reduced the
   input to a small case, keep that case as an example the library always
   tries first, or as its own named unit test. Do this for every failure found in the session.
8. **Hand over.** Tell the user which library, version range and settings the
   new tests need, and where the files are. Follow the project's rules on
   test runs; when the tests did not run, say they are unverified. Do not
   install packages.

## Result checklist

- A list of rules for the function, each with its independence reason.
- Generator designs that yield valid inputs directly over small ranges.
- Test code in the project's existing library and layout.
- Settings for repeatable pull-request runs and for wider scheduled or local
  runs.
- A kept small counterexample for every break that the search turned up.

## Rules that always hold

- Every proposed assertion can go red if the code under test has a defect.
  If you cannot name a bug that a rule would catch, drop the rule.
- Generated cases use data held in memory or throwaway fixtures that nothing
  else shares. Never point them at a production database, a paid external service or a
  file system location where deletes do harm.
- Each shrunk failing input from the session ends as a fixed example.
- On pull requests, the same code always yields the same property test
  outcome.
- The library's stored example data (the Hypothesis database folder, the
  proptest regressions folder) follows the repository's existing ignore and
  commit rules. Do not change those rules on your own.

## Diagnosing common failures

- Filters or assume calls throw away most inputs: the generator design is
  wrong. Rebuild it so it produces valid values directly.
- A rule only restates the implementation: report that such a rule cannot
  catch an error it copies, and swap in a rule that stands apart from the code.
- A randomized CI failure that does not reproduce: pin the failing input
  from the log and replay it several times on the same code. Red only on
  some replays means nondeterminism (shared state, a race, a deadline or
  the clock): make the body pure, and do not change the seed policy for it.
  Red on every replay means a missing fixed seed or stored example: keep
  the pin and fix the seed for pull requests.

## Worked pattern: merging ranges

[references/script-range-merge.md](references/script-range-merge.md) holds a
small standard-library Python illustration. It is a teaching example, not a
tool for the user's project. It shows a merge that overwrites the running end
with each new end, a coverage oracle that exposes it on a nested range, the
pinned counterexample, and the extra rules the corrected merge satisfies.

## Official documentation

- Hypothesis: https://hypothesis.readthedocs.io/
- proptest: the proptest book, linked from the crate page on crates.io
- fast-check: the guide linked from the fast-check package page on npm
