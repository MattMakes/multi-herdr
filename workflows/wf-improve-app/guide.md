# Improve an application

This workflow finds out why people struggle with an application that works, and corrects the causes in its code. This guide is for the operator who starts the run. `horch workflow show wf-improve-app` prints the questions, the phases, the teammates and the outputs.

## When to use it

- The application is shipped and works, but people find it awkward.
- Users press the wrong control, miss a result, or do not understand a text.
- A paywall, an upsell screen or a retention prompt feels wrong.

Use another workflow in these cases:

- You know the cause, and it is 1 defect: `wf-bug-fix`.
- People can use the product well, and only its look is old: `wf-redesign`.
- The page is a marketing site that must convert: `wf-improve-website`.
- The code is the problem, and users do not see it: `wf-improve-code-quality`.

## What you get

- The corrected application: visual order, feedback, undo, wording, speed and accessibility. Each changed behavior has a test, or written steps in the browser when the test tools of the repository cannot reach it.
- `docs/CUSTOMER.md`: the job that people use the application for, and the numbered user evidence.
- `docs/DESIGN.md`: 1 list of all faults with their severity, and the values for spacing, type and color.
- `docs/POSITIONING.md`: the message of each screen, with the old and the new words.
- `docs/EXPERIMENTS.md`: 1 row for each change, with the metric that shows if it helped. You measure it after the release.
- `docs/design/09-finish-gate.md`: the review of the whole application, with `PASS` or `HOLD`.
- `docs/design/10-release.md`: your release decision and the open points that you accepted.
- A demo video when the application runs in a browser and you do not refuse it. `docs/demo/README.md` gives its path and length.
- The updated user docs, and a pull request when the repository has a remote.

The workflow does not merge, deploy or publish anything.

## Before you start

**User evidence.** This is the most important input. Collect interviews, support requests, store reviews or recordings. Remove names and addresses from them. Give the absolute path of each file, or commit the file, because a worker does not see an uncommitted file of your project folder.

**Request.** Say which application is in scope, what bothers you, and what must not change.

**Check command.** horch finds the check of a Rust, Godot or Swift repository. For another repository, pass the command that runs all its tests with `--check`. It must pass now.

**Toolchain.** The host needs the tools that build and run your application. The demo step of a web application also needs `node`, Chrome, `ffmpeg` and `python3`. To see which program is absent, run this command:

```
horch workflow check wf-improve-app --tools
```

**Access.** The workers use a local copy with made data. No phase needs live data or a production secret, and no phase buys anything. When a screen needs a login, name a test account and say where its password is. Do not write the password in the request.

**Existing documents.** When 1 of the outputs exists, for example your own `docs/DESIGN.md`, `horch workflow plan` stops and names it. To extend your document, add `--keep-report <path>`. The run then keeps the sections that it does not own. When the file is from an earlier run, use the commands that `plan` prints to move it away.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, also before your release decision. The branch holds the words of your users. When nobody must see them yet, tell the orchestrator to start the run with `--no-push`. Such a run opens no pull request.

**Cost.** The estimate for a small web application with no paywall is 19 sessions and 70 USD at list price. The paywall check adds 1 session. Each fix round after the final review adds about 13 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** 7 questions have no default. Give your request and all answers:

```
horch workflow plan wf-improve-app \
  --request '<what bothers people, and what must not change>' \
  --answer app_and_task='<the app, and what people use it for>' \
  --answer user_evidence='<the paths of the evidence>' \
  --answer worst_flow='<the flow with the most trouble>' \
  --answer platforms='<platforms and devices>' \
  --answer prompts='<paywalls and prompts, and if their claims are true, or none>' \
  --answer documents='<documents that exist in docs/, or none>' \
  --answer check_command='<command that runs all tests>' \
  --answer paywall=no \
  --answer web_ui=yes \
  --check '<command that runs all tests>' \
  --out ai_docs/plans/my-app-run/
```

Replace `my-app-run` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. To see the plan and write nothing, replace the `--out` line with `--dry-run`.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-app-run/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

To limit the files that the workers change, add `--scope <path>` for each file or folder, with a `/` at the end of a folder, for example `--scope public/`. Then also add the folder of the tests, your user docs and `--scope docs/EXPERIMENTS.md`, because each code phase writes its rows there.

## The phases

