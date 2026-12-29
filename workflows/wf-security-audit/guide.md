# Audit the security of a repository

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-security-audit`.

## When to use it

Use it to find the security holes of a repository that you own, and to fix the ones that the audit proves. It reads the code, the dependencies, the CI files and the full git history.

Use another workflow in these cases:

- You add a feature with 1 new input, permission or secret: `wf-new-feature`. It has its own security review.
- A release candidate needs a go or no-go verdict: `wf-release-readiness`.
- You want to check an outside skill before you add it: `wf-import-skill`.

Do not use it for a system that you do not own, or to attack a live host.

## What you get

- `docs/security/05-verified.md`: 1 list of findings. Each Critical and Important finding is confirmed, dismissed or unverified, with the evidence. The file also has the list of fixes and the secrets that you must rotate.
- The records of the audit in `docs/security/`: the threat model, 2 reviews by models of different vendors, and the check of dependencies, secrets and CI.
- With `fix=yes`: each approved fix with a test that failed before it, and `docs/security/08-retest.md`, the search for a way around each fix.
- With `pentest=yes`: `docs/security/06-pentest.md`, the result of each attack against a local copy.
- With `incident=yes`: `docs/security/09-incident.md`, a draft of the incident record and the rotation list.
- A local run branch with all of this. The run pushes nothing and opens no pull request. You decide at the end if the branch goes to the remote.

No report contains a secret value. A report gives the path, the line and the kind of the secret.

The workflow does not rotate a secret, rewrite the git history, deploy or contact anybody. These steps are yours. It changes no web page, so it has no demo video.

## Before you start

**A run that pushes nothing.** The reports describe holes that are still open. When a run has a remote, horch pushes the run branch each time a task lands, not only at the end. So this workflow runs only in a run with `--no-push`, also for a private repository. The Check of each phase refuses to land a report in a run that can push.

**The request.** Write who can reach the system, what data it holds, and the times and facts of a leak when there was one. Phase 01 asks you when this is absent. Write no secret value in the request.

**A secret that leaked.** Rotate it at its provider now. Do not wait for the audit. Copies of the repository keep the old value, so its removal from the code does not help.

**Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Rust, Godot or Swift package. For another repository, pass the command with `--check`.

**Start.** Give these commands to the orchestrator. Replace `node --test` with your command and the text of `--request` with your request:

```
horch ledger run new security-audit --no-push --check 'node --test'
horch workflow plan wf-security-audit --answer fix=yes --answer pentest=no --answer incident=no --check 'node --test' --request 'Audit this service before it goes on the internet. It holds names and email addresses.' --out ai_docs/plans/security-audit/
horch ledger add-map ai_docs/plans/security-audit/MAP.md
```

To see the plan and write nothing, use `--dry-run` in place of `--out <dir>`. Never use `--skip 01`: the reviews need the map of phase 01.

**Toolchain.** The workflow adds no program. The host needs what the repository needs to build and test.

**Access.** Give no production secret and no production data. Some dependency scanners send your list of packages to an outside host. The workers use such a scanner only when your request permits it. Without that, the audit reads the lock files and lists what it did not check.

**Cost.** The estimate for a small application with `fix=yes` and the other answers `no` is 11 sessions and 45 USD at list price. Each extra round of phase 08 adds about 15 USD: 1 fix, its 3 code reviews and 1 new retest. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

1. **Map first (01).** The threat model names each place where outside input enters. The 3 reviews need this list, or they cover only the code that looks suspicious.
2. **Review 3 times at the same time (02, 03, 04).** The 2 code reviews use models of different vendors, and the second one does not read the first. Dependencies, secrets and CI need other tools, so they have their own phase.
3. **Refute (05).** A new worker tries to prove that each Critical and Important finding is false. You approve fixes only for findings that survive this.
4. **Attack a copy (06).** This phase is optional. It comes before the fixes, because it needs the holes to be open.
5. **Fix, then attack the fixes (07, 08).** Each fix starts with a test that fails. A new reviewer, from another vendor when 1 is available, then looks for a way around them.
6. **Record the incident (09).** This phase needs only the verified list, so it does not wait for the fixes.

## Questions and gates

Answer the 3 questions before the run starts:

- `fix` (default `yes`): say `no` when you want only the report. Phases 07 and 08 and the docs step are then off.
- `pentest` (default `no`): say `yes` when you need proof that an attack works, and the system can run on this host with made-up data.
- `incident` (default `no`): say `yes` when a secret leaked, or when a person possibly used a hole already. Put the times and the facts that you know into the request.

The run stops for you at these gates. They have no time limit and no default answer.

1. **Before phase 06, with `pentest=yes`:** "Do you own this system, and do you authorize a test against the sandbox copy only?" Say yes only when both parts are true. The attack runs against a copy in a temporary folder on this host. It never goes to a live host.
2. **Before phase 07, with `fix=yes`:** "Approve the list of fixes in docs/security/05-verified.md?" Read the list, and the results of phase 06 if it ran. The list also holds each choice that a fix needs, for example a login in the program or at a proxy, with 1 recommended answer. A yes takes the recommendations. To choose differently, say so in your answer. To approve only some fixes, answer with their ids, for example "F1 and F3". You can add a finding that phase 06 proved. The orchestrator must put the ids into its release command, because the worker reads them there: `horch ledger requeue <task> 'approved: F1 and F3'`.

**A number that you did not approve.** A fix or a retest can need a number that the list does not give, for example a second size limit that closes a way around the first one. The run does not stop for it. It takes the recommended number, goes on, and lists it in the last summary and in `docs/security/08-retest.md`. Read that list and change a number that does not fit your service. A choice that lowers security or cannot be undone, for example a less strict limit or a delete of data, is still a question to you.

There is 1 more decision at the end: does the run branch go to the remote? The step `run-pr` opens no pull request, because the run has no remote. The branch holds each report in its history, also a report of a hole that is closed now. Read these 3 facts first:

- The number of open findings, in the last message of phase 08, or of phase 05 with `fix=no`. A finding is open when its fix was not approved or not accepted, and when its secret is not rotated.
- The visibility of the repository: `gh repo view <owner>/<name> --json visibility`. Name the repository, because a clone of a fork can have 2 remotes.
- The version that your users run. A closed finding is still a hole there until you release the fix.

For a public repository, or 1 whose visibility you do not know, the safe answer is to push only when no finding is open. To publish the fixes without the reports, make a new branch from the base branch, and copy only the changed code and tests into it. To push the complete branch:

```
git push origin fleet/security-audit
gh pr create --base main --head fleet/security-audit
```

## When it goes wrong

- **Phase 01 asks for a run with `--no-push`, or a Check says "This run can push its branch".** No report is pushed yet. Tell the orchestrator to close this run with `horch ledger run close --abandon "<reason>"`, make a new run with `--no-push`, and queue the map again. Do not remove this part of the Check.
- **The same Check fails in a run that has `--no-push`.** The Check finds the run by the branch of the worktree. It fails when the worker is not on the branch that `horch ledger worktree new` made, or when the worker runs in the Codex sandbox with another ledger file than the default. Give the task to its other teammate with `horch ledger fallback <task> "<reason>"`.
- **A report has a secret value.** Do not push the branch. A later commit that removes the value does not help, because the old commit keeps it. Tell the orchestrator to keep the run branch local and to make a clean branch without that commit. When the value was pushed, rotate the secret.
- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **You say no to the attack.** Tell the orchestrator to remove the wait of each later ticket with `horch ledger unblock`, and then to cancel phase 06. The findings can still be fixed.
- **The audit confirms no finding.** Do not approve phase 07. Tell the orchestrator to cancel phases 07 and 08. Read what the reports list as not checked before you call the system safe.
- **The 2 code reviews used 1 vendor.** This happens when a vendor is not available and the fallback runs. `docs/security/03-second.md` names its model. Run phase 03 again later when the system holds money or personal data.
- **A fix breaks a client.** Some holes are closed only by a change that clients see. Say no to that fix in the gate, or plan it with `wf-new-feature` and tell the clients first.
- **The retest asks for changes.** horch adds a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` of `docs/security/08-retest.md` first. A yes starts the docs step with these findings open, and queues no fix. To get 1 more fix, tell the orchestrator to add a task for `opus-hardening` with the open lines and a new retest after it, and say yes when that retest accepts.
- **The docs step names an open finding.** The user docs and the changelog must not describe one. Tell the orchestrator which ids are open before the step starts, and read `docs/docs-changes.md` before a push.

## Next workflow

- `wf-release-readiness`: for the verdict on the release that carries the fixes.
- `wf-new-feature`: for a control that needs a new design, for example a login or a rate limit.
- `wf-trust-the-tests`: when the audit found tests that cannot fail.
- `wf-security-audit` again: after a large change to a trust boundary.
