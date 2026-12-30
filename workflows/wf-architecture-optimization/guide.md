# Optimize the architecture

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-architecture-optimization`.

## When to use it

Use it for an application that works but is slow and hard to change:

- several endpoints, pages or queries are slow
- the module boundaries drifted, so that each speed fix touches many files
- the system gets slower as it grows

Use another workflow in these cases:

- Only 1 named operation is slow and the structure is healthy: `wf-performance-fix`. It is much shorter.
- The code is not slow, and only hard to edit without fear: `wf-improve-code-quality`.
- The application is not built yet: `wf-design-code-architecture`.

## What you get

- `docs/opt/09-result.md`, the proof: each slow flow before and after, measured on the same host, against the target that you approved.
- The faster code. A speed change with no measured gain is reverted.
- Tests that pin the behavior of the slow flows, so the answers of the application stay the same.
- `docs/ARCHITECTURE.md`, an audit of the module boundaries. The violations on the slow flows are fixed. The others are a list with an owner and a priority.
- `docs/RELIABILITY.md`, with timeouts, bounded retries and metrics for each outbound call.
- An automated guard for each target, or the reason why there is none, in `docs/opt/08-budgets.md`.
- A pull request of the run, when the repository has a remote.

The workflow does not deploy, and it changes no production database.

## Before you start

**Request.** Name the slow flows and what you want to change in the structure. Give a target when you have one, for example "the order list in less than 200 ms". When neither the request nor the answers name a slow flow, phase 01 stops and asks.

**Check command.** The repository needs 1 command that runs its tests, and the command must pass now. horch finds it for a Rust, Godot or Swift package. For another repository, pass it with `--check`. When the application has no tests, name the command that will run them, such as `npm test`. Phase 01 then writes the first tests, and its task is not done before the command passes.

**Toolchain.** The workflow adds no program. The host needs the tools that build, test and measure your application.

**Access.** Phase 01 needs a place outside production where the slow flows run with data of a real size. The workers make this data, and use a local stand-in for each outbound service. They ask you before they turn on query statistics in production.

**Private facts.** When the repository has a remote, horch pushes the run branch each time a task lands. Write no customer name, no secret and no private trace in the request or in an answer.

**Existing documents.** The run writes `docs/PERFORMANCE.md`, `docs/TESTING.md`, `docs/ARCHITECTURE.md` and `docs/RELIABILITY.md`. When 1 of them exists, `horch workflow plan` stops and names it. To extend your document, add `--keep-report <path>`. The run then keeps the sections that it does not own. When the file is from an earlier run, use the commands that `plan` prints to move it away.

**Start.** 8 questions have no default, because a wrong guess spoils the baseline. Give your request and all answers:

```
horch workflow plan wf-architecture-optimization \
  --request '<what is slow, and what must change>' \
  --answer purpose='<what the system does, and what slowness costs>' \
  --answer evidence='<metrics, traces or complaints>' \
  --answer slow_flows='<the flows and their modules>' \
  --answer test_suite='<does it exist, does it pass, its command>' \
  --answer stack='<language, framework, database, cache, hosting>' \
  --answer load='<mean and peak requests per second, data size, growth>' \
  --answer outbound_services='<services that the app calls, or none>' \
  --answer modules='<modules in scope, and frozen modules>' \
  --answer data_layer=yes \
  --check '<command that runs all tests>' \
  --out ai_docs/plans/my-speed-run/
```

Replace `my-speed-run` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. To see the plan and write nothing, replace the `--out` line with `--dry-run`.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-speed-run/MAP.md` in a run with the same check command, because the last gate of the run uses it. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Cost.** This is a long run. The estimate for a small application, with the data layer phase, is 29 sessions and 88 USD at list price, with no fix round. Each fix round adds about 13 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

The phases run one after the other, because most of them change the same code.

