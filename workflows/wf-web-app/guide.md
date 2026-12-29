# Build a web application

This workflow builds a new web application, from settled requirements to a release candidate. This guide is for the operator who starts the run. `horch workflow show wf-web-app` prints the questions, the phases, the teammates and the outputs.

## When to use it

- The app does not exist yet. The folder can be empty.
- People use the product in a browser.
- You know that people want it, or you decided to build it in any case.

Use another workflow in these cases:

- Nobody has checked that people want the product: `wf-create-app`. It tests the idea before it builds.
- The app exists, and you add 1 capability: `wf-new-feature`.
- The app exists, and only its look changes: `wf-redesign`.
- You want a promotional site or a landing page: `wf-create-website`.
- Other programs call the product, and it has no pages: `wf-backend-service`.
- The product is a native app for an Apple platform: `wf-apple-app`.

## What you get

- The app, with a command that starts it, a command that checks it and a command for its browser tests.
- Design tokens and a component kit in code.
- The records of the work in `docs/app/`: flows, direction, architecture, data model, tickets, and the reports on security, accessibility, speed and tests.
- `docs/app/14-finish.md`, the last review, with its verdict, its score and what it would cut.
- `docs/release-check.md`, with the migration order, the rollback steps and the open risks.
- A demo video, when you do not refuse it. `docs/demo/README.md` gives its path and length.
- The user docs, and a pull request when the repository has a remote.

The workflow does not merge, deploy or publish the app, and it buys nothing.

## Before you start

**Request.** Say who uses the app, what they do with it, and what is not in the first version. Name each label, address or variable that must have an exact name.

**A PRD that you already have.** Name its path in the request, or put it as `prd.md` into the folder of the plan. The skill `grill` writes `prd.md` and `brief.md`. When they are in another folder, name the absolute path of each one. The workflow keeps the statements of these files, adds only what is absent, and does not change them.

**Repository.** The project is a git repository with 1 or more commits. In an empty folder, run `git init` and make 1 commit first.

**Check command.** The build needs 1 command that runs the tests. For an empty folder, pass `--check 'sh scripts/check.sh'`, and phase 07 writes that file. For a repository that has a check, pass its command. It must pass now.

**Toolchain.** The host needs `node` and Chrome for the browser tools, `ui-prop-tester` for phase 13, and `ffmpeg` and `python3` for the demo step. To see which program is absent, run `horch workflow check wf-web-app --tools`. Your app also needs the tools of its own language and store.

Install `ui-prop-tester` before you start when it is absent, because without it the run stops near its end. The message gives the install command. Run that command in a checkout of multi-herdr.

**Access.** No phase needs a production secret, a paid service or data of real people. A worker asks you before it chooses an outside service.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, and not only at the end. The branch has the security report, also with findings that are still open. When other people must not read it, tell the orchestrator to start the run with `--no-push`.

**Cost.** This is a long run. The estimate for an app with 1 list, 3 actions and SQLite is 35 sessions and 114 USD at list price, with no fix round. Each fix round adds 13 to 16 USD, because the fix gets a full code review. A larger app has more build tickets and costs more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** Look at the plan first. This command writes nothing:

```
horch workflow plan wf-web-app --answer product_known=yes --answer login=no --answer store=yes --answer realtime=no --check 'sh scripts/check.sh' --dry-run
```

This command writes `MAP.md`, `request.md` and the tickets, and starts nothing:

```
horch workflow plan wf-web-app --request '<what the app does>' --answer product_known=yes --answer login=no --answer store=yes --answer realtime=no --check 'sh scripts/check.sh' --out ai_docs/plans/my-app/
```

