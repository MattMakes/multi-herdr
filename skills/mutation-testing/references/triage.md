# Triage of a surviving mutant

A survivor is a question, not a task. Answer it before you write anything.

## The 4 answers

1. **A missing test.** The mutant changes behaviour that a user or a caller depends on, and no test sees it. Write the test, at the boundary, from the claim. Prove the kill.
2. **Equivalent.** No input can tell the mutant from the original. Give the reason in one sentence that another engineer can check: "the caller clamps the value first", "the earlier step has removed the key already". Then look once more: an equivalent mutant sometimes means the mutated code is redundant and can go. Report that; do not remove it inside a testing task.
3. **Unproductive.** A test could kill it, and nobody should want that test. See the list below.
4. **A finding.** Looking at the survivor showed that the product is wrong: a check that fails open, a field that nobody reads, an error that is swallowed. Write the test that shows it. Report it. Fix it only when the task allows, in its own commit after the test.

When you cannot decide between 1 and 2 after 3 honest attempts, record the mutant as "undecided" with what you tried. That is a valid result. A forced test or a forced "equivalent" is not.

## Code whose mutants are not worth a test

Engineers at a large company marked mutants "not useful" for years, and the same kinds came back. Do not write tests for mutants in:

- log and trace text, and debug formatting
- metrics counters, unless the counter is the feature
- capacity and reserve hints, buffer sizes that only affect speed
- sleeps, deadlines and back-off constants, unless timing is the contract
- assertions and debug checks in the production code
- generated code
- a function that only passes its arguments on to one other function, when that function is tested

Before you use this list, check that the behaviour is not the product. Log text is the product of a CLI that prints it to the user.

Each exclusion is recorded with its reason, next to the code or in the tool's config, and reviewed like code. An exclusion made because the test was hard to write is not on this list: make the effect observable instead, or report that the code has no seam.

## Reading many survivors

- Read them in clusters, by function. Several survivors in one function mean the function is covered and not checked: go to `test-oracle-audit`.
- A lone operator survivor in a helper is the least likely to matter. A surviving "return the default" or "delete the block" is the most likely.
- Once a strong mutation survives on a line, skip the weaker ones there until it is killed.
- A survivor in code for another platform or behind a build flag may be an artefact of the tool. Check before you count it.

## Do not write a test just to kill

A test written to make a survivor go away, with the expected value taken from what the code does, locks the current behaviour in. If the current behaviour is a bug, the test now defends the bug. Go back to the claim: what should this code do, and who says so? If nobody can say, report the survivor as a question.

## What to record

For each survivor: where, the mutation in words, the class (missing test, equivalent, unproductive, finding, undecided), the reason, and the test that now kills it if there is one. A reader should be able to re-apply the mutation from your words.
