# Judge a release candidate

This guide is for the operator who must decide if a release ships. After the run, you have 1 verdict for 1 commit, with the evidence for it.

For the questions, phases, teammates and outputs, run `horch workflow show wf-release-readiness`.

## When to use it

Use it when a release candidate exists and you need a go or no-go verdict before it ships. It is most useful when the release has a data migration, a config change, a new dependency or a new entry point.

Use another workflow in these cases:

- You only want to know if the tests can be trusted: `wf-trust-the-tests`.
- You already know that the code needs repair: `wf-improve-code-quality`.
- You want the security holes of the whole repository found and fixed: `wf-security-audit`.

This workflow repairs no code. It reports faults and edits only documents.

## What you get

All reports are in `docs/release/`:

- `05-verdict.md`: go or no-go for 1 commit, the result of each check, the status of each promised change, the open findings and the rollout plan. Read this file first.
- `01-spec-audit.md`: each promised change as done, partial or missing, with evidence.
- `02-security.md`: a review of each trust boundary that changed.
- `03-rollout.md`: the rollout steps, the signals to watch, and the rollback steps with the data that they cannot restore.
- `04-docs-check.md`: each corrected document, and the result of each documented command.

The run also corrects the user docs, the changelog and the migration guide. When the repository has a remote, you get a pull request with these documents and the reports. The pull request is not the release, and it opens after a no-go too. Do not merge it after a no-go when a merge publishes a release in your repository.

The workflow does not merge, tag, publish or deploy. These steps are yours.

## Before you start

- **Branch.** The run judges the branch that it starts from. Check out a branch at the candidate, or name one with `--base` when the run is made. When the candidate is a tag, make a branch from it, for example `git switch -c release/1.1 v1.1.0`, and push that branch: the pull request goes into it, and a pull request cannot go into a tag. Do not add other work to the branch during the run.
- **Promised changes.** Give the list of what the release must contain: a spec, a list of issues or a release note. Without it, the audit has nothing to compare the candidate with, and phase 01 stops with a question. Phase 04 never changes this list.
- **Check command.** The repository needs 1 command that runs its tests. horch finds it for a Cargo, Godot or Swift package. For another repository, pass `--check '<your test command>'` to the plan. The run needs the same command, because the run gate stops without it.
- **Toolchain.** The workflow adds no program. The host needs the tools that build and test the candidate.
- **Access.** No production password is necessary. The run reads the code, and does not deploy it.
- **Privacy.** When the repository has a remote, horch pushes the reports each time a phase lands, and not only at the end. The security report can name an open hole. When people outside your team can read the remote, tell the orchestrator to make the run with `--no-push`. You then get no pull request, and the doc edits stay on the run branch until you merge it. In a run with a remote, phase 02 asks who can read it before it commits an open finding. When outsiders can, the report has only the id and the severity, and the orchestrator gives you the path of the details.
- **Automatic merge.** When you started the fleet with `horch fleet --auto-merge`, horch can merge the pull request after a no-go, because the verdict is not a condition of the merge. Start the fleet without that flag for this workflow.
- **Cost.** The estimate for a small release is 8 agent sessions and 31 USD at list price. It comes from the price of earlier sessions, not from a run of this workflow.

Give the orchestrator your request, and it asks you the questions and does the next steps for you. To do them yourself, write the request to a file, for example `request.txt`, and look at the plan first. This command writes nothing:

```
horch workflow plan wf-release-readiness \
  --answer release='1.1, base v1.0.0, candidate v1.1.0' \
  --answer promised_changes='docs/release-1.1.md' \
  --answer test_command='node --test, it passes' \
  --answer trust_boundaries='GET /health is new' \
  --answer data_and_config='none' \
  --answer rollout='replace and restart, roll back to v1.0.0' \
  --answer documents='README.md' \
  --check 'node --test' --dry-run
```

To write `MAP.md`, `request.md` and the tickets, replace `--dry-run` with `--request @request.txt --out ai_docs/plans/my-release/`. The command starts nothing. Then make the run and queue the map:

```
horch ledger run new my-release --base release/1.1 --check 'node --test'
horch ledger add-map ai_docs/plans/my-release/MAP.md
```

