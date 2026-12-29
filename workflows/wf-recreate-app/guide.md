# Recreate an outside application

This workflow rebuilds an application that you did not write, or that you must not copy, from what it does and not from its code. This guide is for the operator who starts the run. `horch workflow show wf-recreate-app` prints the questions, the phases, the teammates and the outputs.

## When to use it

- An application exists, and you want your own version of what it does.
- The new code must not contain text of the old code, for example because of its licence.
- You have the right to do this. The workflow asks you, and it cannot check your answer.

Use another workflow in these cases:

- No application exists yet: `wf-web-app` for an app in a browser, or `wf-backend-service` for an API with no pages.
- The application is yours, and only its structure must change: `wf-refactor`.
- The application is yours, and only its look must change: `wf-redesign`.
- The source is a skill for an agent: `wf-import-skill`.

## What you get

- The new application in 1 folder of your repository, which this guide calls the product folder. The default is `rebuild/`.
- A separate git repository with the first export of the clean-room tool. The later corrections are only in the product folder, so continue your work there.
- Parity tests: 1 or more for each recorded behaviour of the old application.
- The records of the work in `docs/recreate/`:
  - `01-capabilities.md`: each capability, each behaviour, and each asset that you must supply
  - `02-parity.md`: the test and the result of each behaviour
  - `03-review.md`: the review of the exported code
  - `04-gaps.md`: how each gap was closed
  - `05-security.md`: the last review, with its verdict
- `docs/release-check.md`, with the rollback steps and the open risks.
- A demo video, when the application has pages and you do not refuse it. `docs/demo/README.md` gives its path and length.
- The user docs, and a pull request when the repository has a remote.

The workflow gives you no logo, image, font or text of the old application. The new application says its errors in new words, unless your request gives the exact text. It is not legal advice, and it does not deploy or publish anything.

## Before you start

**Request.** Give the source, the language of the new version, the product folder, the command that must start it, and each capability that you do not want. The source is a folder, a `.zip` or `.tar` archive, or a git address. With no source, give the web address of the running application. Without a source and an address, this workflow cannot start.

Add these 2 things when they apply:

- The exact text of each answer that other programs compare, for example an error text. The clean-room rules let no message of the old application pass, so without this line the text changes.
- The files of the old application that each worker can read, for example a public README, and this sentence: "No worker opens another file of the old application." The workers who write the docs, check the release and record the demo get your request, but not the rules of the phases.

**Repository.** The project is a git repository with 1 or more commits. In an empty folder, run `git init` and make 1 commit first. Do not put the old application into this repository. When it is there already, phases 02 to 05 have a rule not to open its files, and the closing steps have only your request. No program stops a worker.

**Check command.** The run needs 1 command that runs the tests. For an empty folder, pass `--check 'sh scripts/check.sh'`, and phase 01 writes that file. For a repository that has a check, pass its command. It must pass now. Phase 01 adds 1 test file to it that runs the tests of the new application.

**Toolchain.** The host needs `python3` 3.11 or later for the clean-room tool, and `node` and Chrome for the browser tools. The demo step also needs `ffmpeg`. To see which program is absent, run `horch workflow check wf-recreate-app --tools`. The new application needs the tools of its own language too. Install them in a system folder or in `/opt/homebrew`, because the clean-room tool does not run a toolchain from your home folder without your grant.

**Your time.** Phase 01 needs you often. It sends you commands that only you can run, in your own terminal, as "Questions and gates" describes. The phase waits for each one. Plan the run for a day when you can answer.

**Teammate.** Phase 01 runs `app-recreator`, which works in a sandbox and has a rule in its settings that stops it from reading the quarantine. When it is not available, wait. Its fallback, `opus`, has neither.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, and not only at the end. The branch says which application you rebuilt, and it has the security report, also with findings that are still open. When other people must not read that, tell the orchestrator to start the run with `--no-push`.

**Cost.** The estimate for an app with 1 page and 4 API requests is 11 sessions and 43 USD at list price, with no fix round. It counts phase 01 as 1 session. That phase also starts 4 or more workers for each capability that you choose, so expect a higher cost. Each fix round adds about 16 USD, because the fix gets a full code review. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** Look at the plan first. This command writes nothing:

```
horch workflow plan wf-recreate-app --answer has_source=yes --answer web_ui=yes --check 'sh scripts/check.sh' --dry-run
```

This command writes `MAP.md`, `request.md` and the tickets, and starts nothing:

```
horch workflow plan wf-recreate-app --request '<the source, the language, the folder and the scope>' --answer has_source=yes --answer web_ui=yes --check 'sh scripts/check.sh' --out ai_docs/plans/my-rebuild/
```

