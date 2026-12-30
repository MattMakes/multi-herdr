---
name: wf-trust-the-tests
description: "Use when a team must know that its test suite catches real faults before it leans on it: before a refactor, a rewrite or a release, or when coverage is high and bugs still escape. A 4-phase workflow: audit the oracles, run mutation tests, pin the survivors, then set a regression floor."
---

# Workflow: trust the tests

This workflow proves that the test suite of a repository can catch a fault,
then raises it until it does. A green suite proves only that the code ran. A
suite is trusted when a change to the production code makes a test fail
through a failure mode that the test checks for.

`horch workflow show wf-trust-the-tests` prints the guide, the intake
questions and the phases. This file says when to use the workflow, how the
orchestrator runs it, and the rules that hold in every phase.

## When to use

- A refactor, a rewrite or a dependency upgrade will rely on the suite to
  show that behavior did not change.
- Coverage is high, and defects still reach users.
- A release needs a stated regression floor: the faults the suite is known
  to catch, and the ones it is known to miss.
- A team inherits a suite and does not know which tests check anything.

Do not use it to write the first tests of an untested module. Pin that module
with characterization tests first, then run this workflow on it.

## Phases

| Id | Phase | Output |
|---|---|---|
| 01 | Audit test oracles and harness truth | `docs/testing/01-oracle-audit.md` |
| 02 | Run mutation tests and triage survivors | `docs/testing/02-mutants.md` |
| 03 | Pin surviving behavior with characterization and property tests | `docs/testing/03-hardening.md` and new tests |
| 04 | Verify final suite and mutation floor | `docs/TESTING.md` |

The phases run in order. Inside phase 04, after the rerun, the operator
accepts the mutants that stay unkilled and the measured floor before the
workflow closes, as step 3 below says.

## How the orchestrator runs it

1. Answer each question under `## Questions` of
   `horch workflow show wf-trust-the-tests` from the repository. Send a
   question that the repository cannot answer to the operator. The plan needs
   an answer to every question without a default.
2. Plan the phases. Run `horch workflow plan wf-trust-the-tests --answer
   '<question>=<text>' --check '<cmd>' --dry-run`, with 1 `--answer` for each
   question, where `<cmd>` is the test command from intake. Then replace
   `--dry-run` with `--request @<file> --out <dir>`, where `<file>` holds the
   request of the operator, word for word. It writes `MAP.md` and 1 ticket
   per phase. Each ticket holds the persona, the skills, the check and the
   brief of its phase.
3. After phase 04 writes `docs/TESTING.md`, ask the operator to accept the
   survivors that stay unkilled and the measured result against the agreed
   floor. Record the answer in `docs/TESTING.md` as `Operator answer: <answer>`.
   Exception: when the first round leaves an open line, phase 04 does not
   ask. It writes `Operator answer: not asked`, and phase 03 gets a fix.

## Rules for every phase

- A test counts as a check only when it fails on a fault through a failure
  mode it intends: an assertion about the result, or an error or crash that
  the test expects. Track an unrelated crash or timeout of the harness as its
  own finding, not as a kill.
- Take each expected value from a specification, a contract or a computation
  by hand. Never copy the current output into a test, and never accept a
  snapshot in bulk.
- Give a flaky test no verdict. Report it as its own finding.
- Do not delete a test unless the ticket says so. Record a test that checks
  nothing, and the decision for it.
- Do not change production behavior to kill a mutant. A surviving mutant
  that exposes a bug is listed in the report with its input and both outputs,
  or covered by an expected-failure test that names that row. Never assert
  the buggy output as correct.
- Each phase writes its artifact, even when it finds nothing. "0 findings"
  with the scope that was examined is a result.
- A worker that needs a decision sends a question to the orchestrator and
  continues its independent work. No phase waits for a person in chat.

## Outputs

- `docs/testing/01-oracle-audit.md`: 1 row for each test finding, with the
  kind, the evidence and the decision.
- `docs/testing/02-mutants.md`: the mutation run, its scope, its score, and
  1 row for each survivor with its triage.
- `docs/testing/03-hardening.md`: each new test and the survivor or finding
  that it kills.
- `docs/TESTING.md`: the test command, the mutation inputs, the agreed floor,
  the measured result and its status, the survivors, and the operator answer.
