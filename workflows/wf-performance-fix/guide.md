# Fix a performance problem

This guide is for the operator who has 1 operation that is too slow, too big or too costly. After the run, the operation reaches a number that you name, its result is the same as before, and a test fails if the cause comes back.

For the questions, phases, teammates and outputs, run `horch workflow show wf-performance-fix`.

## When to use it

- You can name the operation, for example a page, a request, a query, a command or a build step.
- You can name the number that it must reach, for example 100 ms, 200 kB or 512 MB.
- The result of the operation is right.

Use another workflow in these cases:

- The result is wrong: `wf-bug-fix`.
- The whole application is slow, or its structure stops you from changing it: `wf-architecture-optimization`.
- The speed is a target of a new Rust feature: `wf-rust-feature`.
- The page is fast, but few visitors do what you want: `wf-improve-website`.

One run fixes 1 operation. Start 1 run for each operation that has its own target.

## What you get

All reports are in `docs/perf/`:

- 1 command that measures the operation, and the numbers of the code before the fix.
- The cause, with its share of the total and the proof.
- The fix, with a code review, the gain of each change and the steps that undo it.
- `07-after.md`: the old and the new code, measured side by side with the same command, and the proof that the result is the same.
- A budget test in the check of your repository. It counts work, for example queries or bytes, and not time. A time limit fails on a busy computer.

Your answer can add these items:

- With `place=host`: `06-host.md`, with the steps for each change of a machine. No worker changes a machine. You run the steps.
- With `place=web`: a demo video of the page. `docs/demo/README.md` gives its path and its length.

The run also updates the user docs and the changelog. When the repository has a remote, you get a pull request. The workflow does not merge, release or deploy.

## Before you start

- **Request.** Name the operation, the size of its input, the number that you see now and the number that you want. "The list is slow" is not enough. "The list of 200 notes takes 900 ms and must take less than 100 ms" is. Phase 01 asks you when a part is absent.
- **Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Cargo, Godot or Swift package. For another repository, pass `--check '<your test command>'`. The gate at the end of the run needs the same command, so tell the orchestrator to make the run with `horch ledger run new <slug> --check '<your test command>'`.
- **Toolchain.** The workflow itself adds no program. Your host needs the tools that build and run your project. For a web page you also need Chrome, and for its demo video `node`, `ffmpeg` and `python3`. For `place=host` you need a container engine that runs, for example Docker, and the CPU and memory limits of the real host in your request. No worker installs a profiler. Without one, the worker uses timers and counts.
- **Access.** No production password is necessary. Each measurement uses a local copy with made data. When the operation is slow only in production, give the size of the real data and an output of your monitoring without private data.
- **A quiet computer.** Other heavy programs change the numbers. Stop them while phases 01 and 07 measure, if you can.
- **Private data.** Remove secrets, personal data and private host names from the request. When the repository has a remote, horch pushes the reports each time a phase lands, and not only at the end. When the reports must stay on your computer, tell the orchestrator to add `--no-push` when it makes the run. You then get no pull request.
- **Cost.** The estimate for a service is 8 agent sessions and 29 USD at list price. A web page adds about 4 USD for the video. One more round after the final review adds about 13 USD, because the new fix gets a full code review. The estimate comes from the price of earlier sessions, not from a run of this workflow.

Look at the plan first. This command writes nothing:

```
horch workflow plan wf-performance-fix --answer place=service --answer target='100 ms' --check '<your test command>' --dry-run
```

This command writes `MAP.md`, `request.md` and the tickets, and starts nothing:

```
horch workflow plan wf-performance-fix --request '<your request>' --answer place=service --answer target='100 ms' --check '<your test command>' --out ai_docs/plans/my-speed-fix/
```

Replace `my-speed-fix` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to queue `ai_docs/plans/my-speed-fix/MAP.md`. You can also give the orchestrator only your request, and it does these steps for you.

Do not pass `--scope` when the cause is not known. The flag limits the files that the fix can change, and the cause can be in another file. When you pass it, also name the folders of the scripts and the tests, because phases 01 and 07 write there.

## The phases

