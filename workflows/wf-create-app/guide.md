# Create an application

This workflow takes an idea that nobody has tested to a first release that is built, reviewed and proved. This guide is for the operator who starts the run. `horch workflow show wf-create-app` prints the questions, the phases, the teammates and the outputs.

## When to use it

- You have an idea for a new application, and you do not know yet if people want it.
- You can show a prototype to real people, or you can find such people.

Use another workflow in these cases:

- The users, their job and the scope are settled, and the product is a web app: `wf-web-app`. For a native Apple app: `wf-apple-app`.
- The question is only if people want the idea, and you do not want to build it yet: `wf-product-discovery`.
- The application exists and has users: `wf-improve-app`.
- Only the structure is open, and demand is settled: `wf-design-code-architecture`.
- The product is a promotional site: `wf-create-website`.

## What you get

- The riskiest belief behind the idea, with an experiment, a pass threshold and a verdict.
- A prototype of the core flow, and the verdict of real user sessions.
- Version 1 of the application, with a command that starts it, a command that checks it and a command for its browser or simulator tests.
- The records of the work in `docs/`: the requirements, the design, the architecture, the vocabulary, the load estimate, the scope and the hidden complexity.
- The reports on security and on the pages in `docs/app/`.
- `docs/app/16-acceptance.md`, the last review: the proof of each requirement, and a rollback that was rehearsed.
- `docs/release-check.md`, with the migration order, the rollback steps and the open risks.
- A demo video, when the product has pages and you do not refuse it. `docs/demo/README.md` gives its path and length.
- The user docs, and a pull request when the repository has a remote.

The workflow does not merge, deploy or publish the application, and it buys nothing.

## Before you start

**Request.** Say who uses the application and what they do with it. Name each label, address or variable that must have an exact name.

**People.** No worker acts as a user or contacts anyone. You run the experiment and the sessions, and you bring the results.

**Repository.** The project is a git repository with 1 or more commits. In an empty folder, run `git init` and make 1 commit first.

**Check command.** The build needs 1 command that runs the tests. For an empty folder, pass `--check 'sh scripts/check.sh'`, and phase 06 writes that file. For a repository that has a check, pass its command. It must pass now.

**Toolchain.** The first 5 phases need no program. With `web_ui=yes`, the host needs `node`, Chrome, `ffmpeg` and `python3` for the browser tools and the demo step. With `apple_client=yes`, it needs Xcode and a simulator. Your application also needs the tools of its own language and store.

Phase 16 needs `ui-prop-tester` for pages and for terminal programs. Without it, the run stops near its end.

To see which program is absent, run `horch workflow check wf-create-app --tools` in the folder of the project. It checks the programs for `web_ui=yes`, and it does not look for Xcode. For `ui-prop-tester` it also prints the command that installs it. Run that command in a checkout of multi-herdr.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, and not only at the end. The branch has your session notes and the security report, also with findings that are still open. Take names and contact data out of the notes before you hand them over. When other people must not read the branch, tell the orchestrator to start the run with `--no-push`.

**Cost.** This is a long run. The estimate for a shared list with 3 actions on 1 page is 34 sessions and 113 USD at list price, with no fix round. Each fix round adds 13 to 16 USD, because the fix gets a full code review. More tickets or a native client cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow. The time between the first phases depends on your users and not on the fleet.

**Start.** Write your request to a file, for example `request.txt`. This command writes `MAP.md`, `request.md` and the tickets, and starts nothing:

```
horch workflow plan wf-create-app --request @request.txt \
  --answer idea='<the idea, and the belief that kills it>' \
  --answer observed_behavior='<what people did, or: a hunch>' \
  --answer project_kind='<weekend experiment, funded build or forming team>' \
  --answer apple_platforms='<none, or the platforms>' \
  --answer test_users='<who you can reach>' \
  --answer expected_load='<daily users, actions for each, requests for each action>' \
  --answer repository='<which repository, and who decides on a release>' \
  --answer apple_client=no --answer web_ui=yes \
  --check 'sh scripts/check.sh' --out ai_docs/plans/my-app/
```

