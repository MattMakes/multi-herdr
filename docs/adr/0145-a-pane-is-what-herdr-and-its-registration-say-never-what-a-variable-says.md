# A pane is what herdr and its registration say, never what a variable says

horch asks herdr whether a pane exists and what it runs, and trusts that
answer over any file it recorded. Every such call has a deadline, because
herdr can accept a call and never answer. A call killed at the deadline
reads every pane as unknown, so a hung herdr never keeps pending mail from
printing (`horch inbox`, `horch peek`).

Who a pane acts as comes from the role the workspace registered on it and
from the brief horch wrote for that role, never from a flag or an
environment variable. `HORCH_ROLE` and `HERDR_PANE_ID` are not proof of
identity, because any worker can set them. This is what lets `horch spawn`
make its 1 exception to "a spawn carries no task text" (TRF-43): a
`spawn_only` controller may send a brief to a role whose pane has
`horch_access: report`. Such a pane's socket takes only progress, tell and
done, so it cannot claim a task, and the brief is its task. The controller
is the caller's registered pane, its brief and that teammate's globs, and
the caller must run inside the agent process that horch recorded for the
controller's ledger row.

The same rule covers a pane that herdr restores. After a herdr server
restart, herdr resumes agent panes by itself (#125,
`resume_agents_on_restore`, on by default). A resumed agent runs without
`horch worker`: it has no `HORCH_*` identity and no relay, and it starts
from the herdr server's environment, which horch does not scrub. horch
lets such a pane act only as the worker its registration names.

## Consequences

- herdr can hang while its server restarts, which is exactly when a
  restored pane looks up its identity. That lookup uses a short timeout.
- A mailbox pane id file can outlive its herdr pane. The courier treats a
  pane that herdr does not answer for as no target, and skips a role whose
  pane herdr no longer answers for.
- herdr reports the caller's pane in its internal form (`p1`), while the
  mailbox registers the public form (`w1:p1`). The check of who may
  acknowledge the orchestrator's mail compares both forms. A pane outside
  the fleet, or a fleet with no registered orchestrator, may acknowledge
  it. Any other pane that is not the registered orchestrator's may not, so
  a resumed worker pane cannot consume it (#125).
- A pane with no registered role is no caller (the orchestrator, an
  operator shell) and spawns without limits. A worker pane whose brief
  cannot be read is refused, because its `spawn_only` and sandbox limits
  are unknown.
- A `spawn_only` caller is refused a name that matches none of its globs,
  `--resume`, and a roster folder other than the one its brief names.
- Claude Code's macOS sandbox blocks the full process-info query for its
  agent process and for the caller's ancestors. The proof that the caller
  runs inside the recorded agent falls back to sandbox-safe queries that
  still prove the agent's exact start time and walk the parent chain.
  Before that fallback the walk refused valid briefs.
- `horch fleet` and `horch doctor` warn while herdr's restore is on, and
  tell the operator to set `resume_agents_on_restore = false` under
  `[session]`. The warning names the forbidden variable that the herdr
  server's environment can carry and never reads it.
- Only a pane that herdr shows running an agent is adopted. An operator's
  shell that got a stale pane id is not a worker. The adopted pane is told
  once that it runs outside its supervisor.
- The orchestrator's role is never adopted, and nothing is adopted in the
  pane the workspace registers for the orchestrator: an untagged line from
  the orchestrator pane is read as the human operator.
