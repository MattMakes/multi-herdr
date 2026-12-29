# Run controls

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
