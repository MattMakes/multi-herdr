# Fix a bug

This guide is for the operator who sees a wrong result, an error, a crash or a regression. After the run, the cause is corrected in each place that has it, and a test fails if the bug comes back.

For the questions, phases, teammates and outputs, run `horch workflow show wf-bug-fix`.

## When to use it

- A program does something that is not intended, and you can say what it must do.
- A fix was tried before, and the bug came back.
- The bug damaged stored data, and the data needs a repair too.

Use another workflow in these cases:

- The program works as intended, and you want it to work in another way: `wf-new-feature`.
- The result is right and only too slow: `wf-performance-fix`.
- The bug is a security hole: `wf-security-audit`. With a remote, horch pushes each report when its task lands, so do not describe an open hole in this workflow.
- Many bugs get past tests that cannot fail: `wf-trust-the-tests`.

One run fixes 1 bug. Start 1 run for each bug that has its own cause.

## What you get

All reports are in `docs/bug/`:

- The steps that show the bug, and a test that fails because of it.
- The cause, with its proof and each other place that has the same cause.
- The fix, with a code review and the steps that undo it.
- `06-verify.md`: the proof that the original steps now give the right result, and that the new tests fail without the fix.

Your answers can add these items:

- With damaged data: a repair plan, and `05-data-repair.md` with the commands that were proved on a copy. No worker changes your live data. You run the commands.
- With a bug in production: `07-postmortem.md`, a draft of the post-incident note. It proposes 1 check that finds this kind of bug earlier.
- With a bug on a web page: a demo video of the corrected flow. `docs/demo/README.md` gives its path and its length.

The run also updates the user docs and the changelog. When the repository has a remote, you get a pull request. The workflow does not merge, release or deploy.

## Before you start

- **Request.** Give the steps, the wrong result and the right result. Add the version that has the bug, the error text, and the last version without the bug when you know them. Phase 01 asks you when it cannot find the right result.
- **Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Cargo, Godot or Swift package. For another repository, pass `--check '<your test command>'`.
- **Toolchain.** The workflow adds no program, except for the demo video of a web page. The video needs `node`, Chrome, `ffmpeg` and `python3`.
- **Access.** No production password is necessary. For damaged data, put a copy of the data outside the repository and write its path in your request. The repair works on its own copy, and does not change or delete yours. Without a copy, the repair is proved on made records only.
- **Private data.** Remove secrets and personal data from the request and from the error text. When the repository has a remote, horch pushes the reports each time a phase lands, and not only at the end. When the reports must stay on your computer, tell the orchestrator to make the run with `horch ledger run new <slug> --no-push`. You then get no pull request.
- **Cost.** The estimate for a bug on a web page with an unknown cause is 9 agent sessions and 32 USD at list price. The data repair adds about 16 USD. One more round after the final review adds about 13 USD, because the new fix gets a full code review. The estimate comes from the price of earlier sessions, not from a run of this workflow.

Look at the plan first. This command writes nothing:

```
horch workflow plan wf-bug-fix --answer web_ui=yes --check '<your test command>' --dry-run
```

This command writes `MAP.md`, `request.md` and the tickets, and starts nothing:

```
horch workflow plan wf-bug-fix --request '<your request>' --answer web_ui=yes --check '<your test command>' --out ai_docs/plans/my-bug/
```

Replace `my-bug` with a short name for the run, and give each answer that is not `no`. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to queue `ai_docs/plans/my-bug/MAP.md`. You can also give the orchestrator only your request, and it does these steps for you.

Do not pass `--scope` when the cause is not known. The flag limits the files that the fix can change, and the cause can be in another file.

## The phases

1. **Show the bug (01).** A bug that nobody can repeat cannot be proved as fixed. The first phase does the steps of a user and writes a test that fails. It marks the test as an expected failure, so the check of the repository stays green until the fix.
2. **Find the cause (02).** A separate session looks for the cause before anyone changes code. This prevents a fix that only hides the symptom. The phase also looks for the same cause in other places.
3. **Fix it (03).** The fix removes the mark, sees the test fail, and then corrects the code. The code review comes before the fix lands.
4. **Repair the data (04, 05).** The plan comes after the fix, because a repair that runs beside the old code gets damaged again. For the same reason, run the repair on live data only after the fix is live.
5. **Confirm (06).** Another teammate repeats the original steps. It also removes the fix in a temporary `git clone`, to see that the new tests fail without it, and it checks that no place with the same cause was left out.
6. **Learn from it (07).** The note comes last, because it needs the proved cause and the result. It changes no code.

## Questions and gates

