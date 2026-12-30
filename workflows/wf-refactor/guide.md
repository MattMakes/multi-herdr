# Refactor 1 area

This workflow changes the structure of 1 named area and keeps its behaviour. `horch workflow show wf-refactor` prints the questions, the phases, the teammates and the outputs.

## When to use it

- A function, a file or a module is hard to change, and you can name it.
- You want the same output for each input after the change.
- 1 pull request can hold the whole change.

Use another workflow in these cases:

- The behaviour must change: `wf-new-feature`.
- The present behaviour is wrong: `wf-bug-fix`.
- The goal is speed: `wf-performance-fix`.
- The debt is in many areas: `wf-remove-technical-debt`.

## What you get

- The area in its new shape, in small commits that change structure only.
- Tests that record the behaviour from before the change, when the area had too few.
- A list of the callers and the effects of the area, and the reason for the chosen shape.
- `docs/refactor/07-mutants.md`: the proof that the code has the approved shape, and that the tests fail when the code is wrong.
- A deprecation path, when code outside the repository calls the area.
- 1 run pull request. The workflow does not merge, release or publish.

The workflow changes no web page, so it has no demo video.

## Before you start

- **Area.** Name the files or the functions in your request. Add each limit that you want, for example "no function has more than 60 lines", or say that you want none. Phase 01 reads the area and the limits from the request, and asks you when they are absent. Phase 03 turns each limit into a condition that phase 07 checks.
- **Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Cargo, Godot or Swift package. For another repository, pass `--check '<command>'` to `horch workflow plan`.
- **Toolchain.** The workflow adds no program. The host needs what the repository needs to build and test.
- **Access.** No account and no secret.
- **Cost.** The estimate for a small module that is split into more files is 12 sessions and 44 USD at list price. A second review round adds about 15 USD, because the fix gets a full code review. The estimate comes from the price of earlier sessions, not from a run of this workflow.

To see the plan before anything starts, run this command with your answers:

```
horch workflow plan wf-refactor --answer split_files=yes --scope src/ledger/ --scope tests/ --scope README.md --dry-run
```

`--scope` limits the paths that the code phases and the docs step can change. Use 1 `--scope` for each path:

- Give the area, its callers, its tests and the user docs that name it.
- End a folder with `/`. A folder without it passes the dry run, but horch then refuses to write the tickets.
- A whole crate is too wide. Name a folder in it.

Without the flag, the scope is the whole repository, and each phase that changes code runs alone.

## The phases

1. **Know what can break (01).** The map comes first, because the tests and the target shape both need the full list of callers and effects.
2. **Pin and design at the same time (02, 03).** The tests record the old code and do not depend on the new shape, so neither needs the result of the other. They run at the same time only with `--scope`. The tests must exist before the first change, because after it nobody can record the old behaviour.
3. **Change the area, then its callers (04, 05).** Phase 04 keeps the old entry points when files are split. The repository works after each phase, and the change of many callers stays a mechanical step with its own review.
4. **Help the outside callers (06).** This phase needs the final entry points of phase 04. It writes a document and changes no code, so with `--scope` it can run next to phase 05.
5. **Judge the result (07).** Green tests prove little when they cannot fail. The last phase puts small faults into the code, looks for a test that fails, and removes each fault. A test that only stops with an error does not count, so the fault survives. It also compares the code with each condition of the approved shape.

## Questions and gates

Answer the 3 questions before the run starts. The default of each one is `no`.

- `tests_cover_area`: say `yes` only when you saw the tests fail on a fault in this area. A coverage number alone is not enough. With `no`, phase 02 writes the tests.
- `public_api`: say `yes` when a package user, another repository or another team calls the area. The old entry points then stay, and phase 06 runs.
- `split_files`: say `yes` when code moves to other files and callers must follow. Phase 05 then runs.

There is 1 gate, before phase 04: "Approve the target shape in docs/refactor/03-target.md?". It has no time limit, and no product code has its new shape before your answer. Read these 2 files before you say yes:

- `docs/refactor/03-target.md`: it starts with each of your 3 answers that is wrong. If it names 1, do not approve. Go to the next section. Then ask: is each condition what you want, and can a command check it?
- `docs/refactor/01-impact.md`: does it start with the area and the limits that you want, and does it name each caller that you know?

## When it goes wrong

- **An answer was wrong.** Say no at the gate and tell the orchestrator the right answer. It cancels the tasks that wait, plans the workflow again with that answer into a new folder, and queues the new map. The phases before the gate run again. The files in `docs/refactor/` can stay, because each phase writes its own file again.
- **You do not like the target shape.** Say no and give the reason. The orchestrator queues a correction of `docs/refactor/03-target.md`. Phase 04 stays at the gate until you say yes.
- **horch finds no check command.** `horch workflow plan` stops and asks for `--check '<cmd>'`. Pass the command that runs the tests of the repository.
- **A pinned behaviour looks like a bug.** The tests keep it, and `docs/refactor/02-tests.md` lists it. Do not fix it in this run. Start `wf-bug-fix` after the refactor.
- **A test needs another expected value in phase 04 or 05.** The behaviour changed. The worker must undo that step or ask you. Never approve a new expected value to make a test pass.
- **The final review asks for changes.** horch queues a fix and a new review. The workflow permits 2 reviews. The second one repeats the mutations of the first. A new mutation that survives is a plain item, and what a fix broke is an open line. When the second one still has open findings, horch asks "Continue?" before the docs step. Read the open lines in `docs/refactor/07-mutants.md` first. A yes accepts them: the run goes on, and horch queues no more fix. To close them, do not say yes. Tell the orchestrator to queue a fix and a new review, and answer after that review.
- **You want to stop after some commits.** Each commit of phase 04 keeps the tests green, so the work before it is safe to keep. To undo the refactor after the merge, revert the run pull request.

## Next workflow

- `wf-bug-fix`: for each suspicious behaviour that the tests recorded.
- `wf-new-feature`: when the refactor made room for a feature.
- `wf-trust-the-tests`: when phase 07 found weak tests outside this area.
- `wf-remove-technical-debt`: when the map showed the same problem in other areas.
- `wf-release-readiness`: before you release a public interface with a deprecation path.
