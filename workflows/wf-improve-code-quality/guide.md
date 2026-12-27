# Improve the code quality

## When to use it

Use it for a code base with few or no tests, often a prototype, when people are scared to edit it or when it must become ready for production.

Do not use it for an old system with a known list of debt. `wf-remove-technical-debt` is for that.

## What you get

- Tests that pin what the code does today, and a ranked list of hotspots.
- Readable hotspots, named refactorings and fewer shallow modules.
- An automated check for each layer rule.
- Rules against new debt, each backed by a lint or a CI check.
- Timeouts, safe retries and health checks for each outside call.
- A sizing of the real load.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools that build and test your project.
- Access: a check command that runs on this host. Each phase runs it.
- Cost: 8 tickets, or 9 with a data store. Each one changes code.

## The phases

Nothing changes before the tests hold the present behavior, because a refactoring without them is a guess. The structural work then runs in 1 line, from names to modules to layers, because each step moves code that the next one reads. The habits and the resilience work do not depend on that line and wait only for the tests. The load and the data layer come after the layers are clear.

Run `horch workflow show wf-improve-code-quality` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the purpose and the risk, the important modules, the tests, the stack, the live volume, the outside services and the modules in scope.

Answer yes to `data_store` when the application stores data. A phase then looks for writes that 2 requests can corrupt.

The same question guards the first 3 pieces of work after the tests: do you approve the safety net and the order of the hotspots? Look at the test map before you answer, because it shows what is not pinned.

## When it goes wrong

- The present behavior is wrong: pin it as it is and add a row to the debt list. Do not repair it in a structural commit.
- The code cannot be tested without a change: the first phase uses seams, which are small edits that let a test in.
- A finding is outside the pinned code: log it. The readability phase changes only what the tests hold.

## Next workflow

- `wf-trust-the-tests` to prove that the new tests catch faults.
- `wf-architecture-optimization` when speed is the next problem.
- `wf-release-readiness` before the first production release.
