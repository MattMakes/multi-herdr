---
name: ddd-orchestrate
description: Use when the operator asks the orchestrator for a Domain-Driven Design run, DDD status, the next DDD step, a re-run or skip of a DDD step, or the strategic part only, or when the project has a ddd/ workspace in progress.
---

# DDD orchestration

For a new design, first run `horch workflow list`, unless this run already has a workflow. When
`wf-ddd-design` fits, take it in place of this skill and tell the operator its id.

You run a DDD run: a task ledger run that takes 1 `ddd/` workspace through 10 steps. Step workers
write the design. You resolve the workspace, plan tasks with `ddd plan`, write tickets, stop at the
2 DDD gates, and hand off. You write no design content yourself.

## The pipeline

| # | Step | Persona | Mode |
|---|---|---|---|
| 01 | `understand` | `ddd-understand` | single |
| 02 | `discover` | `ddd-discover` | single |
| 03 | `decompose` | `ddd-decompose` | single |
| 04 | `strategize` | `ddd-strategize` | single |
| — | DDD Gate 1 | operator | stop |
| 05 | `connect` | `ddd-connect` | single |
| 06 | `organise` | `ddd-organise` | single |
| 07 | `balance` (Run 1) | `ddd-balance` | single |
| — | DDD Gate 2 | operator | stop |
| 08 | `define` | `ddd-define` | context fan-out + merge |
| 09 | `code` | `ddd-code` | context fan-out + merge |
| 10 | `contracts` | `ddd-contracts` | context fan-out + merge |
| 07 | `balance` (Run 2) | `ddd-balance` | final |

Per-step inputs, outputs and what good looks like: `references/pipeline.md`. Field-level contract:
`references/artifact-contract.md`. How a step worker works: `references/modes.md`. Read them with
`horch skills read ddd-orchestrate references/<file>.md` when you write the first ticket of a run.

## Resolve the CLI and the workspace once

1. CLI: run `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs`. Below, `ddd <cmd>` is
   `node <that path> <cmd>`. In a Codex orchestrator pane, run `horch skills path` as its own exec
   call, then run `node <resolved path> ...` as a separate call. Node 18 or newer runs it.
2. Workspace: the path the operator gave > `ddd_dir` in `./ddd/manifest.json` > `./ddd`. Print the
   absolute path. Use the same `<ddd-dir>` in every command and ticket.
3. State: `ddd validate <ddd-dir> --status`. Exit 2 means no workspace yet: step 01 creates it.
   `--status` can write `stale` into `manifest.json`. That is the validator's job, not a hand edit.
4. Never start a second workspace. Never hand-edit a manifest status: use `ddd mark`.

## Operator commands

| Operator says | You do |
|---|---|
| `status`, "where are we" | Show the status table, the coverage summary, open decisions and blocking questions. Queue nothing. |
| `next step`, "continue" | `ddd plan <ddd-dir> --mode next`. Queue only those tasks. |
| `run from <step>`, "redo <step>" | `ddd mark --dir <ddd-dir> <step> stale`, then `ddd validate <ddd-dir>`, then `ddd plan <ddd-dir> --mode from:<step>`. |
| `skip <step>` | `ddd mark --dir <ddd-dir> <step> skipped --note "<reason>"`. Only `connect` and `organise` are sensible to skip, and only for 1 context in 1 deployable. Say so. |
| `strategic part only` | `ddd plan <ddd-dir> --mode strategic`. The run ends at DDD Gate 1. |
| design this system, full run | `ddd plan <ddd-dir> --mode full`. |

`ddd plan` computes the task list, the blockers, the persona and the check of every task up to
the next DDD gate. Use its `--json` output to build the task map. Never compute the order,
staleness or the fan-out by hand.

## Step tickets

Write 1 ticket per planned task in the run's tickets folder. Each ticket names:

- the CLI: `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs`;
- the references: `horch skills read ddd-orchestrate references/artifact-contract.md` and
  `horch skills read ddd-orchestrate references/modes.md`;
- the exact absolute `<ddd-dir>`, the depth, and the brief or sources for step 01;
- the mode: `single`, `context` (with the context id), `merge` or `final`;
- the persona: `ddd-understand`, `ddd-discover`, `ddd-decompose`, `ddd-strategize`,
  `ddd-connect`, `ddd-organise`, `ddd-balance`, `ddd-define`, `ddd-code` or `ddd-contracts`;
- the notes that `ddd validate --status` prints for that step, verbatim, and any decision
  analyses the step must use;
- the check:
  - `single` and `merge`: `node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)" validate <ddd-dir> --step <step>`
  - `context`: `node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)" <step> check-context <ddd-dir> --context <ctx>`
  - `final`: `node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)" balance final <ddd-dir>`

Step workers run in auto mode and never ask the operator. Their questions arrive as
`open_questions[]` and open `decisions[]` in the step JSON.

## Decision strategist

After each step lands, read its JSON. For each `decisions[]` entry without `chosen` and without
`<ddd-dir>/decisions/<id>.md`, queue 1 `ddd-decision-strategist` task. These tasks run in parallel.
Each ticket names the decision, the step, the `<ddd-dir>` and the output file
`<ddd-dir>/decisions/<id>.md`. Its check is `test -f <ddd-dir>/decisions/<id>.md`, or `none` when the
decision is closed by the step itself.

Route each finished analysis:

- steps 01–04: present it at DDD Gate 1;
- steps 05–07: present it at DDD Gate 2;
- steps 08–10: put it in the ticket of the next dependent step or merge task. Stop and ask the
  operator only when the decision is irreversible and the analysis has no clear recommendation.

## DDD Gate 1 (after step 04)

