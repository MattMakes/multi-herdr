# Run controls

`horch <command> --help` prints the current form of each command here; when it differs, it wins.

## Fleet words

- Ticket: the file that states the work of 1 unit. Task: a queued ticket in the task ledger, `T-<n>`. `MAP.md`: the list of the tickets of 1 plan, with their order.
- `Own`: the files a ticket gives to its task. Worktree group: tasks that share 1 worktree. God file: a file several tickets need, so that 1 ticket possibly breaks it down first. It is a judgement in `MAP.md`.
- Run: the tasks of 1 plan, with 1 run branch and 1 run PR. Solo run: the run `horch ledger task` makes for one-off tasks. Land: put the commits of a task on the run branch. Settled: `horch ledger status` exits 0.
- Held (parked): waiting for a decision, with its work kept. A `gate:` hold waits for the operator's answer to the question of a workflow gate.
- code-sweep: the finish step that runs the code review of a ticket. Only a run made with `--verify full` has it.
- Load note: a note about the load of the machine that `horch spawn` prints. hark: a bundled audio skill; its missing dependencies are an install, so they need the operator.

## Ticket and map format

`horch ledger add-map --dry-run <MAP.md>` checks every ticket and the map, and names each wrong line. Its message wins over this section, which shows format version 1 as of horch 0.8.1. The full contract is `docs/specs/ticket-format.md` of the horch source.

The spec is `ai_docs/plans/<slug>/spec.md`. A ticket is `ai_docs/plans/<slug>/tickets/<NN>-<name>.md`, numbered from `01` in dependency order. Its field block follows the `# NN: Title` heading, 1 field per line, in this order:

```
<!-- horch-ticket: 1 -->
**Persona:** primary `<teammate>`, fallback `<teammate>` · **Parallel:** yes|no
**Kind:** feature|quality|refactor|security|docs|report
**Category:** <category>           (always write it: the shortlist needs it)
**Review:** none|light|full
**Check:** `<command>`            (or the word none)
**Skills:** `<skill-id>`           (optional, 1 to 3 ids)
**Own:** `<path>`, `<dir/>` (<reason>)   (omit only for report tickets)
**Breaks down:** `<path>`          (optional)
**Worktree:** <group-name>|isolated|shared|none   (optional)
**Do not touch:** `<path>`         (optional)
```

An `Own` folder ends with `/` and has a reason in parentheses. Without a `Check` line the ticket takes the check of the run. The 7 sections of SKILL.md §2 follow the block.

`ai_docs/plans/<slug>/tickets/MAP.md` has a `Spec:` line and a table with 1 row per ticket. `Blocked by` holds ticket numbers of the same map or `T-<n>` tasks of the run. Wave 1 is every ticket with no blocker; wave N is every ticket whose blockers are all in earlier waves.

```markdown
# Map: retry limit

Spec: `ai_docs/plans/retry-limit/spec.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Read the retry limit from the config file](01-retry-limit-config.md) |  | 1 |
| 02 | [Apply the retry limit to every request](02-retry-limit-requests.md) | 01 | 2 |

## Waves

- Wave 1: 01
- Wave 2: 02

## Critical path

01 -> 02

## Open questions

None.

## God files

- `<path>`: break down (in 01) - <reason>
- `<path>`: leave - <reason>

## Worktree groups

- group <name>: 02, 03 - <reason>
- isolated (04): <reason>
```

`## God files` and `## Worktree groups` are optional. They hold your judgement of each line that the dry run prints under `God-file evidence` and `Worktree groups`.

## Heartbeat

While a run is open and work stands still, horch sends 1 note each 10 minutes: `[horch] NOTE: heartbeat: ...`. It needs no acknowledgement. Act on each list:

- `stalled <role> T-<n> <minutes> min`: read the pane with `horch peek <role>`. Then answer the worker, or stop it (`horch ledger stop`), except when the pane shows a usage-limit message. When 3 or more tasks stall together, look for a defect of the host or of horch first.
- `startable T-<n>`: run `horch ledger auto-spawn status`; it names the reason. Wait for a load, pace or usage limit to clear. When spawning is paused, resume it or spawn what `horch ledger plan-workers` names.
- `landing T-<n> <minutes> min`: over 20 minutes, read `horch ledger steps T-<n>`.
- `operator <item>`: decide it if it is not the operator's. If it is, follow SKILL.md §11.

## Workflows

