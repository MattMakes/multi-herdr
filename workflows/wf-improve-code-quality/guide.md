# Improve the code quality

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-improve-code-quality`.

## When to use it

Use it for a code base that works but has few or no tests, often a prototype:

- people are afraid to edit it
- the same rule is in several places, or 1 module does several jobs
- it must become ready for production

Use another workflow in these cases:

- The tests are good, and only the structure of 1 named area must change: `wf-refactor`. It is much shorter.
- The code base is old and has a known list of debt: `wf-remove-technical-debt`.
- Speed is the problem: `wf-architecture-optimization`.
- Tests exist, and nobody knows if they catch faults: `wf-trust-the-tests`.

## What you get

- `docs/quality/10-result.md`, the proof: each hotspot before and now, the same inputs on the old and the new code, and the test that fails when a rule is broken.
- Tests that pin what the code does today, with a map of the gaps in `docs/TESTING.md`.
- Readable hotspots, 1 place for each business rule, and business rules that run without a file, a network or a framework.
- An automated check for each layer rule, in `docs/ARCHITECTURE.md`.
- `docs/TECH-DEBT.md`, with the hotspots and the debt that is left, and a proposed debt budget in `docs/quality/06-habits.md`.
- Timeouts, safe retries and health checks for the outside calls, and a sizing of the real load.
- A pull request of the run, when the repository has a remote.

The results of the application stay the same, except for changes that a report names. Hidden errors become visible, for example in the log. The workflow does not deploy.

## Before you start

**Request.** Name the modules that people are afraid to change, and what must be true at the end. When neither the request nor the answers name a module, phase 01 stops and asks.

**Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Rust, Godot or Swift package. For another repository, pass it with `--check`. When the project has no tests, name the command that will run them, such as `npm test`. It can fail now. Phase 01 then writes the first tests, and its task is not done before the command passes.

**Toolchain.** The workflow adds no program. The host needs the tools that build and test your application.

**Access.** No account and no secret. The workers use made data, and they send nothing to a real service.

**Private facts.** When the repository has a remote, horch pushes the run branch each time a task lands. The reports on it name suspect behavior and hidden errors. Write no customer name and no secret in the request or in an answer.

**Existing documents.** The run writes `docs/TESTING.md`, `docs/TECH-DEBT.md`, `docs/ARCHITECTURE.md` and `docs/RELIABILITY.md`. When 1 of them exists, `horch workflow plan` stops and names it. To extend your document, add `--keep-report <path>`. The run then keeps the sections that it does not own. When the file is from an earlier run, use the commands that `plan` prints to move it away.

**Start.** 7 questions have no default. Give your request and all answers:

```
horch workflow plan wf-improve-code-quality \
  --request '<which code you are afraid to change, and what must be true at the end>' \
  --answer purpose_and_risk='<what the app is for, and what a bug costs>' \
  --answer important_modules='<modules that change next or hold the business rules>' \
  --answer tests='<do they exist, do they pass, their command>' \
  --answer stack='<framework, data access layer, database>' \
  --answer live_volume='<live or not, and the daily volume>' \
  --answer outside_services='<services that the app calls, or none>' \
  --answer modules='<modules in scope, and frozen modules>' \
  --answer data_store=no \
  --check '<command that runs all tests>' \
  --out ai_docs/plans/my-quality-run/
```

Replace `my-quality-run` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. To see the plan and write nothing, replace the `--out` line with `--dry-run`.

To limit the paths that the run can change, add 1 `--scope <path>` for each path, and end a folder with `/`. Include the code, its tests, the user docs and `docs/TECH-DEBT.md`, because several phases add rows to that file.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-quality-run/MAP.md` in a run with the same check command, because the last gate of the run uses it. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Cost.** This is a long run. The estimate for a small application without a data store is 32 sessions and 102 USD at list price, with no fix round. The data store phase adds about 12 USD, and a fix round adds about 15 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**A shorter run.** A phase with nothing to do is not left out: it runs, changes no code and says so in its file. Only you ask for a skip, and the orchestrator adds `--skip <id>` only then. Do not ask to leave out phase 01, because each later phase needs its tests, and do not ask to leave out phase 10, because no other phase proves that the behavior is the same.

## The phases

The phases run one after the other, because each one changes the same code.

