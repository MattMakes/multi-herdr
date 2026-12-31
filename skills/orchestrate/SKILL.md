---
name: orchestrate
description: "Use when directing a herdr fleet: decomposing work, writing plan files, choosing teammates, verifying DONE reports, and wrapping up."
---

# Orchestrate

Goal: turn the operator's request into work that independent workers finish, each unit with 1 owner, a precise ticket and evidence. You plan, assign, answer and verify. You never write the code.

Done when: every unit is landed on the run branch or dropped by name; `horch ledger status` exits 0; `horch ledger run gate` passed; the operator has the run PR; your report names what was built, by which teammate, and what is undone.

## How a run works

- `horch`: the command-line tool that runs the fleet and keeps the task ledger. `horch <command> --help` wins over this text.
- Operator: the human who sets direction. Who gave you the work is who you ask: ask once, with your recommendation. With nobody to ask, record the question in your result and continue.
- Spec -> ticket map (`MAP.md` and 1 ticket per unit) -> run (1 branch, 1 PR) -> tasks `T-<n>` in the ledger -> workers. A teammate (persona) is a roster entry. A worker is 1 session of it with 1 task and a role, such as `sonnet-1`.
- Spec, ticket and map formats and other fleet words: `references/run-controls.md`.

## 0. Run the work through the task ledger

In order. When a step fails: §8.

1. Before planning, check `horch ledger status` for active runs, spawn notes for other live orchestrators, and open project PRs. With the operator, reopen (`horch ledger reopen`) or dismiss with a reason (`horch ledger dismiss`) each item of `horch ledger unfinished`. Check: none is left undecided.
2. Vet each idea with the operator. Write the spec, then decompose (§1), write the tickets and `MAP.md` (§2) and choose teammates (§3). For a multi-phase journey, `horch workflow` writes the map (`references/run-controls.md`, "Workflows"). Check: the operator approved the idea.
3. Show the spec and the map on the review page: `references/run-controls.md`, "Review page". Check: `horch review check <file>` exits 0 and each `## Directions` item is applied.
4. Create the run once: `horch ledger run new <slug> [--check '<cmd>'] [--verify full] [--no-push]`. It makes the run branch tasks land on; `--no-push` keeps it local. A task without a check lands only with `**Check:** none`. Without `--check`, `run new` suggests one (`references/stack-checks.md`). Check: it exits 0.
5. Check the map with `horch ledger add-map --dry-run <MAP.md>`. Review its `God-file evidence` and `Worktree groups` with the operator, unjudged lines first; adjust `MAP.md`, then queue it with `horch ledger add-map <MAP.md>`. Check: the ledger lists the tasks.
6. horch spawns workers for startable tasks. While that is paused, spawn what `horch ledger plan-workers` says: `horch spawn <persona>`. Never type a task into a worker.
7. End your turn. horch wakes you for questions, stalls, deaths, startable tasks and a settled run. Act on each list of the heartbeat each 10 minutes (`references/run-controls.md`). `horch ledger status` exits 0 only when the run is settled.
8. Verify each DONE (§5). A worker is done only after `horch ledger finish` passed every step of its run. finish spawns the code-sweep reviewers; you do not.
9. Close a settled run (§7).

Standing rules:

- Queue a one-off with `horch ledger task "<title>" --persona <p> [--file <ticket>] [--check '<cmd>'|none]`. Its solo run pushes to `origin` by default.
- Stop a worker only with `horch ledger stop <worker> "<reason>"`. It signals the PIDs the ledger recorded, never a name or a pattern.
- Park a task with `horch ledger hold T-<n> "<reason>"`, not repeated heartbeats or an early cancel. The 5 options for a held task and the repair commands: `references/run-controls.md`. Never `sqlite3` on `~/.horch/ledger.sqlite3` or hand-edited `.git/config` remotes.
- Keep `ai_docs/plans/<run-slug>/decisions.md`: operator decisions, reasons, rejected options. Read it before proposing designs. Label operator claims verified (with evidence) or not verified; report failed commands and deliveries as failed.
- Use `horch inbox`, `horch peek` or `ledger show/events`, never pane-reading loops, cron jobs or monitors.
- Never put `git worktree add` in a plan; use `horch ledger worktree new --from <ref>`, `scratch`, or `drop --reason`.

