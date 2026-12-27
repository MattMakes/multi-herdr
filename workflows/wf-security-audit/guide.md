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
- A pull request of the run, when the run has a remote.

No report contains a secret value. A report gives the path, the line and the kind of the secret.

The workflow does not rotate a secret, rewrite the git history, deploy or contact anybody. These steps are yours. It changes no web page, so it has no demo video.

## Before you start

**Public or private.** Decide this first. The reports describe holes that can still be open. When a run has a remote, horch pushes the run branch each time a task lands, not only at the end. For a public repository, tell the orchestrator to make the run without a push:

```
horch ledger run new security-audit --no-push
```

To see if a GitHub repository is public, run `gh repo view --json visibility`. As a second guard, phase 01 reads the visibility before its first commit and asks you when the remote is public or its visibility is unknown.

**A secret that leaked.** Rotate it at its provider now. Do not wait for the audit. Copies of the repository keep the old value, so its removal from the code does not help.

**Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Rust, Godot or Swift package. For another repository, pass the command with `--check`:

```
horch workflow plan wf-security-audit --answer fix=yes --answer pentest=no --answer incident=no --check "node --test" --out ai_docs/plans/security-audit/
```

Replace `node --test` with your command. To see the plan and write nothing, use `--dry-run` in place of `--out <dir>`.

**Toolchain.** The workflow adds no program. The host needs what the repository needs to build and test.

**Access.** Give no production secret and no production data. Some dependency scanners send your list of packages to an outside host. The workers use such a scanner only when your request permits it. Without that, the audit reads the lock files and lists what it did not check.

**Cost.** The estimate for a small application with `fix=yes` and the other answers `no` is 11 sessions and 45 USD at list price. Each extra review round adds about 7 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

1. **Map first (01).** The threat model names each place where outside input enters. The 3 reviews need this list, or they cover only the code that looks suspicious.
2. **Review 3 times at the same time (02, 03, 04).** The 2 code reviews use models of different vendors, and the second one does not read the first. Dependencies, secrets and CI need other tools, so they have their own phase.
3. **Refute (05).** A new worker tries to prove that each Critical and Important finding is false. You approve fixes only for findings that survive this.
4. **Attack a copy (06).** This phase is optional. It comes before the fixes, because it needs the holes to be open.
5. **Fix, then attack the fixes (07, 08).** Each fix starts with a test that fails. A new reviewer, from another vendor when 1 is available, then looks for a way around them.
6. **Record the incident (09).** This phase needs only the verified list, so it does not wait for the fixes.

## Questions and gates

Answer the 3 questions before the run starts:

- `fix` (default `yes`): say `no` when you want only the report. Phases 07 and 08 are then off.
- `pentest` (default `no`): say `yes` when you need proof that an attack works, and the system can run on this host with made-up data.
- `incident` (default `no`): say `yes` when a secret leaked, or when a person possibly used a hole already. Put the times and the facts that you know into the request.

The run stops for you at these gates. They have no time limit and no default answer.

1. **Before phase 06, with `pentest=yes`:** "Do you own this system, and do you authorize a test against the sandbox copy only?" Say yes only when both parts are true. The attack runs against a copy in a temporary folder on this host. It never goes to a live host.
2. **Before phase 07, with `fix=yes`:** "Approve the list of fixes in docs/security/05-verified.md?" Read the list, and the results of phase 06 if it ran. To approve only some fixes, answer with their ids, for example "F1 and F3". You can add a finding that phase 06 proved.

There is 1 more decision at the end. Before `run-pr`, the orchestrator reads the visibility of the remote. When the repository is public and a finding is open, it does not push without your approval. A finding is open when its fix was not approved or not accepted, and when its secret is not rotated. The safe answer is to push only after each finding is closed.

A run with `--no-push` makes no pull request. Its result is the local run branch. Push or merge that branch yourself when no finding is open.

## When it goes wrong

- **Phase 01 asks about a public remote.** Nothing is pushed yet. The best answer is to stop this run and plan it again in a run with `--no-push`.
- **A report has a secret value.** Stop the push first. A later commit that removes the value does not help, because the old commit keeps it. Tell the orchestrator to keep the run branch local and to make a clean branch without that commit. When the value was pushed, rotate the secret.
- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **You say no to the attack.** Tell the orchestrator to remove the wait of each later ticket with `horch ledger unblock`, and then to cancel phase 06. The findings can still be fixed.
- **The audit confirms no finding.** Do not approve phase 07. Tell the orchestrator to cancel phases 07 and 08. Read what the reports list as not checked before you call the system safe.
- **The 2 code reviews used 1 vendor.** This happens when a vendor is not available and the fallback runs. `docs/security/03-second.md` names its model. Run phase 03 again later when the system holds money or personal data.
- **A fix breaks a client.** Some holes are closed only by a change that clients see. Say no to that fix in the gate, or plan it with `wf-new-feature` and tell the clients first.
- **The retest asks for changes.** horch adds a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks you. Read the open lines `- [ ]` of `docs/security/08-retest.md` before you say yes.
- **Only a report was made, and the docs ticket has nothing to do.** Tell the orchestrator to cancel it. The user docs and the changelog must not describe an open finding.

## Next workflow

- `wf-release-readiness`: for the verdict on the release that carries the fixes.
- `wf-new-feature`: for a control that needs a new design, for example a login or a rate limit.
- `wf-trust-the-tests`: when the audit found tests that cannot fail.
- `wf-security-audit` again: after a large change to a trust boundary.
