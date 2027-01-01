- `horch fleet` prints a readable start summary with version, settings, this
  project's sessions, resume commands, and warnings with repairs. At a terminal
  with recent sessions the picker is the session list (a direct `--resume <id>`
  uses the static list); without a terminal it is a plain list with no colour
  and no prompt. `horch fleet --resume` now makes the id optional: without one
  it opens the project picker, and `--resume <id>` resumes directly. `--all`
  lists every orchestrator session on the computer and starts the chosen one
  in its project folder.
- Every start verifies liveness live. A running session, including one Herdr
  restored after a restart, focuses its existing pane. An interrupted session
  offers `Resume` only when its conversation still exists, else only `Take
  over`; its interrupted tasks are queued again when the operator goes on with
  either. When horch cannot tell, it asks first. Claude Code and Codex record a
  session change inside a pane (`/clear`, a resume in the same pane) so resume
  finds the latest session.