Replace `my-app` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to make the run with the same check command, because the last gate of the run uses it, and to queue `ai_docs/plans/my-app/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The order puts the decisions that are expensive to change first, and the proof last.

1. **Decide what the app does (01, 02).** The flows hold the numbered criteria that each later phase proves. When you have no settled scope, a product phase writes it first.
2. **Decide how it looks and how it works (03, 04, 05).** The direction and the architecture both follow from the flows, so they run at the same time. The data model needs the architecture.
3. **Prepare the build (06, 07).** Phase 07 writes the first code: the skeleton, the check command and the component kit. It runs before the slices, so that no 2 builders make the same button. The tickets do not wait for it, but horch runs a phase that changes code alone. So the tickets are written before or after phase 07, and not beside it.
4. **Build (08).** The first ticket is the main flow from the page to the data. It shows a wrong architecture early. The other slices follow in parallel.
5. **Harden (09, 10, 11, 12).** The security review changes no code, so it can come before, between or after the other 3. It names the commit that it attacked, and phase 13 attacks each later change again. Accessibility, speed and logging change the code one after the other. Accessibility comes before speed, because its fixes change the pages that are measured.
6. **Prove and judge (13, 14).** The browser tests come after all code changes, and repeat the earlier checks on the files that changed since. The last review is by a teammate who built nothing.

The user docs, the release check and the demo close the work.

## Questions and gates

Answer 4 questions before the run starts. Without an answer, the plan uses `product_known=yes`, `login=no`, `store=yes` and `realtime=no`.

- `product_known`: say `yes` when your request or your PRD names the users, their job and the scope. With `no`, a product phase settles them with you first.
- `login`: say `yes` when a person needs an account or a password. With `no`, each person who can reach the address can use the app. Read what the architecture says about that.
- `store`: say `yes` when the app keeps data on a server that must survive a restart. With `no`, the data model phase and the phase for logs, metrics and alerts are off. Accounts that the app keeps are such data too. Use `login=yes` with `store=no` only when another service keeps the accounts.
- `realtime`: say `yes` only when a change must show on another open page with no reload. It makes the build and the tests larger.

The run stops at these gates:

- **Before the kit (07)**, you approve the direction and the architecture. Read `docs/app/03-direction.md` and `docs/app/04-architecture.md`. Read `docs/app/02-flows.md` too, because the question does not name it, and all later work must meet its criteria. In the architecture, look at the store, the packages, the speed budget and who can reach the app.
- **Before the build (08)**, you approve the tickets. Read `docs/app/tickets/MAP.md`. When the app has a store, also read `docs/app/05-data-model.md`. This is the last cheap moment to change a criterion or the data.
- **Before the demo**, horch asks "Create a demo video of the changes?". With no answer in 30 seconds, the answer is yes.

The first 2 gates have no time limit and no default answer. The files to read are on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/my-app`. This command prints 1 file:

```
git show fleet/my-app:docs/app/03-direction.md
```

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **`plan` says that outputs exist already.** They are the reports of an earlier run. Run the commands that the message prints, and plan again.
- **An answer was wrong.** Phase 02 compares your answers with the requirements and asks you about a difference. Tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder, and queues the new map.
- **A worker cannot open your PRD.** It asks you for the path. A worker sees only the committed files of the repository, so give the absolute path of a file that is not in git.
- **You do not approve the direction or the architecture.** Say what must change. The kit does not start. The data model and the tickets can be written already, because they do not wait for this gate. Tell the orchestrator to correct them too.
- **You do not approve the tickets.** Say what must change. The build does not start, and the orchestrator queues a correction.
- **horch refuses the ticket map.** A ticket names a teammate outside the team of the build phase, or has no check. The orchestrator queues a correction for the ticket writer.
- **A criterion or a contract is wrong during the build.** Tell the orchestrator to stop the tickets that use it. Correct `docs/app/02-flows.md` or `docs/app/04-architecture.md` first, then the tickets, and approve them again.
- **The app does not meet its speed budget.** Phase 11 asks you with the numbers. Accept another budget, or name what the app can lose.
- **The random walk cannot start.** The program `ui-prop-tester` is not on this host. Phase 13 asks you to install it, with the command of "Before you start".
- **A review asks about a finding that no change of the app can close.** Accept the risk, or change the criterion or the contract. A fix round cannot decide that.
- **A review needs a size or rate limit that nobody agreed on.** The run does not stop. It uses the recommended limit, and lists it in `docs/app/09-security.md` or `docs/app/13-tests.md` and in the summary of that phase. Change a limit that does not fit your app. A choice that lowers security, cannot be undone, or changes something that you approved is still a question to you.
- **A review or the tests ask for changes.** horch queues a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` of the report first. A yes starts the next phase with these findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.
- **The last review says HOLD for something that you do not want.** Tell the orchestrator that it is out of scope. The next review then writes it as a note.

## Next workflow

- `wf-release-readiness` before the first release.
- `wf-security-audit` when the app holds personal data or money.
- `wf-new-feature` for the next capability.
- `wf-improve-app` when real people use the app and find it awkward.
- `wf-performance-fix` when a page is slow with real data.