Replace `my-rebuild` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to make the run with the same check command, because the last gate of the run uses it, and to queue `ai_docs/plans/my-rebuild/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The phases run one after the other. Only the first one works with the old source.

1. **Rebuild behind a wall (01).** The controller puts the source into a quarantine and lists what the application does. Separate workers then write behaviour specs, check them for copied text, and build each capability from its spec alone. The export goes into the product folder. `01-capabilities.md` records each behaviour with a number, and it is the only thing that the later phases know about the old application.
2. **Test the parity (02).** A tester who did not build the product turns each recorded behaviour into a test. This comes before the review, because a review of code that does the wrong thing is wasted.
3. **Review the code (03).** The units were built apart from each other. This phase looks at them together for the first time, and changes nothing.
4. **Close the gaps (04).** 1 builder closes the differences and the findings of both reports, with a failing test first.
5. **Judge the product (05).** A reviewer who changed nothing runs all parity tests again, attacks the inputs and checks the pages for accessibility. It comes last, because each earlier phase can change the code.

The user docs, the release check and the demo close the work.

## Questions and gates

Answer 2 questions before the run starts. Without an answer, the plan uses `has_source=yes` and `web_ui=no`.

- `has_source`: say `yes` when you have the source as a folder, an archive or a git address. With `no`, the workflow records the running application at its web address. It then knows only what the pages and the requests show. With `no` for both questions, there is no page to record, so the worker asks you for a HAR file, which is a recording of the requests.
- `web_ui`: say `yes` when people use the application in a browser. With `no`, the browser tests, the accessibility check and the demo are off.

The run stops at these points:

- **Before phase 01**, horch asks "Do you have the right to recreate this application?". It has no time limit and no default answer. Look at the licence, the contract and the terms of use first. Your answer can also give the scope, the language and the product folder. The orchestrator must put that text into its release command, because the worker reads it there: `horch ledger requeue <task> '<your answer>'`.
- **During phase 01**, the worker sends you full commands through the orchestrator. Run each one in your own terminal, not in a pane of the fleet:
  - `acquire`, when the source is in another folder of your home folder or not on `github.com`, and each `web` command that needs Chrome. The sandbox of the worker can stop these.
  - The decision, 1 time. Read the capability list, the licence report and the security findings. Then say for each capability `build`, `later` or `never`, and give the language, the rule for dependencies and the destination folder. The destination is a new, empty folder outside this repository. The tool refuses a folder inside a checkout of multi-herdr.
  - `verify`, for the shared base and for each capability, and again after a correction.
  - `observe-run`, only when the worker needs to see the old application run. It starts the old application in a sandbox.
  - `export`, 1 time.
- **Before the demo**, with `web_ui=yes`, horch asks "Create a demo video of the changes?". With no answer in 30 seconds, the answer is yes.

No gate asks you to approve the rebuild after phase 01. Read `docs/recreate/01-capabilities.md` when phase 01 ends, because the later phases accept a wrong line in it as the truth. The file is on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch. For a run with the name `my-rebuild`, this command prints the file:

```
git show fleet/my-rebuild:docs/recreate/01-capabilities.md
```

## When it goes wrong

- **You do not have the right, or you are not sure.** Do not say yes. Tell the orchestrator to cancel the run. Nothing was read yet.
- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **`plan` says that outputs exist already.** They are the reports of an earlier run. Run the commands that the message prints, and plan again.
- **An answer was wrong.** Tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder, and queues the new map.
- **The clean-room tool stops with an abort.** It found something malicious in the source, or the source changed after the copy. Read the report, and do not run the old application. Cancel the run when you do not trust the source.
- **`verify` says `unverified`.** You ran it in a pane, or the host has no sandbox. Run it in your own terminal.
- **`verify` refuses a program.** The toolchain is in your home folder. Install it in a system folder, or ask the worker for the exact folder to permit.
- **A capability ends as `failed` or `blocked`.** The export leaves it out. Phase 04 builds it from its recorded behaviours, so it can cost more than you expect.
- **Phase 01 cannot finish, because its check fails in the sandbox.** Tests that open a port can fail there. The worker sends the orchestrator the command that finishes the task outside the sandbox.
- **The worker of phase 01 reports an incident.** Text of the old source reached the clean side, or a worker wrote outside its folder. The tool stops that capability or the complete task. Do not repair files by hand. Start the task again when you cannot explain the incident. The later phases do not build a capability with an incident until you answer their question.
- **The worker of phase 01 stops or is replaced.** The new worker finds the task folder in `horch ledger show` and goes on from there. Do not run `acquire` or the decision again.
- **A worker asks what the application does.** The record is not exact enough. Look at the old application yourself, and describe the behaviour in your own words. Do not send code, and do not let the worker open the source.
- **A worker opened the old source after phase 01.** Tell the orchestrator to stop its task, drop its work and start the task again with a new worker.
- **The last review asks about an unsafe behaviour.** The old application has the same fault. Decide if the new one keeps it. To change it, give the new behaviour in your answer. The fix then changes the record in `01-capabilities.md`, its test and the code.
- **The last review needs a size or rate limit that nobody agreed on.** The run does not stop. It uses the recommended limit, and lists it in `docs/recreate/05-security.md` and in the summary of that phase. Change a limit that does not fit your application. A choice that lowers security, cannot be undone, or changes a recorded behaviour is still a question to you.
- **The last review asks for changes.** horch queues a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` of `docs/recreate/05-security.md` first. A yes starts the closing steps with these findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.

## Next workflow

- `wf-release-readiness` before the first release.
- `wf-security-audit` when the application holds personal data or money.
- `wf-redesign` when the new application needs a look of its own.
- `wf-new-feature` for a capability that the old application does not have.
- `wf-recreate-app` again for the capabilities that you marked `later`.