The run has 4 questions. The default of each one is `no`.

- `cause_known`: answer `yes` only when you can name the file and the line, or the commit, and write it in your request. Phase 02 is then off, and phase 03 first proves your cause. When you only have a suspicion, answer `no` and write the suspicion in the request.
- `data_damage`: answer `yes` when the bug wrote wrong values that stay after the fix. A wrong number that the program computes again each time is not damage.
- `web_ui`: answer `yes` when a user sees the bug on a page in a browser. The phases then work in a browser, and the run ends with the question about the demo video.
- `production`: answer `yes` when the bug reached users and you want a post-incident note.

There is 1 gate for the repair, before phase 05: "Approve the repair and the rollback in docs/bug/04-repair-plan.md?". It is there only with `data_damage=yes`, and it has no time limit. The file is on the run branch, and not in your folder. `horch ledger status` prints the name of the branch, for example `fleet/my-bug`. This command prints the file:

```
git show fleet/my-bug:docs/bug/04-repair-plan.md
```

Read the start of that file before you say yes:

- Is the number of damaged records what you expect?
- Do you accept what is lost for good?
- Did you answer each decision in the file? Write these answers in your reply.

Your yes permits work on a copy only. You decide later when the repair runs on the live data.

With `web_ui=yes`, the last ticket asks "Create a demo video of the changes?". Without an answer in 30 seconds, horch makes the video. Say no to leave it out. A later no also works, until the video lands.

## When it goes wrong

- **horch finds no check command.** `horch workflow plan` stops and asks for `--check '<cmd>'`. Pass the command that runs the tests of the repository.
- **horch says that outputs of the plan exist already.** They are the reports of an earlier run, for example of another bug in `docs/bug/`. Run the commands that horch prints. They move the old reports to `docs/earlier-runs/`. Then plan again.
- **A worker says that the bug is a security hole.** When phase 01 asks, nothing about the hole is in a commit yet. When phase 02 or 03 asks, the test and the report of phase 01 are already on the remote, if you have one. Stop this run and start `wf-security-audit`, or plan again in a new run that you make with `--no-push`.
- **No test tool of the repository can reach the bug,** for example on a page without browser tests. Phase 01 asks. Permit a new test tool, or accept a test of the part below the page.
- **The check fails before the run starts.** Correct that first. A red check hides the new test, and no phase can land.
- **Phase 01 cannot reproduce the bug.** The worker asks and does not guess. Give the version, the environment, the exact input or a log. When you cannot, stop the run. A fix without a reproduction is not proved.
- **An answer was wrong.** Phases 01, 02 and 03 compare your answers with what they find, and wait for your reply. Tell the orchestrator the right answer. It cancels the task that asks and the tasks that wait, plans the workflow again with that answer into a new folder, and queues the new map. The finished phases run again, and each one writes its own report again.
- **The cause that you named is not the cause.** Phase 03 asks and fixes nothing. Plan again with `cause_known=no`.
- **The cause is outside the repository,** for example in a library or a service. The worker tells you what is proved. Choose between a new version of that part, a workaround that you accept, and a stop.
- **The fix needs a new behaviour or breaks an interface.** The worker asks. Permit it, or stop this run and start `wf-new-feature`.
- **You do not approve the repair plan.** Say what is wrong. The orchestrator queues a correction of `docs/bug/04-repair-plan.md`, and phase 05 stays at the gate until you say yes.
- **The final review asks for changes.** horch queues a fix and a new review. The workflow permits 3 reviews, and stops earlier when a round does not close findings. horch then asks "Continue?". Read the open lines in `docs/bug/06-verify.md` on the run branch first. A yes accepts them: the run goes on, and horch queues no more fix. To close them, do not say yes. Tell the orchestrator to queue a fix and a new review, and answer after that review.
- **`06-verify.md` has a part "Not tested".** No worker could run these checks. Do them yourself before you ship the fix.
- **The repair fails on the live data.** Stop, and follow the way back of that step in `docs/bug/05-data-repair.md`. Do not write a new command during the fault.
- **The fix makes something else worse after the merge.** Follow the steps in `docs/bug/03-fix.md` that undo it, or revert the pull request. When the repair already ran, read its way back first, because the old code can damage the data again.

## Next workflow

- `wf-release-readiness`: before you ship the fix, and always before you run a repair on live data.
- `wf-new-feature`: to build the check that the post-incident note proposes.
- `wf-trust-the-tests`: when the tests of this area passed while the bug was there.
- `wf-refactor`: when the cause is a structure that makes the same mistake easy.
- `wf-data-model`: when the stored data permits a value that must never exist.
