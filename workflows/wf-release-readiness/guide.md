# Judge a release candidate

## When to use it

Use it when a release candidate exists and you need a go or no-go verdict before it ships.

Do not use it to repair a release. The workflow reports faults and edits only documents.

## What you get

- A status for each promised change: done, partial or missing, with evidence.
- A security review of each trust boundary that changed.
- A rollout plan and a rollback plan, with their limits.
- User docs, a changelog and a migration guide that match the candidate.
- 1 verdict for 1 commit, with the result of each check.

The workflow does not merge, tag or publish.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools that build and test the candidate.
- Access: the base ref, the candidate ref and the list of promised changes.
- Cost: 5 tickets. The first 3 run at the same time.

## The phases

The audit against the promises, the security review and the rollout review read the same candidate and do not need each other, so they run side by side. The documents wait for them, because a document must not describe a change that the audit marked as missing. The verdict comes last and fixes 1 commit. Each item starts at needs work and moves only with evidence.

Run `horch workflow show wf-release-readiness` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the release and its refs, the promised changes, the test command, the changed trust boundaries, the data and config changes, the rollout and the place of the documents.

No phase waits at a gate before it starts. The last phase sends you a go verdict with its commit, and you approve that commit or reject it. A new commit voids the approval.

## When it goes wrong

- A blocker is open, or a mandatory check did not finish: the verdict is no-go. This is a correct result and not a failed run.
- The candidate moved after the reviews: the last phase lists the changed files and runs the affected evidence again.
- A migration cannot run backward: the rollback plan names the data that it cannot restore. Decide on that before you approve.

## Next workflow

- `wf-improve-code-quality` or `wf-remove-technical-debt` when the blockers come from the state of the code.
- `wf-trust-the-tests` when the audit finds tests that cannot fail.
