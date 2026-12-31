---
name: codex-execpolicy
description: >
  Codex loads execpolicy rules at startup and refuses anything outside its
  sandbox that is not explicitly allowed. Every command a codex teammate is
  told to run in _base/fleet-worker.md must appear here, or the worker launches
  mute: unable to report, unable to close its own pane. These rules reach only
  the pane that needs them - horch gives each codex launch a private CODEX_HOME
  rather than adding to the operator's shared rules file.
rules:
  - pattern: '"horch", "tell"'
    justification: report to the orchestrator or message another fleet worker
  - pattern: '"horch", "note"'
    justification: record progress in the session ledger
  - pattern: '"horch", "skills", "read"'
    justification: read a catalog skill that the bundle does not hold
  - pattern: '"horch", "skills", "search"'
    justification: find the skills and teammates that match a task text
  - pattern: '"horch", "skills", "path"'
    justification: print a stable path to a bundled skill or its script
  - pattern: '"horch", "context"'
    justification: report the context size of the fleet's sessions
  - pattern: '"horch", "done"'
    justification: mark session done and close own pane
  # Each ledger command a worker runs has its own allow rule. The reason, and
  # why add, add-map and reopen are forbidden, is in the body ("For the
  # maintainer").
  - pattern: '"horch", "ledger", "claim"'
    justification: take the next task for this worker
  - pattern: '"horch", "ledger", "worktree"'
    justification: make, scratch or drop the worker's own worktree
  - pattern: '"horch", "ledger", "progress"'
    justification: record a milestone of the worker's task
  - pattern: '"horch", "ledger", "step"'
    justification: report 1 step of a skill the worker's task loaded
  - pattern: '"horch", "ledger", "status"'
    justification: read the board of the run
  - pattern: '"horch", "ledger", "show"'
    justification: read 1 task or worker with its history
  - pattern: '"horch", "ledger", "steps"'
    justification: read the finish steps of the worker's task
  - pattern: '"horch", "ledger", "debug"'
    justification: queue an error outside the worker's task for a debugger; it takes no check command
  - pattern: '"horch", "ledger", "pr-note"'
    justification: record the pull request note of the worker's task
  - pattern: '"horch", "ledger", "finish"'
    justification: run the finish steps, then land and push the worker's work
  - pattern: '"horch", "ledger", "done"'
    justification: finish the worker's task and close its pane
  - pattern: '"horch", "ledger", "handoff"'
    justification: hand the worker's task to a fresh worker and close its pane
  - pattern: '"horch", "ledger", "add"'
    decision: forbidden
    justification: a worker never queues a task, and its check command would run unsandboxed
  - pattern: '"horch", "ledger", "add-map"'
    decision: forbidden
    justification: a worker never queues tasks, and their check commands would run unsandboxed
  - pattern: '"horch", "ledger", "reopen"'
    decision: forbidden
    justification: a worker never reopens a task, and its check command would run unsandboxed
---
These rules are the only `horch` commands that a Codex worker may run outside
its sandbox. This text says how to run them, and how the list is kept.
- Sandbox: Codex lets a command of this worker write only inside its
  writable roots.
- Task ledger: the task list of the run. It is outside those roots, so each
  `horch ledger` command needs its own allow rule.
- Pane: the terminal that this worker runs in.

== For the worker ==
- Run every `horch` command as its own exec call. Do not join it to another
  command with `;` or `&&`, and do not add a pipe. An allow rule lifts the
  sandbox only for a command that is the whole exec call: a `horch ledger`
  command after `;` or `&&`, or with a pipe, runs in the sandbox and cannot
  open the ledger.
- When a joined `horch` command is refused, run it 1 more time alone.
- When a `horch` command is refused alone, it has no allow rule. Do not look
  for a way around the sandbox. Send BLOCKED: with the exact command and why
  you need it (fleet-worker.md, permission denial).
- `horch ledger add`, `add-map` and `reopen` are forbidden on purpose. When
  your task seems to need one, send QUESTION: to the orchestrator. The
  orchestrator queues and reopens tasks.
- 3 rules end work: `horch ledger finish`, `horch ledger done` and
  `horch done`. fleet-worker.md ("Fleet words", Closing) says which ones your
  task uses, and in what order.

== For the maintainer ==
Principle: allow only the commands that a worker runs on its own task. Forbid
a command that takes a command to run later, because that command would run
outside the sandbox. `add`, `add-map` and `reopen` take any `--check`
command, which `finish` would then run. `finish` runs a Codex worker's check
inside `codex sandbox` with the pane's profile; its git, push and gh
commands run outside the sandbox. On Windows every Codex session shares 1
rules file, so the broad `horch ledger` rule of a Codex orchestrator also
matches in a worker. horch writes only the allow rules to that shared file,
so the 3 forbidden rules do not stop a worker there.

Keep this list and fleet-worker.md the same. `horch teammates --check` fails
on an allow rule for a command that fleet-worker.md never names. Nothing
checks the other direction: when you add a command to fleet-worker.md, add
its rule here by hand.

The format below is how Codex takes rules today. When Codex changes it,
check the new format against the execpolicy documentation of the installed
Codex, and keep the principle. Each rule is rendered into this launch's own
`rules/horch.rules`, inside a private `CODEX_HOME` that lives only as long
as the pane, as:

    prefix_rule(
        pattern = [{pattern}],
        decision = "{decision}",
        justification = "herdr-fleet: {justification}",
    )

`decision` is `allow` when the rule does not set it. Codex takes the
strictest decision of every rule that matches a command, so a forbidden rule
beats any allow rule.
