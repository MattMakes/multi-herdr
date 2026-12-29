# Trust the tests

This guide is for a person who must know if a test suite catches real faults. After the run, the weak tests are repaired, and you know which faults the suite catches and which it misses.

For the questions, phases, teammates and outputs, run `horch workflow show wf-trust-the-tests`.

## When to use it

- You plan a refactor, a rewrite or an upgrade, and the tests must show that nothing changed.
- The coverage is high, and faults still reach users.
- You took over a test suite and do not know what it checks.

Use another workflow in these cases:

- The project has few or no tests: `wf-improve-code-quality`.
- You need a go or no-go verdict for a release: `wf-release-readiness`.
- You want to correct a fault that you know: `wf-bug-fix`.

## What you get

- `docs/TESTING.md`: the test command, the result before and after, the floor, your answer when one was needed, and each fault that the suite still misses. Read this file first.
- `docs/testing/01-oracle-audit.md`: each test that cannot fail, with the proof.
- `docs/testing/02-mutants.md`: the mutation run, with a decision for each mutant that survived. A mutant is the code with 1 small fault put in on purpose. It survives when no test fails.
- `docs/testing/03-hardening.md`: each new or repaired test, with the fault that it catches.
- The new and repaired tests.
- 1 run pull request, when the repository has a remote. The workflow does not merge it.

The workflow does not change product code. When it finds a real bug, it lists the bug and does not correct it.

## Before you start

- **Tests.** The test command must pass now, and pass each time. A mutation run on a red or flaky suite gives no result.
- **Check command.** horch finds the command for a Cargo, Godot or Swift package. For another repository, pass `--check '<your test command>'` to `horch workflow plan`. Make the run with the same command: `horch ledger run new <slug> --check '<your test command>'`. Without it, the run gate at the end stops with "has no check".
- **Toolchain.** For Rust, the host needs `cargo` and `cargo-mutants`. For another language, horch warns when these 2 programs are absent. You can ignore that warning: name the mutation tool of your language in the answer `mutation_tool`. When no tool exists, answer "none", and the worker makes the faults by hand.
- **Access.** No account and no secret. The mutation run starts your tests on faulty code, so the tests must not reach a production system or real data.
- **Privacy.** When the repository has a remote, horch pushes the reports each time a phase lands. The reports name bugs and weak tests. To keep them on this host, tell the orchestrator to add `--no-push` to `horch ledger run new`. You then get no pull request.
- **Cost.** The estimate for a small project is 6 agent sessions and 22 USD at list price. A second round adds about 8 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow. A mutation run builds and tests the code 1 time for each mutant, so set a time limit.

Give the orchestrator your request, and it asks you the questions and does the next steps for you. To do them yourself, write the request to a file, for example `request.txt`, and look at the plan first. This command writes nothing:

```
horch workflow plan wf-trust-the-tests \
  --answer test_command='cargo test, it passes' \
  --answer modules='src/parser/, nothing is frozen' \
  --answer mutation_tool='cargo-mutants, 10 minutes for 1 run' \
  --answer escaped_defects='a row with too many fields was accepted' \
  --answer flaky_tests='none' \
  --answer floor='0 survivors that are a missing assertion' \
  --scope tests/ --dry-run
```

`--scope` limits the paths that phase 03 can change. Give each folder that holds tests, and end it with `/`. When the tests are inside the product files, as Rust unit tests are, give these files too, such as `src/parser.rs`. horch refuses a whole `src/` folder. Without the flag, the scope is the whole repository.

To write `MAP.md`, `request.md` and the tickets, replace `--dry-run` with `--request @request.txt --out ai_docs/plans/trust-the-tests/`. The command starts nothing. Then tell the orchestrator to queue `ai_docs/plans/trust-the-tests/MAP.md` in a run with your check command.

## The phases

The 4 phases run one after the other, because each one uses the result of the one before it.