Add `--no-push` to the first command to keep the run on this host. Then tell the orchestrator to start the run.

## The phases

1. **Three reviews at the same time (01, 02, 03).** The audit of the promises, the security review and the rollout review read the same candidate. None of them needs the result of another one. Each item starts as "needs work" and changes only with evidence.
2. **The documents (04).** They wait for the reviews, because a document must not describe a change that is missing. This is the only phase that changes files of the project, so it gets a full review before it lands.
3. **The verdict (05).** It comes last, because the doc edits make a new commit. The verdict is for that commit, and the checks run on it again.

After the verdict, the run gate runs the check command 1 more time, and the pull request opens.

## Questions and gates

The run has 7 questions, and each one needs an answer: the release and its refs, the promised changes, the test command, the changed trust boundaries, the data and config changes, the rollout, and the place of the documents. Write "none" or "not known" when that is true. The refs and the list of promised changes must exist. The security review compares the 2 refs itself, so it can find a boundary that you forgot.

No phase waits at a gate before it starts. A phase asks you when it cannot continue without you: phase 01 when the branch is not the candidate, phase 02 when a finding is open and the run has a remote, and phase 05 when only `major` findings without an owner and a date stand against a go.

You decide on the release 1 time, inside phase 05, and only when the verdict is go. The orchestrator sends you the commit, the open findings and the rollout plan. Answer `approve <SHA>`, or `reject <SHA>` with your reason. The phase waits for your answer. Look at these points before you approve:

- Does each `major` finding have the owner and the date that you gave?
- Can you do the rollback, and can you lose the data that it cannot restore?
- Do you know the signals to watch, and who watches them?

Your approval is for that commit. A later commit that changes a file outside `docs/release/` voids it. A squash merge makes a new commit too, so tag the approved commit, or compare the files of the 2 commits before you ship.

## When it goes wrong

- **The verdict is no-go.** This is a correct result, and not a failed run. Each reason is a line that starts with `- [ ]` in `docs/release/05-verdict.md`. Correct them in a new run, for example with `wf-bug-fix` or `wf-new-feature`, and then ask for a new verdict.
- **A promised change is missing.** Build it, or take the promise back. To take it back, tell the orchestrator before phase 05 ends, and phase 05 writes your words into the verdict. Correct the list of promised changes after the run, because a change of the branch during the run makes a new candidate.
- **The check command fails on the candidate.** The verdict is no-go, and phase 04 cannot land, because its check is red. When you know this before the start, add `--skip 04` to the plan. When phase 01 finds it, tell the orchestrator to cancel the task of phase 04 and to release phase 05 with `horch ledger unblock <task of phase 05> --from <task of phase 04>`. Do not skip 04 for another reason: a verdict without the report of a phase is always no-go. The run gate is then red too, so no pull request opens. Do not let the orchestrator repair the candidate in this run. Read the verdict, then close the run with `horch ledger run close --abandon "no-go"`. The reports stay on the run branch.
- **The run gate is red after a go.** The check passed in phase 05 and fails now. Do not ship. Find out if a test is not stable, then ask for a new verdict.
- **The check of phase 05 fails on the candidate ref.** A file outside `docs/release/` differs between the commit in the verdict and the run branch. The usual cause is a verdict for the tag, which does not have the doc edits of phase 04. The phase judges the newer commit again, and you approve that one.
- **A migration cannot run backward.** The rollback plan names the data that it cannot restore. Decide on that before you approve.
- **The candidate changes during the run.** The reviews are then about old code. Tell the orchestrator to stop the run, and start a new one from the new candidate.
- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **`plan` says that outputs exist already.** They are the reports of an earlier release. Run the commands that the message prints, and plan again.

The reports are on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/my-release`. This command prints the verdict:

```
git show fleet/my-release:docs/release/05-verdict.md
```

## Next workflow

- `wf-bug-fix` or `wf-new-feature` for a reason of a no-go.
- `wf-security-audit` when the security review finds more than this release can close.
- `wf-improve-code-quality` or `wf-remove-technical-debt` when the findings come from the state of the code.
- `wf-trust-the-tests` when the audit finds tests that cannot fail.
