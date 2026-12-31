- `horch fleet` prints a readable start summary with version, settings, this
  project's sessions, resume commands, and warnings with repairs. At a terminal
  with recent sessions the session list is an interactive picker; otherwise it
  is a static last-5 list with no colour or prompt. `horch fleet --resume` now
  opens the project picker without an id (`--resume <id>` resumes directly),
  and `--all` lists every orchestrator session on the computer and starts the
  chosen one in its project folder.
- Every start verifies liveness live. A running session, including one Herdr
  restored after a restart, focuses its existing pane. An interrupted session
  requeues its interrupted tasks and offers `Resume` or `Take over`; when horch
  cannot tell, it asks first. Claude Code and Codex record a session change
  inside a pane (`/clear`, a resume in the same pane) so resume finds the
  latest session.