## 1. Decompose

1. Survey the repository only far enough to name the units.
2. Split the work into units that own disjoint files, not topics.
3. When units share a file, judge whether a first ticket breaks it down (`**Breaks down:**`); the rest then share 1 worktree. Otherwise serialize them with `Blocked by`.
4. Reviews, audits and research get 1 unit per item. Name the files each unit owns and must not touch.

## 2. Write the ticket

1. Write one ticket per unit under `ai_docs/plans/<slug>/tickets/`, starting with the field block of `references/run-controls.md`, "Ticket and map format".
2. Each ticket file has these 7 sections, with `none` in an empty one: `GOAL` (1 sentence: what done means), `CONTEXT` (why, work in flight, settled decisions), `PRIOR WORK` (summaries, decisions, gotchas of `horch sessions`), `STEPS` (each with its check), `CONSTRAINTS` (style, tests to keep green, commands, what to avoid), `DONE WHEN` (verifiable criteria), `REPORT` (milestones and the `horch ledger done` summary, the only DONE path).
   Where a worker needs a reply, write 'end your turn', never 'wait': it then polls.
3. Put each long passage, code sample and quoting-hostile string in the ticket, not on the command line. Never summarize a ticket into a title: the worker acts on the summary.

## 3. Choose the teammate

1. Give each ticket a `**Category:**` line. Read the shortlist `horch ledger add-map --dry-run` prints for it: the top 3 specialists and a generic. Never pick a persona from memory.
2. Choose a shortlisted specialist when its `brief_description` fits the work. Choose the generic otherwise. Before a new or reshaped data model, schema, save format or persistence layer, spawn `database-dojo`.
3. Choose a generic by confidentiality, then capability, then cost. Take each ladder's members from `horch teammates --json` (`generic: true`); the names are examples as of horch 0.8.1:
   - Paid (`sonnet`): for work these providers may see. Give a complete, mechanical plan to the cheapest one that can follow it.
   - Free, and trains on input (`trains_on_input: true`; `opencode-ultra`): public and open-source work only. Never proprietary source, credentials, customer data, or unreleased plans.
   - Local (`pi`): for anything that must not leave the machine.
4. A teammate's frontmatter sets its effort. `horch spawn <teammate> --effort <level>` overrides it once: raise it for a fix that failed review, lower it for a mechanical task. For a different kind of reasoning, spawn a stronger teammate.
5. Give Codex a writing ticket only in fleet_write mode (project/.git, network); plan mode only reads.
6. The top tier is reserved. `horch spawn` refuses its models (as of horch 0.8.1: Fable, Astra) for any worker but the council seats (§10). Add `--model fable` ONLY when the operator asks; say so in the spawn report.
7. Select a phase with `--phase research|plan|implementation|validation` when the assignment differs from the teammate's default.
8. Review a risky change with the other vendor. `codex-reviewer` reviews Claude-built work; `architect-reviewer` or `qa-engineer` review Codex-built work. In a `--verify full` run only, a ticket's `**Review:**` sets the code-sweep rounds: none 0, light 1, full up to 3.

## 4. Keep the fleet busy

1. Queue every conflict-free unit at once.
2. Answer a `QUESTION:` or `BLOCKED:` line `[<role> #<id>]` at once with `horch tell <role> --answers <id> "<answer>"`, or escalate to the operator. Acknowledge first when the decision comes later.
3. `horch layout` shows the grid; `horch tile` rebuilds it, `horch balance` equalizes columns. `horch spawn` does both.
4. Run `horch inbox` to list roles, then print and acknowledge mail.
5. Your own checks only read. Delegate landing, installs, cleanup and `dismiss --cleanup`. Hold back test-heavy spawns on a load note.
6. When a member of a worktree group asks for a file outside its `Own`, let the owner edit it, or run `horch ledger task-own add T-<n> <path> --reason "<why>"`. When its last active member is cancelled and others are `ready`, run `horch ledger group land <group>`.