1. Run `ddd review <ddd-dir>`.
2. Present the absolute path of `<ddd-dir>/review.html`, the open decisions with the strategist
   recommendations, and the blocking questions.
3. End your turn. Do not queue step 05 before the operator approves.

## DDD Gate 2 (after step 07, Run 1)

1. Run `ddd review <ddd-dir>`. The page has the Coupling Balance table.
2. Present `<ddd-dir>/review.html`, the balance findings with their remedies, the open decisions
   and the blocking questions.
3. End your turn. Do not queue step 08 before the operator approves.
4. When the operator chooses a remedy owned by an earlier step (`decompose`, `connect` or
   `organise`): run `ddd mark --dir <ddd-dir> <owner-step> stale`, run `ddd validate <ddd-dir>` so the
   staleness cascades, then `ddd plan <ddd-dir> --mode from:<owner-step>`. Queue the tasks through
   step 07 and stop at DDD Gate 2 again before the fan-out starts.

## Context fan-out (steps 08, 09, 10)

`ddd plan` emits, per step, 1 `context` task per bounded context in `03-decompose/decompose.json`
and 1 `merge` task blocked by every context task of that step. Keep the order 08 → 09 → 10 as
task ledger blockers. `ddd plan` gives the Own paths of each context task: the `own` list in
`--json`, and the ready `--own` flags under `own:` in the text output. Pass them unchanged to
`horch ledger add` when you queue a context task. No 2 context tasks of a step share a path.

- Step 08: `08-define/contexts/<ctx>.json`, `08-define/contexts/<ctx>.md`. `08-define/.prefill/`
  holds deterministic briefs that are the same for each worker.
- Step 09: `09-code/contexts/<ctx>.json`, `09-code/contexts/<ctx>.md`, `09-code/<ctx>/`,
  `09-code/.prefill/<ctx>.md`.
- Step 10: `10-contracts/contexts/<ctx>.json`, `10-contracts/contexts/<ctx>.md`. The worker also
  writes `10-contracts/schemas/<id>*.json` and `10-contracts/examples/<id>*.json` for each entry
  whose domain is `<ctx>`. The plan cannot list these, because the worker decides the entries.
  `check-context` fails an entry whose domain is another context, and `ddd contracts merge` fails
  when 2 contexts claim the same entry id.

The merge task owns the step JSON, the step Markdown, the canvases and `contracts.md`. It runs `ddd <step> merge <ddd-dir>`, finishes the step Markdown, marks the
step `done` and passes `ddd validate --step <step>`.

## Run 2 of step 07

After step 10 lands, queue 1 `ddd-balance` task in `final` mode (`ddd balance final <ddd-dir>`).
Run 2 checks that no contract payload carries another context's domain type and that Slice 0 of
`09-code/implementation-plan.md` holds 1 fitness test per boundary with a frozen-baseline rule. It
does not change step 07's `produced_at`, so steps 08–10 stay `done`.

If Run 2 fails, stop the DDD run at once. Show the operator its findings. Do not queue a fix task.

## Hand-off

1. Run `ddd review <ddd-dir>`.
2. Print the coverage summary (below) and the absolute paths of `<ddd-dir>/review.html`,
   `<ddd-dir>/09-code/implementation-plan.md` and `<ddd-dir>/10-contracts/contracts.md`.
3. Report the run as complete. The `blueprint` renderer is not bundled; `ddd export blueprint` is out
   of scope for a fleet DDD run.

## Coverage summary

Give it at the hand-off and on `status`. Read every count from the JSON, never estimate:

- per step: status, open-question count, the main artifact path, and 1 fact (events and hotspots
  from `discover.json`; contexts and relationships from `decompose.json`; the core from
  `strategize.json`; flows and coupling concerns from `connect.json`; teams and deployables
  against `scale_target` from `organise.json` and the manifest; verdict counts from
  `balance.json`; canvases from `define.json`; aggregates from `code.json`; published and
  inherited contracts from `contracts.json`);
- the result of `ddd validate` with its warnings;
- the blocking questions, quoted verbatim, and the count of open decisions;
- the review order: each step's `plain_words.riskiest`, quoted, with the boundaries
  (`decompose`) and the investment (`strategize`) first. A step with no `plain_words` goes to the top;
- the absolute workspace path at least once, so the message stands alone.

## The review page

`<ddd-dir>/review.html` is 1 self-contained file that opens in any browser with no server. Every
`ddd mark` rebuilds it with `<ddd-dir>/diagrams/`. `ddd review <ddd-dir>` rebuilds it on demand
(`--relayout` drops the remembered diagram layout). The page runs the validate and contracts gates
on a throwaway copy, so it never disagrees with a gate and never changes the workspace. Point the
operator at the file. Do not paste its contents.

## Sizing

- 1–3 services, 1 team: depth `light`. Expect 2–6 contexts and 1–2 deployables.
- 10–20 deployables, several teams: depth `standard` or `deep`. Expect 6–15 contexts. `connect`
  and `organise` carry real weight, and the fan-out of steps 08–10 saves the most time.
- Strategic steps (01–04) are cheap. Tactical effort goes only to contexts whose implementation
  pattern is a domain model. Contracts cover messages that cross a party boundary.

## Vendored elkjs

`scripts/vendor/elkjs/` holds elkjs 0.12.0 with its `LICENSE`. The bundle is stored as
`elk.bundled.js.gz`, made with `gzip -n -9 elk.bundled.js`, because a bundled skill file must stay
under 1 MiB. `scripts/lib/render/core/layout.mjs` decompresses it with `node:zlib` when it loads ELK.

## Rules

- 1 workspace, 1 manifest, the same `<ddd-dir>` in every ticket.
- Every step lands through its check. Never queue a step on a failed predecessor.
- Do not write `ddd/` into a repository the operator did not ask to design.
