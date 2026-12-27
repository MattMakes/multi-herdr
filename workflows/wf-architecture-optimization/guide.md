# Optimize the architecture

## When to use it

Use it when an application works but is slow or hard to change: slow endpoints, pages or queries, module boundaries that drifted, or a system that gets slower as it grows.

Do not use it when the code is not slow and only hard to edit without fear. `wf-improve-code-quality` is for that.

## What you get

- Tests that pin the present behavior of the slow flows.
- A baseline profile, and a before and after value for each speed change. A change with no measured gain is reverted.
- An audit of the module boundaries, with a fix, an owner and a priority for each violation.
- Timeouts, bounded retries and metrics for each outbound call.
- An automated guard for each performance target.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools that build, test and profile your application.
- Access: a place where the slow flows can be measured. Query statistics go on outside production, unless you approve production.
- Cost: 8 tickets, or 7 without the data layer phase. Most of them change code, and most run one after the other.

## The phases

The behavior is pinned and the speed is measured before anything changes, because a later number means nothing without a baseline. The structure work comes before the speed work, so that the speed fix touches few lines. The top bottleneck is fixed before the rest of the data layer. Protection against slow dependencies comes after that. The budgets come last, when the targets are known to be reachable.

When the module layout is healthy and only speed hurts, the boundary audit stays a read-only report.

Run `horch workflow show wf-architecture-optimization` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks about the purpose of the system, the proof of slowness, the slow flows, the tests, the stack, the load, the outbound services and the modules in scope. Each answer goes to the phases that need it.

Answer yes to `data_layer` when the baseline shows time spent in the data layer. If you do not know yet, plan with no. The phase that removes the top bottleneck still covers the data layer.

You approve 2 times: the baseline and the pinned behavior before the first structural work, and the latency or throughput target before the speed work.

## When it goes wrong

- The baseline changes from run to run: use the same tool, workload and environment, and repeat the runs. A gain must be larger than the spread.
- A pinned test fails after a move: revert the move. The tests hold the old behavior, also where it looks wrong.
- The profile shows the data layer and you answered no: plan again with `--answer data_layer=yes`.

## Next workflow

- `wf-trust-the-tests` when you doubt that the pinned tests catch real faults.
- `wf-release-readiness` before you ship the faster version.
