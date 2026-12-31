- `horch fleet` starts with a readable summary of the version and active
  settings, this project's orchestrator sessions, the resume commands, and
  warnings with their repairs. At a terminal with recent sessions it shows an
  interactive picker and the session list appears once; without a terminal it
  prints the static last 5 sessions with no colour and no prompt. The new
  `horch fleet --resume [id]` opens the project picker or resumes that session
  directly, and `horch fleet --all` lists every orchestrator session on the
  computer and starts the chosen one in its project folder. Orchestrator
  sessions record their session id in `workers`, and Claude Code and Codex
  record a session change inside a pane (`/clear`, a resume in the same pane)
  so resume finds the latest session.
- Every start verifies liveness live: horch never trusts a recorded `working`
  status and classifies each orchestrator session as running, running without
  a window, interrupted, or unknown. Picking a running session, including one
  Herdr restored after a restart, focuses its existing pane instead of starting
  a second copy. A live process with no pane asks to stop that process before
  resuming; an interrupted session shows its interrupted tasks, requeues them,
  and offers `Resume` or `Take over`, a fresh orchestrator that inherits the
  runs, open tasks, and last handoff. When horch cannot tell the state, it asks
  before it resumes.