1. **Measure (01).** Without a number from before the fix, nobody can prove a gain. The command goes into the repository, so that each later phase measures the same thing.
2. **Find the cause (02).** A separate session profiles the operation before anyone changes code. It also proves how much a fix of the cause can give, so you know early when the target is out of reach.
3. **Fix it (03, 04, 05 or 06).** Your answer to `place` selects 1 of the 4 phases, because each place needs another specialist. The worker makes 1 change at a time, and reverts a change that gives no measured gain.
4. **Measure again and lock the gain (07).** Another teammate than the builder measures the old and the new code in turns, so that the load of the computer changes both. It compares the results, and looks for a cost that only moved to another place. Then it writes the budget test and sees it fail on the old code.

## Questions and gates

The run has 2 questions:

- `place`: where the time or the cost is. The default is `service`.
  - `web`: the browser needs the time, for example for scripts, images or layout.
  - `service`: a server, a query, or another program that is not Rust.
  - `rust`: Rust code.
  - `host`: a container, its limits, or the settings of a machine.
- `target`: the number with its unit. It has no default, and horch does not plan without it. The target is the median of the runs, unless your request names another value, for example the slowest of 100 runs.

When you do not know the place, answer with the place where you see the problem. A slow page often waits for its server. Phase 02 compares the cause with your answer, and asks you when the cause is in another place.

No phase waits for your approval. To stop a wrong fix early, read `docs/perf/02-cause.md` when phase 02 is done. The file is on the run branch, and not in your folder. `horch ledger status` prints the name of the branch, for example `fleet/my-speed-fix`. This command prints the file:

```
git show fleet/my-speed-fix:docs/perf/02-cause.md
```

With `place=web`, the last ticket asks "Create a demo video of the changes?". Without an answer in 30 seconds, horch makes the video. A video shows little of a gain of some milliseconds, so say no when it does not help you. A later no also works, until the video lands.

## When it goes wrong

- **horch finds no check command.** `horch workflow plan` stops and asks for `--check '<cmd>'`. Pass the command that runs the tests of the repository.
- **horch says that outputs of the plan exist already.** They are the reports of an earlier run in `docs/perf/`. Run the commands that horch prints. They move the old reports to `docs/earlier-runs/`. Then plan again.
- **The check fails before the run starts.** Correct that first, with `wf-bug-fix`. No code phase can land with a red check.
- **The present code already reaches the target.** Phase 01 asks you. The slow part is not in the local copy. Give the size of the real data, the version, or an output of your monitoring. Stop the run when you cannot.
- **The numbers change from run to run.** Stop other heavy programs, and tell the worker to measure again. A gain that is smaller than the spread is not a gain. Phase 07 asks you after 3 runs that it cannot judge.
- **The place was wrong.** Phase 02 asks you. Tell the orchestrator the right answer. It cancels the task that asks and the tasks that wait, plans the workflow again with that answer into a new folder, and queues the new map. The finished phases run again, and each one writes its own report again.
- **The cause is in 2 places,** for example in the page and in its server. Phase 02 gives the gain of each one. This run fixes 1 place. Accept the number that this place can reach, and start a second run for the other place after this one.
- **The target is out of reach.** The worker gives the best number that it can prove. Accept another target, permit a larger change, or stop this run and start `wf-architecture-optimization`. To accept another target, give the number in your reply. You need no new plan: the worker writes your number into its report, and phase 07 measures against it.
- **The worker wants a cache, a new dependency or a changed result.** It asks before it builds that. A cache can show an old result, so say how old a result can be.
- **The fix needs a change of a machine.** Phase 07 asks you to run the steps of `docs/perf/06-host.md` and to give the new numbers. When you do not want to run them now, say so. The report then has the result under "Not proved".
- **The final review asks for changes.** horch queues a fix and a new review. The workflow permits 3 reviews, and stops earlier when a round does not close findings. horch then asks "Continue?". Read the open lines in `docs/perf/07-after.md` on the run branch first. A yes accepts them: the run goes on, and horch queues no more fix. To close them, do not say yes. Tell the orchestrator to queue a fix and a new review, and answer after that review.
- **The budget test fails some weeks later.** A change brought the extra work back. Read the cause in `docs/perf/02-cause.md` before you raise the limit.
- **The fix makes something else worse after the merge.** Follow the steps that undo it in the report of the fix, or revert the pull request. For a change of a machine, follow the way back of each step in `docs/perf/06-host.md`.

## Next workflow

- `wf-release-readiness`: before you ship the fix.
- `wf-architecture-optimization`: when phase 02 finds that many operations have the same cause.
- `wf-data-model`: when the shape of the stored data makes the query slow.
- `wf-refactor`: when the fix had to work around the present structure.