1. **Hold the present behavior (01).** The tests come first, because a change without them is a guess, and nobody can record the old behavior after the first edit.
2. **Repair the structure (02, 03, 04, 05).** The work goes from small to large: names and functions, then copied rules, then modules, then layers. Each step makes the next one easier to see and to review.
3. **Stop new debt (06).** The audit runs on the repaired structure, so it lists only what is really left.
4. **Prepare for production (07, 08, 09).** The timeouts come before the sizing, because they change what the application can carry. The data store comes after the sizing, because a new cache or a replica can add stale reads. Phase 09 runs only with `data_store=yes`. A phase that finds nothing to do changes no code and says so.
5. **Judge the result (10).** A worker that wrote none of the changes compares the first version with the present one. It also breaks rules on purpose in a copy, to see if the tests notice.

## Questions and gates

7 questions ask for facts: `purpose_and_risk`, `important_modules`, `tests`, `stack`, `live_volume`, `outside_services` and `modules`. Write "I do not know" when you do not know. Name each frozen module in `modules`, because no phase changes it.

`data_store` is a yes or no question with the default `no`. Say `yes` when the application writes to a database or to another store that 2 requests can change at the same time.

The run stops 1 time for you, before phase 02: "Approve safety net and hotspot priority before code edits?" The gate has no time limit and no default answer. The reports are on the run branch, and not in your folder. `horch ledger status` prints the name of the branch, for example `fleet/my-quality-run`. To read a report, run:

```
git show fleet/my-quality-run:docs/TECH-DEBT.md
```

Read `docs/TECH-DEBT.md` and `docs/TESTING.md`, and check these points:

- The top of `docs/TECH-DEBT.md` names no wrong answer. If it names 1, see "When it goes wrong".
- The first hotspots are the ones that hurt you. Give another order in your answer when they are not.
- No gap in `docs/TESTING.md` is in code that must not break.
- You accept that each suspect behavior in the debt list stays as it is in this run.

A worker can also ask you a question during a phase, for example before a repair changes a result or before a step adds a cost.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **An answer was wrong.** Say no at the gate and tell the orchestrator the right answer. It cancels the tasks that wait, plans again into a new folder, and queues the new map. The most frequent case is `data_store=no` for an application that has one. To keep the finished tests, the new plan needs `--skip 01`. The new tickets then do not name the 2 files of phase 01, so add this line to the request: "Phase 01 is done. Read docs/TESTING.md and docs/TECH-DEBT.md first." The question of the gate stays.
- **A pinned behavior looks like a bug.** The tests keep it, and `docs/TECH-DEBT.md` lists it. Do not fix it in this run. Start `wf-bug-fix` after the run.
- **2 copies of a rule give different results.** The run keeps both results and lists the difference. Decide after the run which one is right.
- **A pinned test fails after a change.** The worker undoes the change. Never approve a new expected value to make a test pass. The only exceptions are a changed result that you approved, and a timeout, a retry or a breaker that `docs/RELIABILITY.md` lists.
- **The code cannot run in a test.** Phase 01 makes the smallest edit that lets a test in, and lists the commit in `docs/TESTING.md`. What it cannot pin is a gap. A later phase pins the gap first, or does not change that code.
- **The final review asks for changes.** horch adds a fix and a new review. The second review repeats the breaks of the first. A new break that no test catches is a plain item, and what a fix broke is an open line. horch stops after 2 reviews and asks you if the run continues. Read the open lines `- [ ]` of `docs/quality/10-result.md` first. A yes starts the docs step with these findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue the fix and a new review.
- **The final review asks you a question.** A finding needs your decision, for example a change of a public command. Permit the change, or accept the hotspot as it is.
- **You want to undo 1 change after the merge.** Each refactoring is its own commit on the run branch, and `docs/quality/03-refactorings.md` lists them. A squash merge, which is the default of horch, joins them into 1 commit. To undo them 1 by 1 later, merge the pull request with a merge commit.

## Next workflow

- `wf-bug-fix`: for each suspect behavior that the tests recorded.
- `wf-trust-the-tests`: to look for weak tests outside the modules of this run.
- `wf-architecture-optimization`: when speed is the next problem.
- `wf-remove-technical-debt`: for the debt that this run left in the list.
- `wf-release-readiness`: before the first production release.