1. **Audit the tests (01).** The audit comes first, because a test command that skips tests makes each later number wrong.
2. **Put faults into the code (02).** The mutation run shows which faults no test notices. The worker removes each fault again.
3. **Repair the tests (03).** The new tests answer the findings of phases 01 and 02. This is the only phase that changes tests, so it gets a code review before it lands.
4. **Measure again (04).** A new session repeats the run with the same tool, scope and settings, so that you can compare the 2 results. Only that tool run and the hand-made mutations that the reports of phases 02 and 03 list count for the floor. A new probe of phase 04 that survives is a plain item in `docs/TESTING.md` and never an open line, because a new session can always find 1 more. In a later round there is 1 exception: what a fix of this loop broke is an open line. When phase 04 finds a weak test, horch queues a fix and a second measurement.

After phase 04, the run gate runs the check command 1 more time, and the pull request opens.

## Questions and gates

The run has 6 questions, and each one needs an answer. Write "none" or "not known" when that is true.

- `test_command`: the command, and if it passes now.
- `modules`: start with the code where a fault costs most. A small scope gives a result sooner.
- `mutation_tool`: the tool, and the time limit for 1 run.
- `escaped_defects`: the faults that users found. They show where the tests are weak.
- `flaky_tests`: a flaky test makes the mutation result wrong, so name each one that you know.
- `floor`: the lowest result that you accept. When you have no number, use "0 survivors that are a missing assertion". A percentage alone is a weak floor, because some mutants change nothing that a test can see.

No phase waits at a gate before it starts. When the floor is met and no weak test is left, nobody asks you, and you see the result in the pull request. When the first measurement finds a weak test, horch repairs it first. Phase 04 asks you about the measured result in 2 cases: the floor is not met and no repair is open, or a weak test is left after the second round. Look at these points before you answer:

- Is the scope of the 2 runs the same?
- Can you live with each fault that the suite still misses?
- Is the result below the floor? Only you can change the floor. When you accept, the measured result becomes the new floor. You can also ask for more tests and name them.

## When it goes wrong

- **The test command fails before the start.** Correct that first, for example with `wf-bug-fix`. Phase 01 cannot finish while the check is red.
- **A test is flaky.** The audit lists it and gives it no verdict. Phase 03 can repair a fault in the test. When the cause is in the product code, correct it in another run.
- **A survivor shows a real bug.** The report lists the bug, and no test states the wrong output as correct. Correct it with `wf-bug-fix` after this run.
- **The bug is a security hole.** The reports give only the number of such findings, and the orchestrator tells you the rest. Correct it before you make it public.
- **Nobody knows the right output.** The worker writes no test, and `docs/TESTING.md` lists the question. Decide what the code must do, and then ask for the test.
- **The mutation run takes too long.** Phase 02 makes the scope smaller and names each file that it left out. Phase 04 uses the same scope.
- **Phase 04 still asks for changes after the second round.** horch adds 1 more fix and 1 more measurement, and asks "Continue?" before they start. Read the lines that start with `- [ ]` in `docs/TESTING.md` first. A yes starts the 2 tasks. To stop with these findings, say no, and tell the orchestrator to cancel the 2 tasks. The run ends only after that, and the report keeps the line `Verdict: changes`.
- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **`plan` says that outputs exist already.** They are the reports of an earlier run, or a `docs/TESTING.md` of your own. Run the commands that the message prints. They move the old files and commit the move, and then you can plan again. When other files link to your own `docs/TESTING.md`, correct these links, because phase 04 writes a new file there.

The reports are on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/trust-the-tests`. This command prints the result:

```
git show fleet/trust-the-tests:docs/TESTING.md
```

## Next workflow

- `wf-bug-fix` for each real bug in `docs/TESTING.md`.
- `wf-refactor` when the tests now protect 1 area that you want to change.
- `wf-remove-technical-debt` or `wf-improve-code-quality` when the tests now protect a larger change.
- `wf-release-readiness` before a release.