1. **Know the job (01).** Each later finding cites the evidence of this phase. Without it, the run corrects what the workers dislike and not what stops your users.
2. **Find the faults (02, 03).** 2 workers audit the application at the same time. One rates faults against usability rules. The other looks at what people misread. Neither reads the report of the other, so 1 worker does not lead the other.
3. **Correct from large to small (04, 05, 06).** Phase 04 merges the 2 audits into 1 list, gives each fault 1 owner, and corrects the visual order. Feedback and undo come next. The wording follows, because the feedback adds new texts.
4. **Check the prompts (07).** It decides which claims stay, and gives the new words or the new way out. It changes no code. It runs only with `paywall=yes`.
5. **Measure (08).** Speed and accessibility come after the last change of layout and text, because an earlier test would judge screens that still change. This phase also makes the prompt changes of phase 07.
6. **Judge and decide (09, 10).** The reviewer built nothing. It repeats each user complaint in the application. Then you decide on the release.

The code phases run one after the other, because they change the same screens. Do not use `--skip` for one of them: its faults stay open, and the final review reports them.

## Questions and gates

7 questions ask for facts: `app_and_task`, `user_evidence`, `worst_flow`, `platforms`, `prompts`, `documents` and `check_command`. Write "I do not know" when you do not know. 2 questions switch work on or off:

- `paywall`: say `yes` when the application has a paywall, an upsell screen or a retention prompt. A phase then checks each claim and the way out.
- `web_ui`: say `yes` when any part of the application runs in a browser. The demo step then runs.

The run stops at these gates:

1. **Before phase 01:** "Supply real user feedback or interview evidence for the target job?" Answer with the place of the evidence, for example "yes, the comments are in docs/user-comments.md". The gate has no default answer.
2. **Before phase 10:** "Release now?" Read the report of phase 09 first. It is on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/my-app-run`. This command prints the report:

   ```
   git show fleet/my-app-run:docs/design/09-finish-gate.md
   ```

   Look at "Choices for the release gate", which lists what the run chose for you, and at "Not tested", for example a real payment. With `paywall=yes`, `docs/design/07-ethical-prompts.md` lists what was wrong, and the report of phase 09 says if it is gone. Your answer goes into `docs/design/10-release.md` word for word. The gate has no default answer.
3. **Before the demo**, only with `web_ui=yes`: "Create a demo video of the changes?" With no answer in 30 seconds, the answer is yes. A no cancels only the video.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **You have no user evidence.** Keep the first gate closed and talk to 3 to 5 users first. When you say yes without evidence, the run works from assumptions and marks each one as assumed.
- **An answer about the paywall or the web interface is wrong.** The first worker compares `paywall` and `web_ui` with the code, writes what is wrong under "Choices for the release gate" in `docs/CUSTOMER.md`, and goes on with your answer. To change the plan, tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans again into a new folder, and queues the new map.
- **A claim has no proof.** Only you know, for example, if an offer ends on that date. The run keeps the claim and lists it for the release question, with removal as its recommendation. A claim that is false today is removed or made true.
- **You disagree with a fault in the list.** When phase 04 is done, `docs/DESIGN.md` is on the run branch. Tell the orchestrator which fault to leave and why, before phase 05 is done. The worker of phase 05 writes your decision down, and the later phases and the final review obey it.
- **A change can cost a function.** The run keeps each function of your application, also one that no document names. When it can keep one, for example with a second control, it does that and does not stop to ask you. It lists the choice for the release question. A worker asks only when no way keeps the function. Only you can permit a loss. When you say yes before phase 05 is done, the worker writes your decision down, and the final review obeys it. Without that record, the final review keeps the lost function open until a fix brings it back.
- **An old test fails.** The worker changes an expected value only when a fault of the list makes it wrong, and lists the change. Phase 09 looks for a weaker test, also in the tests that the run added.
- **The final review says `HOLD`.** horch queues a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Continue?" together with the release question. Read the open lines `- [ ]` first. A yes starts phase 10 and queues no fix, and phase 10 then records "no release". To release with the open findings, say so in the answer, for example "yes, release with the open findings". For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.
- **You do not want to release yet.** Do not say yes at the release gate. Phase 10, the docs and the pull request wait. Tell the orchestrator what must change.
- **A change did not help after the release.** Compare the metric of its row in `docs/EXPERIMENTS.md` with the value before the release. Then undo that change or start this workflow again with the new evidence.

## Next workflow

- `wf-release-readiness`: before the improved version ships.
- `wf-redesign`: when people can use the application now, and its look is still old.
- `wf-improve-website`: when the page that sells the application is the weak part.
- `wf-bug-fix`: for a defect that the run listed and did not correct.
- `wf-new-feature`: for an item of "Ideas for later" that needs a new function.
