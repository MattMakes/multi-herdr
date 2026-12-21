- New clean-room skill `slide-deck`, named by `visual-prototyper`: a persuasive presentation as 1 offline HTML file. `designer` and `one-page-design` can load it. Written clean-room with `skill-intake`; specs in `docs/cleanroom/slide-deck/`.
- The telemetry web page has a new `Runs` view next to `Agents`: the Run
  Board of each run, built read-only from the task ledger. Check-in opens with
  1 headline line (done by work time, tasks and worker-hours left, a 3-part
  time to land as a range, waits on you) and the stage line of the whole idea,
  from brief to merged. Triage shows where the hours went, the 5 costliest
  problems, how each task ended and a timeline per lane. Plan shows resource
  causes and remedies, serial chains and a folded treemap. Each mode also has
  a Map tab with the full treemap. A record the ledger does not keep yet shows
  as `not recorded yet`.
- 4 deep dives open from the board: a task, a file or folder, a chain and a
  fan-out group, each with a breadcrumb trail. A ticket, handoff or report
  that the run names opens in a read-only file viewer. Transcripts, prompts
  and pane screens are always refused.
- Every board state is in the URL, so a link opens the same screen. A task in
  the `Agents` view links to its Task deep dive, and a running task on `Runs`
  has the `Jump` and `Copy` buttons of its pane.
- The Run Board shows the recorded run facts: the time in each run state, task
  hours by wait reason, the cause of an idle gap, open questions and gates that
  wait on you, and per task its waits, holds, questions with answers, landing
  conflicts and compactions. A run without these records says `not recorded`.
- `horch ledger facts` prints the Run Board as text, headline line first.
  `--json` prints the same JSON as the web page. `--task T-<n>` prints 1 task,
  `--as-of` replays a past time and `--scope project` compares with the past
  runs of the project.
- `horch telemetry open --run <slug>` opens the Run Board of a run.
  `--mode checkin|triage|plan` and `--board verdict|map` pick the screen.
- horch now spawns the worker for each task that can start. It spawns none
  when the usage pool is at its limit or ahead of its pace, or when the
  machine load is too high. `auto_spawn_max_workers`,
  `auto_spawn_max_load_factor` and `auto_spawn_max_pace` in `policy.json` set
  the limits. `horch ledger auto-spawn pause|resume|status` stops, restarts or
  reads it for a run, and each spawn and each refusal is recorded.
- New opt-in: `horch fleet --auto-merge` lets the orchestrator merge the pull
  request of a run with `horch ledger run merge`. It merges only when the run
  gate and CI are green, the pull request is mergeable, and no question, held
  task or unanswered Important review finding is open. `--merge-method
  squash|merge|rebase` picks the method, and `--dry-run` only checks. It is
  off by default. WARNING: a merge to `main` with a `CHANGELOG.md` line
  publishes a release.
- The task ledger keeps the whole trail of a run: every message, question and
  answer of its agents, with the full text. Handoffs, long messages, spawn
  briefs, tickets, reports and `horch review` verdicts are copied to
  `~/.horch/evidence/`, so they outlive the worktree and the session.
- `horch ledger facts --records [--json]` prints the recorded facts of a run:
  the time in each of 6 run states, why each task waited, the files in each
  landing conflict, the files each task changed in its own commits,
  compactions, model substitutions and replaced tasks (`--supersedes`). It
  also lists the skill and teammate searches and what was loaded or spawned
  from them. A search keeps a hash of the query, never its text. A run
  without a record says `not recorded`.
- A task with `--check none` that makes no commit finishes as `done`. Before,
  it stopped as `held: unlanded`. `horch ledger done "<summary>" --output
  <path>` records the file that it made, and ignored files under `ai_docs/`
  are kept when its worktree is removed.
- When `HORCH_LEDGER_DB` moves the ledger and the state folder is still the
  default one, horch treats the ledger as a copy: it starts no watchdog and
  spawns no worker. If you moved your ledger for good, set `HORCH_STATE_DIR`
  to another folder too.
- The `retro` skill reads its evidence from `horch ledger facts` and links each
  finding to its Run Board screen. The orchestrator gives the operator the
  Triage URL of the run.
- New clean-room skill `ui-refine`, named by `designer`. Written clean-room with `skill-intake`; specs in `docs/cleanroom/ui-refine/`.
- Fix: `spec-writer`, `ticket-writer` and `audio-reviewer` run on Gemini Neon
  (`gemini-4-neon-medium`, `gemini-4-neon-high`). They asked for
  `gemini-4-argon`, which agy no longer lists, so agy ran its own default and
  horch named the wrong model. horch now checks an agy model id against
  `agy models` before the launch: an unlisted id runs on the teammate's
  fallback (`SUBSTITUTED:`) or is `REFUSED:`. The orchestrator briefing takes
  the writers' model, pool and fallback from the roster. `horch cost` prices
  Neon.
- Fix: `antigravity` runs on Gemini Hydrogen (`gemini-4-hydrogen-medium`).
  agy no longer lists `gemini-3.8-flash`, so horch refused the teammate.
  `horch cost` prices Hydrogen at $1.50 input, $7.50 output and $0.075
  cached per 1M tokens (aistudio.google.com/docs/pricing, read 2026-12-19).
