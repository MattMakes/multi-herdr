- A run can hold a step that the orchestrator does itself (`**Orchestrator:**
  decide` or `plan`) and a team of up to 12 teammates on 1 goal (`**Member:**`
  and `**Teamwork:**`). A team splits the goal, does the same report several
  times, or works together with the names and the notes of all members. It can go
  on when some members fail. No worker starts for a step of the orchestrator, and
  the step survives a restart. New commands: `horch ledger orchestrator-step show`
  and `done`. `horch ledger show` prints a team with its members and notes.
  A shared worktree does not land work that a cancelled task left there, until
  you run `horch ledger group land <group> --with-cancelled T-<n> --reason
  "<why>"` or have it reverted.
  A worker cannot approve a model that only the operator approves: not with a
  ticket that it queues, and not with a map that expands a ticket.
