# A Codex pane leaves its sandbox by an exact execpolicy prefix and changes mode through its TUI

A Codex pane runs every command in Codex's sandbox unless an execpolicy
`allow` rule matches it. A write pane has the network only through the proxy
of Codex, which closes the Unix sockets of the host, so herdr's socket and the
channel relay are unreachable from it. A rule lifts the sandbox only
for a command that matches the rule's prefix on its own, as the whole exec
call (#181). A `horch spawn` at the end of a script with a heredoc, or
with inline variables, still runs sandboxed. Codex sets `CODEX_SANDBOX` in
every command it runs sandboxed, and horch turns a herdr failure under
that variable into a hint that ends with the exact plain command to run
alone. Without the hint a Codex orchestrator reported the fleet BLOCKED,
and a worker that set the fleet variables inline lost its report.

A Codex teammate with `permission_mode: plan` runs read-only: a plain
`horch note` records through the execpolicy rule, but a compound one and
the handoff file fail. `horch mode <role> write|plan` switches such a pane
to write and back by driving Codex's TUI: it types `/permissions`, moves
the cursor to the target item by its label, checks the cursor line before
it presses Enter, and confirms the result with `/status`. Codex switches
its sandbox at run time only this way, and both commands are local to the
TUI and cost no model turn.

## Consequences

- `network.enabled=true` alone also opens every Unix socket of the host, so a
  pane, its check, its sweep and its hooks always get the proxy. A program that
  does not use the proxy variables gets no network. A server on localhost works.
- On macOS a program can still use a Unix socket below the temp folder of the
  panes. On Linux Codex refuses every Unix socket when the proxy is on, and
  `git` over ssh fails there. `git` over https works on both, and
  `horch ledger finish` pushes outside the sandbox.
- The proxy ends with the pane, and a command that a rule lets out of the
  sandbox gets its variables too. So a detached child of horch drops them
  (`remove_codex_proxy`).
- A teammate that chooses `danger-full-access`, or a permissions profile of the
  operator, keeps the network of that choice.
- When several execpolicy rules match a command, Codex takes the strictest
  decision, so a `forbidden` rule beats any `allow` rule, whatever their
  order.
- Codex refuses any command its execpolicy does not name, and an
  orchestrator runs a different command set than a worker. A Codex
  orchestrator pane gets the orchestrator rule set and any other pane the
  worker set, never both.
- An allow rule runs a Codex worker's `horch ledger <sub>` outside its
  sandbox, and `horch ledger finish` runs a task's check command there. So
  no allow-listed ledger subcommand may accept `--check`, and every allow
  rule names a real subcommand. The test
  `no_allowed_ledger_subcommand_takes_a_check_command` reads this from the
  clap definition.
- The message for a missing `HORCH_*` value names what sets it and tells
  the worker never to set it inline: a Codex worker that does so runs the
  command sandboxed, where its report cannot get out.
- A Codex shell environment policy can drop an inherited variable, so a
  launch sets the verify profile variable explicitly.
- A sandboxed caller cannot write the task ledger. The worktree triage
  then opens the ledger read-only instead of failing, and the state sweep
  of `horch spawn` is skipped and left for the next spawn outside a
  sandbox.
- The worktree steward has no Codex fallback, because the Codex sandbox
  cannot write the task ledger. When the Claude pool is exhausted,
  `horch fleet` starts no steward and says why.
- `horch compact` switches a `plan` Codex pane to write with the same
  switch before it sends the compaction request, because a read-only pane
  cannot write its handoff file.