1. **Know the start (01).** The behavior is pinned and the speed is measured before anything changes. A later number means nothing without a baseline, and nobody can record the old behavior after the first change.
2. **Repair the structure (02, 03, 04).** The structure comes before the speed, so that a speed fix touches few lines and each fix is easy to undo. When the structure is healthy, these phases change no code and say so.
3. **Make it fast (05, 06).** The largest measured cost comes first, also when it is in the data layer, and then the next one, until each target holds. Phase 06 then takes the other findings of the data layer. It runs only with `data_layer=yes`.
4. **Keep it fast (07, 08).** The timeouts come from the target, so they wait for it. The guards come last, when the code meets the targets.
5. **Judge the result (09).** A worker that wrote none of the speed fixes measures the first version and the present version in turn, on the same host. A busy computer then slows both values and not only 1.

## Questions and gates

8 questions ask for facts: `purpose`, `evidence`, `slow_flows`, `test_suite`, `stack`, `load`, `outbound_services` and `modules`. Write "I do not know" when you do not know, and never guess a number. Name each frozen module in `modules`, because no phase changes it.

`data_layer` is a yes or no question with the default `no`. Say `yes` when a trace, a slow query log or a profile shows time in the database. With `no`, phase 05 still fixes there what a target needs, but nobody works on the other findings of the data layer.

The run stops 2 times for you. No gate has a time limit or a default answer. The reports are on the run branch, and not in your folder. `horch ledger status` prints the name of the branch, for example `fleet/my-speed-run`. To read a report, run:

```
git show fleet/my-speed-run:docs/PERFORMANCE.md
```

1. **Before phase 02:** "Confirm baseline measurements and pinned behavior before optimizing?" Read `docs/PERFORMANCE.md` and `docs/TESTING.md`. Check these points:
   - The top of `docs/PERFORMANCE.md` names no wrong answer. If it names 1, see "When it goes wrong".
   - The slow flows are the ones that your users complain about, and the values look like what they see.
   - Each flow that must not break is in the coverage map of `docs/TESTING.md`.
2. **Before phase 05:** "Confirm target latency/throughput budget from baseline?" Give the numbers in your answer, for example "yes. The order list needs less than 200 ms at the 95th percentile, with 20 requests per second". With a plain yes, the run takes the targets that `docs/PERFORMANCE.md` proposes. The final review measures against these numbers, so choose what your users need, and not the best value that you can imagine.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **An answer was wrong.** Say no at the first gate and tell the orchestrator the right answer. It cancels the tasks that wait, plans again into a new folder, and queues the new map. The most frequent case is `data_layer=no` with a profile that shows the database. To keep the finished baseline, the new plan needs `--skip 01`. The question of the first gate stays.
- **The baseline changes from run to run.** Close other programs, or use a quieter host. A gain counts only when it is larger than the spread of the runs.
- **A pinned behavior looks like a bug.** The tests keep it, and `docs/TESTING.md` lists it. Do not fix it in this run. Start `wf-bug-fix` after the run.
- **A pinned test fails after a change.** The worker undoes the change. Never approve a new expected value to make a test pass. The only exception is a list limit that you approved.
- **A speed change has no gain.** The worker reverts it, records the values and tries the next fix of the list in `docs/opt/05-bottleneck.md`.
- **A worker asks to limit a list or to use production.** Decide it as the owner of the product. A limit on a list changes what your users see.
- **The final review asks for changes.** horch adds a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks you if the run continues. Read the open lines `- [ ]` of `docs/opt/09-result.md` first. A yes starts the docs step with these findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue the fix and a new review.
- **The final review finds a fault in the baseline.** No fix changes the baseline, because that can fake a gain. The review asks you, with the fault and the correct measurement. After your answer, it measures the first version and the present version again, and writes the new values under "Corrected baseline" in `docs/opt/09-result.md`.
- **The target is out of reach.** When no fix is left, the final review sends you the best value as a question before its verdict. Accept that value as the new target, or name a change that you permit, such as a cache or a list limit.
- **You want to undo 1 speed change after the merge.** `docs/opt/05-bottleneck.md` and `docs/opt/06-data-layer.md` list each change. For an index or another schema change, use the way back that the report gives.

## Next workflow

- `wf-performance-fix`: for 1 more slow operation, later.
- `wf-bug-fix`: for each bug that the pinned tests recorded.
- `wf-trust-the-tests`: when you doubt that the pinned tests catch real faults.
- `wf-remove-technical-debt`: for the violations that this run left in the list.
- `wf-release-readiness`: before you ship the faster version.
