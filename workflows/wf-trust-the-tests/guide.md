# Trust the tests

## When to use it

Use it when you must know that a test suite catches real faults: before a refactor, a rewrite or a release, or when coverage is high and faults still escape.

Do not use it for a project with few or no tests. `wf-improve-code-quality` writes them first.

## What you get

- A list of the tests that cannot fail, with the reason for each.
- The result of a mutation run, with a decision for each mutant that survived.
- New and repaired tests, each proved by a fault that it catches.
- A floor for the mutation result, with your answer to the measured value.

No production file changes.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the test command and, where one exists for your stack, a mutation tool. Without a tool the worker changes the code by hand and reverts it.
- Access: a branch where the test command passes.
- Cost: 4 tickets, one after the other. A mutation run can take long, so agree a time limit.

## The phases

The audit comes before the mutation run, because a harness that skips tests makes each later number wrong. The mutation run then shows which faults nobody notices. The new tests answer those survivors and the audit. The last phase repeats the run with the same scope and settings, so that the 2 results can be compared.

Run `horch workflow show wf-trust-the-tests` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the test command, the modules, the mutation tool and its time limit, the faults that escaped, the flaky tests and the floor.

No phase waits at a gate before it starts. In the last phase the orchestrator shows you the measured result, the floor and the survivors that stay, and records your answer. Only you change the floor.

## When it goes wrong

- A test is flaky: it gets its own finding and no verdict. Repair it before you count it.
- A survivor shows a real bug: it gets a fix ticket. No test states the wrong output as correct.
- The result is below the floor: the status is unmet. Add tests, or accept the value as the operator.
- The mutation run takes too long: reduce the scope, and use the same scope in both runs.

## Next workflow

- `wf-remove-technical-debt` or `wf-improve-code-quality` when the suite is ready to protect a change.
- `wf-release-readiness` before a release.
