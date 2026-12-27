# Remove technical debt

## When to use it

Use it for an old production system that people are afraid to change, when work on features must go on, or when somebody proposes a rewrite.

Do not use it for a young code base with few tests. `wf-improve-code-quality` is for that.

## What you get

- A safety net of tests and a ranked list of debt.
- Refactored hotspots, with 1 named refactoring in each commit.
- Fewer dead paths and shallow modules.
- An automated check for each layer rule.
- A debt budget that a lint or a CI check enforces.
- Timeouts and bounded retries for each external call.

The behavior of the system stays the same.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools that build and test the system.
- Access: the git history, because the churn of the last 90 days shows where debt costs most.
- Cost: 7 tickets, or 8 with the split into contexts.

## The phases

The tests come first, and no structural change starts before you saw them. The structural work runs in 1 line, from named refactorings to boundaries, because each step reads the code that the one before it moved. The debt habits and the external calls need only the tests, so they run beside that line. The split into contexts comes last, when the boundaries show where the real lines are.

Run `horch workflow show wf-remove-technical-debt` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the worst recent failure, the files with the most churn, the tests, the stack, the external services, the limits on a rewrite or a split, and the modules in scope.

Answer yes to `contexts_entangled` only when domain boundaries are entangled across teams or modules. The result is a strategy document, and nothing is built from it without your approval.

You approve the safety net and the order of the debt before the first refactoring. With the split, you also approve its start.

## When it goes wrong

- A test shows a real bug: add a row to the debt list. A bug fix does not go into a structural commit.
- The hotspots change while the team ships features: agree the modules in scope, and freeze the rest for this run.
- The debt comes back: check that each rule of the budget has a lint or a CI check. A rule with no check does not hold.

## Next workflow

- `wf-trust-the-tests` when faults still escape the safety net.
- `wf-architecture-optimization` when the cleaner system is still slow.
