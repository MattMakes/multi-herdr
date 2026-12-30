# Remove technical debt

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-remove-technical-debt`.

## When to use it

Use it for an old production system that people are afraid to change:

- the debt is in several modules or of several kinds
- work on features must go on
- somebody proposes a rewrite, and you want a way without one

Use another workflow in these cases:

- Only the structure of 1 named area must change: `wf-refactor`. It is much shorter.
- The code is new and has few tests: `wf-improve-code-quality`.
- Speed is the problem: `wf-architecture-optimization`.

## What you get

- `docs/TECH-DEBT.md`, the debt ledger: 1 row for each piece of debt, with its evidence, its priority, the phase that pays it and its state.
- `docs/debt/09-result.md`, the proof: each paid row in the old and the new code, and the same inputs on both.
- Tests that hold the present behavior, with their gaps in `docs/TESTING.md`.
- 1 place for each business rule, no dead flags, and fewer modules that only pass calls on.
- An automated check for each layer rule, in `docs/ARCHITECTURE.md`.
- A proposed debt budget, with a lint or a CI check behind each rule, in `docs/debt/06-habits.md`.
- Timeouts and bounded retries for the calls to other services, in `docs/RELIABILITY.md`.
- A strategy for a split into contexts in `ddd/`, only when you ask for it.
- A pull request of the run, when the repository has a remote.

The results of the system stay the same, except for changes that a report names. Hidden errors become visible, for example in the log. The workflow does not rewrite, split or deploy the system.

## Before you start

**Request.** Say which debt hurts and what must stay the same. You do not need a full list, because phase 01 looks for the debt in the modules in scope.

**Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Rust, Godot or Swift package. For another repository, pass it with `--check`. When the repository has no tests, name the command that will run them, such as `npm test`. Phase 01 then writes the first tests, and its task is not done before the command passes.

**Versions.** Name in the answer `stack` each version of the language that must keep working. Each phase that changes code runs the tests on all of them. When you name only the language, phase 01 takes the oldest and the newest installed version on which your tests pass now. Nobody tests a version that is not installed or on which your tests fail now, so install or repair it before the run.

**Toolchain.** The host needs the tools that build and test the system. Only the split into contexts needs Node 18 or newer. Without that split, you can ignore a warning about `node`.

**Access.** The git history, because the churn of the last 90 days shows where debt costs most. The run needs no account and no secret. It sends nothing to a real service or a production store: the workers use local stand-ins.

**Private facts.** When the repository has a remote, horch pushes the run branch each time a task lands. Write no customer name, no secret and no private log line in the request or in an answer. To push nothing, let the orchestrator make the run with `horch ledger run new <name> --no-push`. That run opens no pull request.

**Existing documents.** The run writes `docs/TESTING.md`, `docs/TECH-DEBT.md`, `docs/ARCHITECTURE.md` and `docs/RELIABILITY.md`. When 1 of them exists, `horch workflow plan` stops and names it. To extend your document, add `--keep-report <path>`. The run then keeps the sections that it does not own. When the file is from an earlier run, use the commands that `plan` prints to move it away.

**Start.** 7 questions have no default. Give your request and all answers:

```
horch workflow plan wf-remove-technical-debt \
  --request '<which debt hurts, and what must stay the same>' \
  --answer recent_failure='<the worst recent failure or kind of defect>' \
  --answer churn='<files that change most in 90 days>' \
  --answer test_suite='<does it pass, and its command>' \
  --answer stack='<language and runtime, and the versions that must keep working>' \
  --answer external_services='<services that the system calls, or none>' \
  --answer rewrite_or_split='<is a rewrite off the table, is a later split possible>' \
  --answer modules='<modules in scope, and frozen modules>' \
  --answer contexts_entangled=no \
  --check '<command that runs all tests>' \
  --out ai_docs/plans/my-debt-run/
```

Replace `my-debt-run` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. To see the plan and write nothing, replace the `--out` line with `--dry-run`.

To limit the paths that the run can change, add 1 `--scope <path>` for each path, and end a folder with `/`. Include the code, its tests, the user docs and `docs/`, because each phase updates the ledger in `docs/TECH-DEBT.md`.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-debt-run/MAP.md` in a run with the same check command, because the last gate of the run uses it. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Cost.** This is a long run. The estimate for a small system without the split is 28 sessions and 90 USD at list price, with no fix round. A fix round adds about 16 USD, and the split adds about 4 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**A shorter run.** A phase with nothing to do runs, and says so in its file. For a program that calls no service, phase 07 changes no code and writes that in `docs/RELIABILITY.md`. Only you, the operator, can ask to leave out a phase. The orchestrator adds `--skip <id>` only for a phase that you named. Debt of that class then stays in the ledger with the state `later`. Do not leave out phase 01, because each later phase needs its tests and its ledger. Do not leave out phase 02, because it writes your answer from the gate to the ledger.

## The phases

The phases that change code run one after the other, because they change the same files. An error report that such a phase adds never fails, stops the command or changes its result or its exit status. The code of that report does not write, flush or retry the output of your program, and does not set the exit status. Before such a phase ends, it gives the start commit and its own commit the same inputs, also deep, huge, malformed and empty ones. It compares the output, the error message, the exit status, the time and the memory, and repairs each difference that you did not approve. When it cannot repair one, it keeps the old result, gives the row the state `later` and names the difference under "Open points" of its report.

