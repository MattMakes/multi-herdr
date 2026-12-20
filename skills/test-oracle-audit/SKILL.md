---
name: test-oracle-audit
description: Use when auditing existing tests for ones that cannot fail, when coverage is high but bugs get through, or before trusting a test suite. Covers the kinds of vacuous test, the delete-the-body check, telling a crash from an assertion kill, and how to strengthen or retire each test.
---

# Test oracle audit

The oracle of a test is the part that decides pass or fail: its assertions and its expected values. A test with a weak oracle runs the code and checks nothing that matters. It adds coverage, it passes, and it would pass with the code broken.

The audit asks one question of each test: **which fault in the production code would make this test fail?** If you cannot name one, and cannot produce one, the test is vacuous. This is `code-standard` rule 8 (tests) applied to a suite that exists. This skill gives the procedure that proves it.

## When to use

- Coverage is high and bugs still reach users.
- A change was "tested" and the tests would pass without the change.
- Before a refactor that will lean on the suite.
- A mutation tool shows several survivors in one function.

This skill judges tests that exist. Its strengthen decision edits 1 existing test and proves it with 1 mutation by hand. Use `mutation-testing` instead when the fix needs a new test for a behaviour that no test reaches, or a mutation tool run over a whole module.

## Workflow

1. **Scope.** Take one module, one boundary or the tests of one change. List the production functions in scope and the tests that reach each one. Fill the harness-truth matrix (see Harness truth). Check: a table of function and tests, and the matrix.

2. **Read each test against the kinds below.** The full list, with how to spot each kind and the mutation that exposes it, is in [references/taxonomy.md](references/taxonomy.md). The common ones:
   - no assertion, or only "did not crash"
   - the expected value is computed by the code under test
   - the test asserts the value it just set
   - 2 outputs of the same code are compared only to each other
   - the expected value equals the default (zero, empty, none, "unchanged")
   - a shape check: "is some", "is ok", "not empty"
   - only calls on a test double are checked, not an outcome
   - the expected value was copied from the current output
   The reference adds 4 more: an assertion that is never reached, an input that nothing depends on, a kill only by a crash, and a gap in exhaustiveness.
   Check: each test is marked sound, suspect, or vacuous, with the kind.

3. **Delete the body.** For each function in scope, replace its body with the simplest value of its return type: nothing, zero, empty, false, then true. Run the tests that reach it.
   - Every variant fails a test at an assertion: the function is checked.
   - No variant fails any test: the function is covered and not checked. Every test that reaches it is vacuous for it.
   - Some variants fail: the tests check one outcome only. Note which.
   Revert after each variant. Check: the diff of the production files is empty.
   A mutation tool that replaces function bodies does this pass for you; read its survivors by function.

4. **Separate crashes from kills.** For each failure in step 3 and each suspect test in step 2, read why the test failed. A panic, an unwrap of nothing, an index out of range or a timeout shows only that the code ran. Count the test as checking the function only when an assertion about the function's result failed. Check: each "checked" verdict names the assertion.

5. **Look for covered lines with no kills.** Where a tool gives both coverage and mutation results, a file with high coverage and many survivors is missing assertions. Where it does not, pick the 3 longest functions in scope and apply "delete this block" to each block by hand, then revert. Check: each block that no test fails on is listed as a missing assertion, and the diff of the production files is empty.

6. **Decide for each vacuous or suspect test.**
   - **Strengthen** when the behaviour matters: take the expected value from the specification, assert the exact result at the boundary, and prove it with a mutation.
   - **Replace** a test that mirrors the implementation with one that states the behaviour.
   - **Retire** a test whose behaviour is covered by a stronger test, or that checks nothing anyone depends on. Do not delete tests inside an audit unless the task says so. List them with the reason.
   - **Leave and record** a function that is not worth checking: generated code, log and message builders, a function that only passes its arguments on.
   To prove a strengthened test: apply the step 3 variant or the mutation that the reference names for its kind, run the test, see it fail at its new assertion, and revert.
   Check: every vacuous test has a decision, each strengthened test failed at an assertion on its mutation, and the diff of the production files is empty.

7. **Report.** One row per finding:

   | Test | Kind | Evidence | Decision |
   |---|---|---|---|
   | `saves_settings` | asserts the value it set | body of `save` replaced with nothing: still passes | strengthen: read the file back |
   | `parses_header` | crash, not assertion | fails only by unwrap on the mutant | strengthen: assert the 3 fields |
   | `formats_debug_line` | log text | not checked | leave: debug output |

   Give the counts: functions in scope, checked, checked for one outcome only, not checked. Say what you did not examine.

## Rules

- **A test is judged by what it can fail on**, not by how it reads. Run the check; do not argue from the code alone when the check is cheap.
- **Never fix a vacuous test by copying the current output into it.** That is the last kind in the list above, made by hand.
- **Never count a crash as a check.**
- **A flaky test has no verdict.** Run a suspect test several times before you judge it, and report the flake as its own finding.
- **Lint for test smells is not this audit.** Smell detectors have poor precision and do not measure whether a test can fail.
- **Do not grade the authors.** Report tests and evidence.

## Harness truth

A test can catch a bug only in what its harness makes real. With step 1, list each harness that reaches the scope and mark each boundary: **R** the harness uses the real thing, **F** it uses a fake, stub, mock or in-memory copy, **-** no test of that harness touches it. An example, to be filled from the suite under audit:

| Harness | Clock | Files | Database | External services | Process and env | Concurrency | Wire format |
|---|---|---|---|---|---|---|---|
| unit | F | F | F | F | - | - | R |
| integration | F | R | R | F | R | - | R |
| end to end | R | R | R | F | R | R | R |

**A bug survives where every harness fakes the same boundary.** A column with no R is a boundary that no test checks: each fake there holds what the authors believe the real thing does, and every test agrees with that belief. In the example, no test meets a real external service. Report each column with no R as a finding. For each such column, check the fake against the real behavior with the boundary checklist, and map the stated behaviors that no harness reaches, both in [references/harness-truth.md](references/harness-truth.md).

## References

- [references/taxonomy.md](references/taxonomy.md): the 12 kinds of vacuous test, with examples.
- [references/harness-truth.md](references/harness-truth.md): the intent-derived coverage map and the boundary checklist for fakes.
