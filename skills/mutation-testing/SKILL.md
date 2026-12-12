---
name: mutation-testing
description: Use when asked for mutation tests, when a test must be proven able to fail, when a bug got past passing tests, or when triaging surviving mutants. Covers choosing the mutation, taking expected values from the specification, proving the kill by assertion, and the record to leave.
---

# Mutation testing

A mutation test is a test together with a proof that it can fail. The proof is a mutation: one small, deliberate fault in the production code. You apply it, the test fails at an assertion about the changed behaviour, and you revert it. A test with no such proof may be unable to fail at all.

Words used here:

- **Mutant**: the code with one mutation applied.
- **Killed**: a test failed on the mutant. **Survived**: no test failed.
- **Equivalent**: the mutant behaves the same as the original for every input, so no test can kill it.
- **Unproductive**: a test could kill it, but that test would not be worth keeping (log text, a capacity hint, a timing constant).

## What it can tell you, and what it cannot

- It finds tests that cannot see a fault. Covered code is not checked code: in every project studied, some covered functions can have their body deleted with no test failing.
- Mutants stand in for most real faults but not all. About 7 in 10 real faults behave like some simple mutant. A wrong algorithm, missing code and a broken contract do not. Passing every mutation test says "the code is implemented as written", not "the right thing was written".
- A mutation score is a guide to where tests are weak. It is not a target. Never write a test to raise a number.

The sources are in [references/evidence.md](references/evidence.md).

## When to use

- A ticket asks for mutation tests, or for tests of a value that crosses a boundary: a file format, a field-by-field copy, a layered lookup, a permission check.
- A bug reached users while the tests passed. Find the mutation that models the bug, and the test that kills it.
- A fix has a fallback or a default near it. The fallback can hide the loss of the fix.
- A mutation tool reported survivors and someone must decide what each one means.

To judge tests that exist already, use `test-oracle-audit`. For the Rust tool, use the `cargo-mutants` skill.

## Workflow

1. **Scope to the change or the boundary.** Mutate the code a change touches, or one boundary a value crosses. Do not mutate a whole repository in one task. Check: you can list the functions in scope.

2. **Write the claim before the test.** One sentence per behaviour: what must be true, and where that comes from (the ticket, the spec, a doc comment, a file format, an invariant of the type). Take the expected value from that source, not from what the code returns today. Check: each expected value has a source you can name. A value you can only justify with "that is what it prints" is a regression pin; label it as one.

3. **Choose the mutations.** Take both kinds:
   - Generic: what a tool generates (replace a body with a default, swap an operator, delete a branch).
   - Semantic: what the tool cannot generate and the design makes likely. See [references/semantic-mutations.md](references/semantic-mutations.md). Use the section whose heading names the boundary of step 1: a value written and read back, a field-by-field copy, layers, defaults, errors, a check that must refuse, child processes, calls, concurrency, or ranges. A boundary that fits 2 headings takes the mutations of both.
   Start with the strongest: delete the block, or return the default. If that survives, a finer mutation on the same lines adds nothing yet. One mutation per line is enough; more on the same line nearly always get the same result. Check: each mutation is named in words another engineer could apply.

4. **Run the existing tests on each mutation first.** A mutation that an existing test kills at an assertion needs no new test. Record it and move on. Check: you know which mutations survive today.

5. **Write the test so the fault can reach an assertion.** Four things must happen: the test runs the mutated line, the mutation changes some state, the changed state reaches an output, and an assertion checks that output.
   - Give every checked value a setting that differs from the default on the reading side. A value equal to the default proves nothing.
   - Assert the whole observable result at the boundary: the returned value, the written file, the sent message. Not an internal call count.
   - Assert the exact value. "Is some", "is ok" and "not empty" pass on a wrong value of the right shape.
   - One behaviour per test. In a table test, the failure message names the row.
   - When the claim is "every field" or "every branch", make the test fail for a new field or branch with no row: an exhaustive pattern, or the keys of the serialized value.
   Check: the test passes on the unchanged code, several times in a row. Use 3 runs; use 5 when the test touches time, processes or threads.

6. **Prove the kill.** Apply one mutation. Run the narrowest test command. Read the failure.
   - It must be an assertion failure, in the test you wrote, about the behaviour the mutation changed.
   - A panic elsewhere, a timeout, a build error or a different assertion is not a kill. Fix the test or the mutation and run again.
   - Revert the mutation. Check: the diff of the production files is empty.
   Repeat for each mutation. Never report a kill that you did not run.

7. **Check that the test is not fitted to the mutation.** The test must not know the mutation exists. It would still pass after a refactor that keeps the behaviour, and it holds for inputs other than the one you tried. Check: the test reads as a statement of the claim from step 2.

8. **Triage what survives.** Each survivor is one of: a missing test (write it), equivalent, unproductive, or a finding about the product. See [references/triage.md](references/triage.md). Stop after 3 honest attempts on one mutant, classify it, and say why. When you cannot choose between a missing test and equivalent, classify it as undecided and record what you tried. When a survivor is equivalent, check once whether the mutated code is redundant. Report redundant code as a finding, and do not remove it in a testing task.

9. **Leave the record.** See "The record" below.

## Rules that do not bend

- **A new test that fails on the unchanged code is a finding.** Stop and report it: it may have found a bug. Never change an expected value to match the output. That turns the test into a copy of the bug.
- **Do not weaken, skip or delete an existing assertion** to make anything pass.
- **Do not change production code to make a test pass** unless the task says to fix what you find. Then the fix is its own commit, after the failing test.
- **A mutation is never committed.** Check the diff before every commit.
- **A crash is not a kill and a timeout is not a kill.** Count only assertion failures. A suite with its assertions removed still "kills" many mutants by crashing.
- **The evidence is the command and its output**, not your summary of it.
- **Do not chase the score.** Do not test an unproductive mutant. Do not mark a mutant equivalent because the test is hard to write.

## The record

Put one row per mutation in the pull request or the report:

| Mutation | Where | Test | Result |
|---|---|---|---|
| set `workdir` to `None` in the writer | `store.rs`, `write_record` | `every_record_field_carries_its_value` | killed by assertion, names `workdir` |
| swap the 2 arms of the lookup | `config.rs`, `resolve` | none before | survived, then killed by the new `file_value_wins_over_default` |
| change `>` to `>=` on the retry count | `retry.rs` | none | equivalent: the caller never passes the limit |

Also state: the command you ran, how many times each new test passed on the unchanged code, every survivor and its class, every finding, and what you did not run.

## References

- [references/semantic-mutations.md](references/semantic-mutations.md): mutations to write by hand, by kind of boundary.
- [references/triage.md](references/triage.md): what to do with a survivor, and what not to test.
- [references/evidence.md](references/evidence.md): the research behind these rules, with sources.