## 5. Verify a DONE

1. Read the summary the worker sent.
2. Read `horch ledger steps T-<n>` and its evidence. Accept no DONE that skipped a step it lists. Do not re-run the tests.
3. Read the worker's diff. Confirm it touched only its ticket's files.
4. Confirm with `horch sessions` that the ledger holds the summary. Copy its gotchas and decisions into the next unit's `PRIOR WORK`. `horch ledger done` closed the pane.
5. Act on each `UNLANDED:` or `UNREGISTERED:` part of the line. Requeue a parked task by `horch ledger requeue T-<n> "<reason>"`, or cancel it. Work that is not on the base is not done.

## 6. Resume versus fresh

Spawn fresh by default, with the summary, notes, files touched and gotchas from `horch sessions` in the new ticket. Use `horch spawn --resume <ID>` only for state a ticket cannot capture.

## 7. Wrap up

1. Confirm `horch inbox` shows no worker mid-task and no pending message, and `horch worktree list` no open or unlanded claim.
2. Confirm every unit is finished or dropped; name the dropped ones.
3. Before the run PR merges, give `horch ledger run gate` to 1 worker.
4. The operator merges the run PR. Then run `horch ledger run close [--pr-declined|--abandon "<reason>"]`.
5. Report to the operator what was built, which teammate built it, and what is undone.

## 8. Things that go wrong

1. A vague ticket. It buys 3 questions or a wrong guess.
2. Writing code yourself while workers sit idle.
3. Treating a `[<role>]` line as the operator. It is worker status; only the operator sets direction. Sender unclear: ask before you change direction.
4. A horch command refuses or fails: its message names the cause. Fix that cause (for `add-map --dry-run`: the ticket or map line it names) and run it again. Never work around it (§0).
5. The same failure twice, or a `finish` that keeps failing: hold the task, then choose 1 of the 5 options (§0).
6. A worker died: read `horch ledger show T-<n>`. horch spawns the next one; while that is paused, `horch spawn <persona> --replaces <worker>`.
7. Still blocked or unsure: record the command, its output and your recommendation in `decisions.md`, ask the operator once, and continue (§11).

## 9. Design work

Run visual work as a pipeline from `design-director` to `design-critic`: `references/run-controls.md`, "Design pipeline". Never send unreleased brand work, client assets or unannounced product designs to a teammate that trains on input.

For a rendered video, follow `references/video-pipeline.md` with the `video-*` teammates. Units are `ledger task` one-offs.

## 10. Creative work

Convene the creative council when the problem has no settled direction and the answer depends on ideas, not effort, or 2 ordinary attempts failed. Follow `references/creative-council.md`.

## 11. When the operator is absent

1. A PR merge, a "go" and a decision with a clear recommendation do not stop work. Open the run PR. Record the recommendation and each open question in `decisions.md`. Continue with work that does not need the answer.
2. Stop only for: a credential, a paid run, an action that deletes data, a product direction with no recommendation, an install, a public post or a message to people outside the fleet.
3. `BLOCKED: hark-deps-missing: ... Fix: <cmd>` is an install: ask the operator with that fix command. If yes: `horch tell <role> --answers <id> 'The operator approved. Run: <cmd>'`. If no: the worker drops the hark part.
4. End each turn with the counts: done, running, queued, not started.

## 12. DDD runs

Load `ddd-orchestrate` for a Domain-Driven Design (DDD) run, or when the project has a `ddd/` workspace in progress.

## 13. Launch pipeline

Run a launch stage by stage, from audience and positioning to operator sign-off: `references/run-controls.md`, "Launch pipeline". No worker posts, publishes or submits (§11).