1. **Hold the behavior and list the debt (01).** The tests come first, because nobody can record the old behavior after the first edit. The ledger gives each row to 1 phase, so that no debt falls between 2 of them.
2. **Repair the structure (02, 03, 04, 05).** The work goes from small to large: copied rules, then dead and complex code, then modules, then the dependencies between them. Each step makes the next one easier to see and to review.
3. **Stop new debt (06).** The audit runs on the repaired structure, so it finds only the patch-arounds and the hidden errors that are really left.
4. **Harden the outside calls (07).** This phase changes how the system acts when another service is slow, so it comes after the structure is stable.
5. **Plan a split (08).** It runs only with `contexts_entangled=yes`. It starts after the last change of the code, so the strategy names the modules that you really have. It changes no code.
6. **Compare the result with the ledger (09).** A worker that wrote none of the changes runs the old and the new version with the same inputs, and looks for each paid row in the present code. Debt that only moved to another file is not paid. A difference that shows only when the output or error stream fails during the run is not an open finding. The report notes it under "For the operator", with the conditions that it needs and its limit. More memory is noted there with its numbers, and it is an open finding only above 2 times the old use and 100 MB. Each row with the state `later`, with its reason, and each open point of the phases is there too. Each other difference that you did not approve stays open until a fix closes it. No worker and no orchestrator accepts it for you.

## Questions and gates

7 questions ask for facts. Write "I do not know" when you do not know. Name each frozen module in `modules`, because no phase changes it.

`contexts_entangled` is a yes or no question with the default `no`. Say `yes` only when a change in 1 business area often forces a change in another, across teams or modules. The result is a strategy, and nothing is built from it in this run.

The run stops for you before phase 02: "Approve the safety-net map in docs/TESTING.md, the debt ledger in docs/TECH-DEBT.md and each of its changed results before refactoring?" The message shows each line of the list of changed results. The gate has no time limit and no default answer. The reports are on the run branch, and not in your folder. `horch ledger status` prints the name of the branch, for example `fleet/my-debt-run`. To read a report, run:

```
git show fleet/my-debt-run:docs/TECH-DEBT.md
```

Read `docs/TECH-DEBT.md` and `docs/TESTING.md`, and check these points:

- The top of the ledger names no wrong answer. If it names 1, see "When it goes wrong".
- The first rows are the ones that hurt you.
- You agree with the reason of each row that has the state `later`. This run does not pay it.
- You agree with each line under `## Changed results` in the ledger, for example a new message on the error stream. 2 lines are in each list: a valid input that fails now can work after a repair, and a stack trace shows other file names and line numbers. Your yes approves these changes. Each other result stays the same.
- No gap in `docs/TESTING.md` is in code that must not break.
- `## Versions` in `docs/TESTING.md` names each version that must keep working, and calls none of them "not tested". If 1 is missing, your answer `stack` was wrong: see "When it goes wrong".

You can approve and change rows in the same answer, for example "yes, but keep D4 and pay D7 first". You can also refuse a changed result. Phase 02 writes your changes to the ledger.

With the split there is a second gate, before phase 08: "Proceed with DDD strategic decomposition?" Read `docs/ARCHITECTURE.md` on the run branch first. The code work is complete at that moment, and the final review waits for your answer. For a no, see "When it goes wrong".

Between the gates no worker asks you about a changed result, or about a flag that only production can set. It changes nothing there, gives the row the state `later` and writes the reason. Decide these rows after the run, and start this workflow again for the ones that you want to pay.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **An answer was wrong.** Say no at the gate and tell the orchestrator the right answer. It cancels the tasks that wait, plans again into a new folder, and queues the new map. To keep the finished tests and the ledger, the new plan needs `--skip 01`. The question of the gate stays. When the answer `modules` or `stack` was wrong, do not skip phase 01, because the tests do not cover the other modules or versions yet.
- **A test shows a real bug.** The test keeps the present behavior, and the ledger gets a row with the state `later`. Start `wf-bug-fix` after the run.
- **2 copies of a rule give different results.** The run keeps both results and adds a row for you. Decide after the run which one is right.
- **A pinned test fails after a change.** The worker undoes the change. Never approve a new expected value to make a test pass. The only exception is a changed result that you approved at the gate before phase 02.
- **The team changes the same files during the run.** Agree which modules are in scope, and freeze the others for this run. The run branch then gets fewer conflicts.
- **You say no to the split.** Tell the orchestrator to cancel phase 08, and then to run `horch ledger unblock` for the final review with `--from` and the task of phase 08. Without the second step, the final review waits for ever. The debt that is paid does not depend on the split.
- **The final review asks for changes.** horch adds a fix and a new review, at most 2 times. When the third review still has open lines, horch asks you if the run continues. Read the open lines `- [ ]` of `docs/debt/09-result.md` first. A line can also be a rare input, a longer time or more memory, because only you can accept such a difference. A yes starts the docs step with these findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue the fix and a new review.
- **You want to undo 1 change after the merge.** Each refactoring is its own commit, and its row in the ledger names that commit. This works only when you merge the pull request with a merge commit. A squash merge joins all commits into 1.
- **The debt comes back.** Look at `docs/debt/06-habits.md`. A rule with no lint and no CI check does not hold.

## Next workflow

- `wf-bug-fix`: for each wrong behavior that the tests recorded.
- `wf-trust-the-tests`: when faults still escape the tests.
- `wf-architecture-optimization`: when the cleaner system is still slow.
- `wf-ddd-design`: to design the split in full, after phase 08.
- `wf-remove-technical-debt` again: for the rows with the state `later`.
