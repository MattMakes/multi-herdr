<!-- horch-workflow: 1 -->

# Workflow: wf-trust-the-tests

## Intake

1. What is the test command, and does it pass on the current branch? [gates: all]
2. Which modules or paths are in scope, and which are frozen? [gates: all]
3. Which mutation tool runs on this stack, and how long may 1 mutation run take? [gates: 02, 04]
4. Which recent defects reached users that the tests did not catch? [gates: 01, 03]
5. Which tests are known to be flaky or slow? [gates: 01, 04]
6. Which mutation score or survivor count is the floor for this run? [gates: 04]

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Audit test oracles and harness truth | general | `qa-engineer`, `opus` | `test-oracle-audit` | `docs/testing/01-oracle-audit.md` | artifact | `{repo_check} && test -s docs/testing/01-oracle-audit.md` | | | always |
| 02 | Run mutation tests and triage survivors | general | `mutation-test-engineer`, `opus` | `mutation-testing` | `docs/testing/02-mutants.md` | artifact | `test -s docs/testing/02-mutants.md` | 01 | | always |
| 03 | Pin surviving behavior with characterization and property tests | general | `qa-engineer`, `opus` | `characterization-tests`, `property-testing` | `docs/testing/03-hardening.md` | scope | `{repo_check} && test -s docs/testing/03-hardening.md` | 02 | | always |
| 04 | Verify final suite and mutation floor | general | `qa-engineer`, `sonnet` | `check`, `test-oracle-audit` | `docs/TESTING.md` | artifact | `{repo_check} && grep -q '^Agreed floor: ' docs/TESTING.md && grep -q '^Measured result: ' docs/TESTING.md && grep -q '^Floor status: ' docs/TESTING.md && grep -q '^Operator answer: ' docs/TESTING.md` | 03 | | always |

## Phase briefs

### 01: Audit test oracles and harness truth
- Purpose: Find the tests that cannot fail: tests that assert nothing about the result, mirror the code, copy the current output, or pass on a crash. Confirm that the harness runs the tests it claims to run.
- Rule: Change no production file and delete no test. A flaky test gets no verdict and its own finding.
- Done when: `docs/testing/01-oracle-audit.md` has 1 row for each finding with the test, the kind, the evidence and the decision, gives the counts of functions checked and not checked, and `{repo_check}` passes.

### 02: Run mutation tests and triage survivors
- Purpose: Run a mutation tool, or mutate by hand where no tool exists, on the scope from the intake, and sort each surviving mutant.
- Rule: Triage each survivor as a missing assertion, an equivalent mutant, dead code or a real bug. Revert every mutation; the diff of the production files stays empty.
- Done when: `docs/testing/02-mutants.md` names the tool, its settings, the scope, the time budget, the run time and the score, and has 1 row for each survivor with its triage.

### 03: Pin surviving behavior with characterization and property tests
- Purpose: Kill the survivors that phase 02 marked as missing assertions, and fix the vacuous tests that phase 01 marked to strengthen or replace.
- Rule: Take each expected value from a specification or a computation by hand, never from the current output. Prove each new test: apply its mutation, see the test fail through its intended failure mode, then revert and see it pass. Do not assert a real bug's output as correct: list the bug with a fix ticket, or add an expected-failure test that names the ticket. Do not fix it in this phase.
- Done when: `docs/testing/03-hardening.md` lists each new or changed test with the survivor or finding it kills and its fail and pass evidence, or states 0 applicable changes with the scope examined; `{repo_check}` passes.

### 04: Verify final suite and mutation floor
- Purpose: Run the suite and the mutation run again, and record the regression floor that the suite now holds.
- Rule: Rerun the mutation tool with the scope, tool, settings and time budget of phase 02. Compare the result with the floor agreed at intake. A result below it is `Floor status: unmet`; only the operator changes the agreed floor. Report the survivors that stay unkilled with their reason. Send the measured result, the agreed floor and those survivors to the orchestrator for the operator answer before the phase reports.
- Done when: `docs/TESTING.md` holds the test command, the mutation inputs, the score before and after, the lines `Agreed floor: <value>`, `Measured result: <value>` and `Floor status: met` or `unmet`, and the survivors that stay unkilled; `{repo_check}` passes. The line `Operator answer: <answer>` records the operator answer against that measured result.