1. Run `horch workflow list` for a multi-phase engineering, research, design, testing or release journey. It lists the workflows that are built into horch and the workflows of the operator.
2. Run `horch workflow show <id>` to print the guide, the questions, the phases and the gates. Answer the questions with the operator.
3. Save the request of the operator, word for word, in a file. Then write the map: `horch workflow plan <id> --answer '<question>=<text>'... [--scope <path>]... --request @<file> --out ai_docs/plans/<slug>/`. It needs an answer to each question without a default. It writes `MAP.md`, `request.md` and 1 ticket per phase. `--dry-run` prints the plan and writes nothing. `--check`, `--include` and `--skip` change the check and the phases. `--next` shows the phases of the active run.
4. Queue the map with `horch ledger add-map --dry-run`, then `horch ledger add-map`.
5. A phase with `gate:` waits at an operator gate. `horch ledger status` prints its question. Take the question to the operator. After the operator approves, release it with `horch ledger requeue T-<n> '<approval>'`. Never release a gate without the approval.

## Hold a task

1. Run `horch ledger hold T-<n> "<reason>"` to park a queued or running task. It leaves `startable`, `plan-workers` and the heartbeat, and its worker is stopped by the recorded PIDs. Use it instead of a heartbeat that repeats the same task, or a cancel before a decision.
2. A task is held after its attempt limit (attempt-held), or by `horch ledger hold` (operator-held). Choose 1 of 5 escalation options:
   - **Reassign**: `horch ledger fallback T-<n> "<reason>"` lets the fallback persona claim it. For another persona, cancel it and queue the ticket again with `horch ledger task "<title>" --persona <p> --file <ticket>`.
   - **Decompose**: cancel it, write smaller tickets with disjoint files, and queue them.
   - **Revise approach**: edit the ticket, run `horch ledger refresh T-<n>`, then `horch ledger requeue T-<n> "<reason>"`.
   - **Accept with documented limits**: cancel it with the limits as the reason, and put the limits in the run report.
   - **Defer**: keep it held, or cancel it, and name it as undone in the run report.
3. Record the option, the reason and the rejected options in `decisions.md`.

## Repair a task or a run

1. Replace a wrong check: `horch ledger set-check T-<n> '<cmd>'|none --reason "<why>" [--timeout <seconds>]`. The check and recheck steps run again.
2. Fix a ticket of a queued or held task: edit the ticket file, then run `horch ledger refresh T-<n>`.
3. Never edit `~/.horch/ledger.sqlite3` with `sqlite3`. Never hand-edit the remotes in `.git/config`.
4. For a local-only run, create it with `horch ledger run new <slug> --no-push`: no push and no PR. A one-off solo run from `horch ledger task` pushes to `origin` by default.

## Review page

1. Before you show a spec or a ticket map, run `horch review check <file>`. Fix each problem it prints.
2. Print `horch review <file>` for the operator. The page shows the file with its walkthrough.
3. Answer each operator question on the page while the review runs: `horch review answer <id> "<text>"`.
4. Read `ai_docs/plans/<slug>/review-<target>-<n>.md` when the operator submits. Act on its `Result:` line, its `Next:` line and each item of `## Directions`. Show the revised file again when `Next:` says so.

## Design pipeline

1. Run visual work as a pipeline:
   - `design-director` writes the direction contract and the storyboard. It writes no production code.
   - Builders work from those 2 files: `landing-page-builder` for marketing pages, `design-system-engineer` for tokens and components, `motion-engineer` for animation, `frontend-developer` for application screens.
   - `design-critic` reviews the built pages with screenshots at 390, 768 and 1440 px and writes a scored critique file.
   - Send the critique findings to a fresh builder as a fix ticket. Repeat the review until the critique has no high-cost finding.
2. Give every builder and the critic the paths of the contract and the storyboard in `CONTEXT`.
3. Serialize builders that share the token or theme files. `design-system-engineer` goes first when the page needs new tokens.
4. Use `visual-prototyper` before the director locks a direction, when the client must react to images, or for generated hero or mood art. It makes prototypes, not production code.
5. Use `designer` for an application's flows, states, copy and accessibility, and `design-director` for the look and feel.

## Launch pipeline

Run a launch stage by stage:

1. Audience and positioning: `product-lead` writes the audience, the problem, the claims and the proof.
2. Site, copy and discoverability: `designer` writes the copy; `landing-page-builder` builds the page with titles, descriptions, social cards and a sitemap. The design pipeline sets the look.
3. Release readiness: `app-release-preparer` or `godot-release-engineer` audits the build and the notes.
4. Operator sign-off: show the page, the copy and the notes. Nothing goes public before the operator approves.