Replace `my-app` with a short name for the run. To look at the plan first, put `--dry-run` in place of `--out ai_docs/plans/my-app/`. Do not pass `--scope`, because phase 06 also writes files in the root of the project. Then tell the orchestrator to make the run with the same check command, because the last gate of the run uses it, and to queue `ai_docs/plans/my-app/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The cheap questions come first, and the proof comes last.

1. **Test the idea (01, 02, 03).** An idea that nobody wants stops before the architecture. A flow that confuses people stops before the build.
2. **Decide the structure (04, 05).** Layers and names are expensive to change later, so they come before the first code.
3. **Build 1 thin slice and measure (06, 07, 08, 09).** The slice goes through each layer and shows a wrong architecture early. Phase 07 then audits its tests. The load estimate needs only the vocabulary, so it does not wait for the slice. The Apple pass comes after the slice, because it reviews real screens.
4. **Cut the scope (10, 11).** The time budget decides what version 1 has. The cut comes here, when the slice, the estimate and the Apple pass show the real cost. A sweep then looks for structure that makes the rest expensive.
5. **Build the rest (12, 13).** The tickets become slices that several builders make in parallel.
6. **Prove and judge (14, 15, 16).** The security review and the review of the pages change no code, so they can run at the same time. The last phase proves each requirement in the running product, attacks each later change again and rehearses the rollback.

The user docs, the release check and the demo close the work.

## Questions and gates

The workflow asks for the idea, the observed behavior behind it, the kind of project, the Apple platforms, the test users, the expected load and the repository. These 7 have no default. 2 answers switch phases on or off:

- `apple_client`, default `no`: say `yes` only when a client for iPhone, iPad or Mac ships. It adds phase 09. A platform in `apple_platforms` does not switch phase 09 on. When the 2 answers do not agree, phase 01 asks you.
- `web_ui`, default `yes`: say `yes` when people use the product on pages in a browser. With `no`, the review of the pages (15) and the demo are off.

The run stops at these gates:

- **Before the prototype (02)**, you confirm the problem, the riskiest belief and the scope. You also say that the experiment passed, or that you had evidence before the run. Run the experiment first.
- **Before the session verdict (03)**, you bring the notes of real sessions on the prototype.
- **Before the architecture (04)**, you confirm the verdict of the experiment again. This is the last stop before the expensive work.
- **Before the build (13)**, you approve the scope and the tickets. Read `docs/STRATEGY.md` and `docs/app/tickets/MAP.md`. Read `docs/app/08-scale.md` too, because it chooses the storage. This is the last cheap moment to change a requirement.
- **Before the demo**, horch asks "Create a demo video of the changes?". With no answer in 30 seconds, the answer is yes.

The first 4 gates have no time limit and no default answer.

To bring a result or notes, write them to a file and give the orchestrator its absolute path with your yes. The worker copies them into `docs/EXPERIMENTS.md`.

The files to read are on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/my-app`. This command prints 1 file:

```
git show fleet/my-app:docs/STRATEGY.md
```

Skip the prototype and its verdict only together, with `--skip 02,03`, and only when real users already tested the core flow. Before you plan, commit a `docs/DESIGN.md` with the flow and with each screen: its text, the names of its controls, and its empty, loading, error and full state. Phases 06, 12 and 15 read it, and with this flag no phase writes it. The gate before phase 04 then also asks the questions of the gates of 02 and 03. Say yes when you have the notes of the earlier sessions. Never skip the first phase while the idea has no behavioral evidence.

## When it goes wrong

- **The experiment fails.** Do not open the gate. Tell the orchestrator what changes in the idea. It queues a new task for phase 01, because horch does not queue a complete task again, and the gate of phase 02 then waits for the new result.
- **The sessions say rework, or send you back to the experiment.** Phase 03 asks and does not finish. Tell the orchestrator to hold that task with `horch ledger hold` and to queue a new task that repairs the prototype, or the idea first. Then hold new sessions, and give the new notes when you release the task.
- **No users are available.** The gate stays closed. Notes that a worker invented are not evidence.
- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **`plan` says that outputs exist already.** They are the reports of an earlier run. Run the commands that the message prints, and plan again. To keep a file that you want to continue, such as `docs/PRODUCT.md`, pass `--keep-report <path>`.
- **An answer was wrong.** Tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder with `--skip` for each complete phase, and queues the new map. `plan` leaves the documents of a skipped phase out of the new tickets, so tell the orchestrator to add their paths to step 1 of each ticket first. The first new ticket asks the questions of the skipped gates again.
- **You do not approve the scope or the tickets.** Say what must change. The build does not start, and the orchestrator queues a correction.
- **horch refuses the ticket map.** A ticket names a teammate outside the team of the build phase, or has no check. The orchestrator queues a correction for the ticket writer.
- **A requirement is wrong during the build.** Tell the orchestrator to stop the tickets that use it. Correct `docs/PRODUCT.md` first, then the tickets, and approve them again.
- **The random walk cannot start.** The program `ui-prop-tester` is not on this host. Phase 16 asks you to install it, and gives the command.
- **A review asks about a finding that no change of the product can close.** Accept the risk, or change the requirement. A fix round cannot decide that.
- **A review needs a size or rate limit that nobody agreed on.** The run does not stop. It uses the recommended limit, and lists it in `docs/app/14-security.md` or `docs/app/16-acceptance.md` and in the summary of that phase. Change a limit that does not fit your product. A choice that lowers security, cannot be undone, or changes something that you approved is still a question to you.
- **A review asks for changes.** horch queues a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` of the report first. A yes starts the next phase with these findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.
- **The review of the pages says HOLD for something that you do not want.** Tell the orchestrator that it is out of scope. The next review then writes it as a note.

## Next workflow

- `wf-release-readiness` before the first release.
- `wf-security-audit` when the application holds personal data or money.
- `wf-new-feature` for the next feature of `docs/STRATEGY.md`.
- `wf-improve-app` when real people have worked with the product for some time.
- `wf-create-website` for the page that presents it.
