# Changelog

<!-- Never edit "## Unreleased". Each operator-visible change adds 1 fragment file, changelog.d/<kebab-slug>.md (format: changelog.d/README.md). On a merge to main with fragments, the auto-release workflow runs scripts/release-prepare.sh, which validates the fragments, joins them into "## vX.Y.Z - YYYY-MM-DD", removes them and keeps "## Unreleased" empty. The workflow publishes the section as the release notes. -->

## Unreleased

## v0.8.1 - 2026-12-29

- horch is built from far fewer third-party crates, so there are fewer
  security alerts. `Cargo.lock` holds 93 packages, down from 317.
- `horch`, `herdr-install` and `herdr-docs-sync` fetch with the `curl` of the
  operating system. A Linux without `curl` needs it installed. Plain HTTP is
  allowed only for a loopback IP address, also for `--manifest-url`,
  `HORCH_RELEASE_API` and `HORCH_NPM_REGISTRY`.
- A YAML parse error names the line and the column. A number or a boolean in a
  text key of a rule file, such as `id: 5`, is read as text and is no longer
  an error.
- hark needs newer packages: pillow 13, torch 2.13, transformers 5.25, mcp
  2.2, pytest 9.0.3 and setuptools 84.1. Upgrade an existing hark
  environment.
- 9 teammates use `@upstash/context7-mcp` 4.9.15, and `blender-artist` has
  newer MCP pins.
- A build from source needs Rust 1.91 or newer.
- `ui-prop-tester` evaluates a specification in Node.js 18 or newer. `node`
  must be on `PATH`. The same seed gives the same actions as before. A
  property, extractor or generator that loops for more than 30 seconds now
  ends the run with an error that names it, and `console.log` in a
  specification prints to stderr.

## v0.8.0 - 2026-12-29

- The check of `horch worktree land --check` runs without the forbidden
  environment keys and without an inherited `GIT_DIR`, like the check of
  `horch ledger finish`. Before, it inherited them from the shell that
  started horch.
- On Linux, horch reads the start time of a process from the boot clock and
  no longer from the whole-second boot time. Before, a start time could be
  up to 1 second too early, so horch could take a Prime daemon that it had
  started for an older one and leave it running.
- A fleet now writes the spec of a run to `ai_docs/plans/<slug>/spec.md` and
  its tickets and `MAP.md` to `ai_docs/plans/<slug>/tickets/`, not to
  `docs/specs/` and `docs/tickets/`. The orchestrator, `spec-writer` and
  `ticket-writer` briefings and the `orchestrate`, `grill` and
  `game-overhaul-brief` skills name the new paths. `horch review` finds the
  slug and the target from both layouts.

## v0.7.17 - 2026-12-28

- `intake cr scan` now reports a draft that `intake cr handoff` would refuse on
  its form, so the analyst can fix it before the sanitizer runs.
- The skill-intake analyst is told to keep audit findings out of
  `replace_or_remove`, and to leave a removed behaviour out of the whole spec.
- `recreate acquire` no longer stops with `Operation not permitted` on macOS when
  a git transfer over the size cap ends at the moment that it is stopped. It
  gives the size refusal.
- `ui-prop-tester` no longer reports a property with a `.within` limit as failed
  only because the run ended. At the action limit, and at the end of a replay,
  it takes more states without an action until each such property settles or its
  own limit passes. A pending property with no limit still fails at the end.
- `scholarly-search` filters OpenAlex searches by `work_type=` and `venue=`
  (OpenAlex identifier or ISSN), sorts them with `sort=relevance`, `citations`
  or `date`, and takes filters without search words.
- `scholarly-search` finds an OpenAlex author by ORCID, and an unknown
  identifier leads to the search by name.
- When several OpenAlex works have 1 DOI, `scholarly-search` uses the one with
  the most citations, says so, and lists the others.
- An OpenAlex work in `scholarly-search` has its PMID, PMCID and licence, and
  the ORCID and institutions of its authors.
- An OpenAlex work in `scholarly-search` has its language, volume, issue, pages,
  field-weighted citation score, number of references, kind of open access, PDF
  address, main topic, keywords, venue identifier and ISSN, and the position of
  each author. Author and venue profiles have the i10 index and yearly counts.
- `openalex_citations:` in `scholarly-search` takes `sort=date`. Most cited
  first is the default.
- `scholarly-search` gives the address of the article XML of a preprint, and the
  platform and institution of a preprint that became an article.
- `model-hub-lookup` with `--use-token` reads `HUGGING_FACE_HUB_TOKEN`, then
  `HUGGINGFACE_HUB_TOKEN`, when `HF_TOKEN` is not set.
- A training recipe names the training objective, the optimizer and the
  learning-rate schedule in `evidence-investigation`, `training-recipe-finder`
  and `experiment-reproduction`.
- `document-preview` finds pandoc in `/opt/homebrew/bin` when `PATH` has none.
- The research plan names the document to deliver and the journal or conference.
  Health surveys label cohort studies, case-control studies and secondary
  summaries, and report the smallest change that matters to patients.
- `scholarly-search` and `paper-reading` wait up to 60 seconds for arXiv, and
  `scholarly-search` waits up to 100 seconds for an article file of Europe PMC.
  After a 429, neither tool asks arXiv again before the pause that it names.
- `paper-reading` gets the text of a paper also when the metadata service of
  arXiv is slow or limited, and lists the absent fields in `metadata_absent`.
- `scholarly-search`, `paper-reading` and `model-hub-lookup` report an answer
  with a wrong body as an error. It was "not found", 0 records or a report.
- `scholarly-search` makes 6 tries at a rate limit of Semantic Scholar with a
  key, and spaces NCBI requests by 125 ms with a key.
- `model-hub-lookup` shows `redirected` only for a repository that was renamed
  or moved.
- New workflow `wf-research`: `horch workflow plan wf-research` turns a research
  question into tickets for a plan that you approve, parallel evidence, a draft,
  a claim and citation check, a peer review, the fixes, and a report with a
  provenance record. The comparison of a paper with its code, the reproduction
  of a result and the experiment loop are optional phases. The orchestrator
  saves your request and the intake answers in
  `ai_docs/research/<slug>/request.md` before the first phase starts.
- New teammate `evidence-researcher` answers research questions from papers and
  the web. It carries the new skills `evidence-investigation`,
  `literature-survey`, `long-text-digest`, `plain-explanation`,
  `research-ground-rules` and `source-matrix`.
- New teammate `citation-verifier` checks the claims and citations of a research
  draft, and a paper against its code. It carries the new skills
  `claim-source-check` and `paper-code-check`.
- New teammate `research-writer` writes papers and reports from verified
  evidence. It carries the new skills `research-manuscript`,
  `document-preview`, `research-records` and `session-lookup`.
- New teammate `research-reviewer` peer-reviews a paper or a research report and
  never edits it. It carries the new skill `research-critique`, and can load the
  new skill `research-quality-evals`, which holds 12 questions and the scoring
  rules to measure the citations of a research agent.
- New teammate `experiment-runner` reproduces published results and runs
  measured experiment loops. It carries the new skills
  `experiment-reproduction`, `metric-search-loop`, `training-recipe-finder` and
  `isolated-experiment-runs`.
- The `researcher` teammate can load 5 new skills on demand:
  `scholarly-search`, `paper-reading`, `document-reading`, `model-hub-lookup`
  and `web-evidence-search`.

## v0.7.16 - 2026-12-23

- `horch` and `herdr-install` ship new versions of the libraries for TLS, JSON,
  SQLite and ZIP files. The new versions fix 17 published security advisories.
- `horch telemetry` exits when it is stopped, also when the machine has no free
  local port. Before, it could wait with no limit. The server of `horch review`
  had the same defect.

## v0.7.15 - 2026-12-23

- The watchdog no longer repeats a failed cleanup of a worktree on each pass. It
  tries again after 1 hour, and it records a failure only when the reason
  changes. Before, 1 worktree could write tens of thousands of events in a day.
- In the Herdr app, each worker tab keeps an even grid of 2 rows and 3 columns
  after each spawn and each close. A new worker fills the hole that a closed
  worker left. `horch tile` and `horch balance` now even out the worker tabs
  there, and `horch layout` prints the size of each pane.
- `horch sessions` lists a worker that failed to launch 1 time, not 2 times. The
  task ledger now records the session, the role, the harness and the model of
  the failed launch.
- `horch` commands that read the sessions of a project, such as `horch inbox`,
  `horch sessions`, `horch context` and `horch spawn`, no longer slow down with
  the square of its history. With 20,000 workers and 20,000 sessions, a read
  took more than 20 s of CPU. It now takes less than 1 s.
- The run board and `horch ledger add-map --dry-run` name a god file by its
  size and its changes in git: 1500 or more lines, changed by 8 or more task
  branches. This finds a source file or a test file that no task declared. A
  large file that seldom changes is not named. The board lists god files
  first, and the past-runs window takes runs that landed work before others.
- A Claude teammate on `haiku` or `claude-haiku-5-5` can set an effort, and
  `horch spawn --model haiku` keeps the effort. Before, horch refused or
  dropped it. A `claude-haiku-4-*` id still takes no effort.
- horch uses the 1M context window of Haiku 5.5, not 200,000 tokens. On pi and
  Prime it knows the window of every `anthropic/claude-*` model.
- The message about a task that is held after failed attempts now names each
  choice with its command: send the evidence to a researcher, change the ticket
  and refresh it, move the task to its fallback persona, or cancel it. It names
  the fallback only when the task has one that is not in use, and it gives
  `horch ledger requeue` as the last step.
- `horch browser mcp` leaves no defunct browser supervisor behind. Before, each
  supervisor that ended stayed as a defunct child until the MCP server ended.
- The task ledger watchdog and the mail courier leave no defunct child
  processes behind. Before, each watchdog pass could leave several, until the
  machine reached its process limit and no program could start.
- `horch cost` and the telemetry page price Opus 5.6, Sonnet 5.6, Haiku 5.5
  and `gpt-6.3-astra`. Before, their calls had no price. Haiku 5.5 and
  `gpt-6.3-astra` cost more for a long prompt, and each call is priced by its
  own prompt length.
- Sonnet 5.5 cache reads cost $0.10 per million tokens from 2026-10-07, not
  $0.20. A cost that telemetry already stored does not change.
- The aliases `opus`, `sonnet`, `haiku` and `astra` mean the newest model that
  has a price, for example in `horch cost --reprice opus`. Without a Codex
  model catalog, `astra` starts `gpt-6.3-astra`.
- A compaction report and the BLOCKED line of a resumed task that did not
  reach its pane now carry their mail id: `[horch #<id>]` and `[<role> #<id>]`.
  A live channel relay gets them before the orchestrator pane, so they no
  longer land on a half-typed prompt. The BLOCKED line of the resumed task
  opens a question of that worker.
- horch tells the orchestrator that an agent exited before `horch done` also
  when `horch` is not on `PATH`. The mail courier that starts then uses the
  ledger and the binaries of the worker's spawn.
- `horch ledger requeue` refuses a task that is held after failed attempts
  while its ticket and its persona are those of the last attempt. The refusal
  names each choice with its command. Refresh a changed ticket or move the
  task to its fallback persona first, or repeat it as it is with
  `horch ledger requeue T-<n> --same "<why>"`.
- The orchestrator briefing now asks for a change before a held task runs
  again: look for a shared defect when 3 or more tasks end together, send the
  evidence of 1 held task to a `researcher`, then change and refresh the ticket.
- A worker now asks the orchestrator when the same step of `horch ledger finish`
  is red 3 times.
- After 2 failed attempts with the same teammate, horch moves a task to its
  fallback teammate and records how the attempts ended. A task with no fallback
  is now held after 2 failed attempts, not after 3. A task with a fallback is
  held after the limit of the run (`--max-attempts`, default 3), as before.
- A handoff no longer counts as a failed attempt.
- Automatic spawning no longer repeats a launch that keeps failing. It stops
  after 1 failure when the workspace of the run is gone, and after 3 failures
  of a task with the same reason. Between the tries it waits 30 s, then twice
  as long each time. The orchestrator gets 1 message with the reason and the
  choices.
- `horch ledger auto-spawn resume` also works on a run that is not paused: it
  gives each task whose launch failed new tries. A requeue or a fallback does
  the same for 1 task.
- `horch ledger finish` stops a reviewer that still runs when a new code-sweep
  round replaces its review. Before, the reviewer continued to work on a review
  that no one read.
- `comment-remover` uses the 5-minute prompt cache in place of the 1-hour
  cache. Its cache writes cost less, and its sessions are too short to use the
  longer cache.
- `staff-engineer` and `researcher` no longer tell the worker to use subagents,
  which the fleet forbids.
- The description of `opus-creative` names Opus with no version number.
- `horch telemetry` no longer searches for the transcript of a launch that
  failed before its agent ran. A project with thousands of failed launches
  used seconds of CPU for each search.
- The orchestrator is now alone in its tab, on both pane hosts. Every worker
  opens in a tab named `workers 1`, `workers 2` and so on, with up to 6 workers
  in 2 rows and 3 columns. A new worker does not change the tab or the pane that
  you look at. On `herdr`, `horch tile` moves the workers of a running fleet out
  of the orchestrator's tab.
- `horch balance` without `--pane` now evens the columns of every worker tab.
- A git command that horch runs no longer starts git's automatic maintenance.
  With git 2.54 or later, that maintenance could delete the entry of a worktree
  that another command was adding, and `git worktree add` then failed with
  `could not open '.git/worktrees/<name>/locked'`.

## v0.7.14 - 2026-12-21

- Language rules: write a rule once, for 1 language or for all languages, and
  each teammate gets the rules that match its files. Rules live in
  `~/.config/horch/rules/` for you and in `.fleet/rules/` for a project. Claude
  loads them from a mirror in the project. Every other harness gets them as
  text in its briefing or at its ledger claim.
- `horch rules` adds, lists, shows, approves, declines, archives, restores and
  removes language rules, and prints the rules that apply to a file.
- A retro tests the accuracy of each language rule against the changed code of
  the run. It archives a rule after 5 clean runs, restores it when the pattern
  comes back, and proposes new rules. `horch rules pending --run <slug>` lists
  what waits for your answer.
- New bundled skill `humanize-code`: it finds code that is hard for a person to
  read, changes it without a change in behavior, and turns what it learns into
  lessons that can become language rules.

## v0.7.13 - 2026-12-21

- `horch ledger add-map` now follows the notes under `## Worktree groups` in
  `MAP.md`: a written group shares 1 worktree, and an isolated ticket gets its
  own. `--dry-run` shows each note, and the computed groups beside a note that
  differs from them. A `**Worktree:**` line in a ticket still comes first.
- The parallelism report prints a judgement of several files once, and gives a
  source file and a folder a remedy that fits them.
- A sandboxed Claude worker can now work in a shared worktree of its group,
  finish its task and close the group. A worker that cannot write in the
  worktree of its group gets an isolated worktree, and the ledger records the
  reason on its task.
- `horch ledger add-map --dry-run` prints a parallelism report: the parallel
  ratio, the false waits, the waves, the serial chains, the files that many
  tasks share and the `Own` overlaps with no blocker between them. `--json`
  prints the report, the problems and the shortlists as JSON.
- The report shows evidence for each god file from 3 sources: this map, the past
  runs of the project and git history. Beside it stands the judgement from
  `## God files` in `MAP.md`: `break down` or `leave`, with a reason. A file
  with no judgement comes first. This evidence never refuses a map.
- Tasks can share 1 worktree and 1 build folder. `add-map` puts 2 to 4 tasks of
  the same wave and the same blockers, with separate `Own` paths, in a group.
  `--dry-run` shows the groups and the worktrees that they save. A
  `**Worktree:**` line in a ticket names a group, or says `isolated` or
  `shared`. A ticket with `**Breaks down:** <path>` runs alone and lands first.
- In a group, `horch ledger worktree new <group>` creates or joins the worktree,
  and `horch ledger commit` refuses a path outside the `Own` list of the task.
  `horch ledger finish` checks the committed work without the uncommitted files
  of the other tasks. The group lands once, when its last task finishes.
- New: `horch ledger task-own add <task> <path> --reason "<why>"` lets an open
  task change 1 more path. `horch ledger group land <group>` lands the finished
  tasks of a group whose last open task was cancelled.
- `horch ledger add-map` and `horch ledger refresh` are stricter about
  `**Own:**`. A folder ends in `/` and has a reason:
  `` `src/config/` (the new split files) ``. A path in `ai_docs/` and a whole
  crate, such as `crates/app/` or `crates/app/src/`, are refused. To fix an old
  ticket, name its files, or a narrower folder with a reason.
- The Triage timeline of the Run Board has the lanes `By worktree` and
  `By resource`. Check-in shows the shared worktree of a task and how many
  workers are in it.
- Release notes of this project are now 1 file for each change,
  `changelog.d/<kebab-slug>.md`. The release joins them into `CHANGELOG.md` and
  removes them, so parallel tasks no longer conflict on that file.
- The Run Board shows why a file is a candidate to break down first: the
  numbers of this map, of the past runs and of git history, in Plan card 2 and
  in the File deep dive. The resource maps name each hot box, in the box or by
  a number with a list below the map.
- `horch ledger facts` and the Runs page open on a task ledger that an older
  horch wrote: the first read upgrades the ledger and keeps a backup. A ledger
  that horch cannot upgrade gives 1 sentence with both schema versions and what
  to do, not an SQL error.
- The Plan mode of the Run Board and `horch ledger facts` now use the same
  contention rules as `horch ledger add-map --dry-run`. `horch ledger facts
  --json` also gives the owners, past waits, past conflicts and git growth of
  a file to break down first, and the shared worktree of each worker.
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
- `horch telemetry` and the other commands that only read no longer start a
  watchdog. Before, the telemetry server started 1 for each active run when it
  ended, and on a copy of the ledger those watchdogs tried to spawn workers.
- A moved ledger also counts as a copy when the folder of `HORCH_STATE_DIR` has
  no pane of the workspace of the run. horch then starts no watchdog, spawns no
  worker and prints the reason.

## v0.7.12 - 2026-12-21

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

## v0.7.11 - 2026-12-19

- A restarted orchestrator gets its run and its notices back. A launch in a
  new workspace takes the run of the session that it resumes, else the only
  active run. When several are left it names them and takes none. The new
  command `horch ledger run claim <slug>` takes a run whose orchestrator is
  gone, and so does any ledger command or `horch spawn` that changes the run
  from an orchestrator pane. A run never leaves a live orchestrator, and a
  reused PID after a reboot does not count as alive. Before, such a run stayed
  with the old workspace and its notices went to a mailbox that nobody read.
- A run whose orchestrator horch cannot judge, for example after a change of
  the host name, stays where it is. The operator takes it with
  `horch ledger run claim <slug> --operator-says-gone`.
- A launch refuses when a run of its workspace has an orchestrator in another
  pane that still runs.
- `horch ledger status` and `horch ledger plan-workers` no longer give a run
  a workspace. A run made outside a pane gets one with
  `horch ledger run claim <slug>`, and its notices wait until then.
- A notice for a run whose orchestrator is gone stays in the outbox. The next
  orchestrator gets 1 digest with the open questions and blocks in full, and
  each question stays open in its inbox until it is answered.
  `horch ledger run notices` lists every notice, and `horch ledger status`
  says when the orchestrator is gone or in another workspace.
- The watchdog respawns an orchestrator on the backend that it ran on. Before,
  a watchdog on the other backend checked its own host, and all 3 respawns of
  the run failed with "herdr server is not reachable".
- A long question from the task ledger stays a QUESTION in the orchestrator's
  mail. One over 600 characters became a NOTE, which the unread digest leaves
  out.
- A task ledger migration no longer deletes the backup it just wrote. Old
  backups are ordered by their time stamp, not by file name, so a v12 backup
  beside v7, v8 and v9 backups stays and the oldest goes. A backup is
  written to a temporary file, checked and then renamed. The restore hint of
  a newer ledger names the newest backup that opens and passes the check,
  and says which newer backup it skipped.
- skill-intake builds several skills in 1 task. `intake brief` and
  `intake spawn` take `--spec <spec id>` (repeatable) for the writer and the
  reviewer. Each writer writes `K/reports/<skill>.json` and each reviewer
  `K/reviews/<skill>.json`, and GATE 2 judges all of them. GATE 2 also fails
  a persona with 2 teammate bodies, and it accepts a sandboxed script pass
  from the verify log on a host with no sandbox. `cr verify` replaces a
  literal `$TMPDIR` in argv. `role-result` fails a review argv that cannot run.
- skill-intake GATE 2 fails an output skill or `K/persona.md` that changed
  after its review. `role-result` of a reviewer records a sha256 of what it
  judged, and a writer or reviewer run with `--spec` may write only its own
  `K/out/<skill>/`.
- `horch teammates --check` accepts a flag with 1 value in the `args:` of a
  harness default for every harness except codex, for example
  `args: ["--mcp-config", "<json>"]` for claude. A 2nd value or a word at the
  start of the list still fails. Codex keeps the `-c <key>=<value>` rule.
- Code samples in bundled skills no longer mark good and bad code with
  comments. The text before each sample says which one it is.
- Every skill's `graph/logic.yaml` must set `category:`, and
  `horch skills graph check` fails without it. Every teammate that is not
  generic must set 1 or 2 `categories:`, a generic teammate sets none, and
  each category except `general` needs a teammate. `horch teammates --check`
  enforces this. All bundled skills and teammates carry their category.
- `horch review <file>` opens the review on a local web page in place of the
  terminal tool. It prints `http://127.0.0.1:<port>/` and opens the browser.
  `--no-open` only prints the address, and `--port <PORT>` sets the port.
- `horch review check <file>` checks the walkthrough sidecar
  (`<spec>.walk.yaml`) that the spec and ticket writers now write, and the
  review page walks through its steps. `horch review answer` answers an
  operator question in an active review thread. The `ratatui` and
  `crossterm` dependencies are gone.
- `horch ledger run new --no-push` makes a local-only run: land never pushes,
  the `pr` finish step is dropped, and `run close` needs no PR. `--remote`
  must name a configured git remote. `horch ledger status` prints the
  `Remote:` of a run, and `horch worktree triage` offers no PR action for a
  local-only run.
- A run whose tasks landed no commit closes without a run gate.
- Compaction handoff files moved from `<project>/ai_docs/handoffs/` to
  `<state root>/handoffs/<workspace>/<role>-whats-next.md`. A worker reads
  the path from `HORCH_HANDOFF`, and `horch doctor` removes the folder of a
  workspace that nothing holds. For 1 release horch still reads a newer file
  at the old path. After that release you can delete the old
  `ai_docs/handoffs/` folder of each project: horch no longer reads it.
- `horch workflow list` lists the workflow skills, and `horch workflow plan
  <id>` prints the intake and the phases of 1 workflow. `--out <dir>` writes
  `MAP.md` and 1 ticket for each phase, `--include` and `--skip` choose the
  optional phases, and `--next` prints the state of each phase of the active
  run.
- A `MAP.md` row can have a `Gate` cell with an operator question. Its task
  waits at that gate until `horch ledger requeue` opens it, and the watchdog
  asks the orchestrator when its blockers are done.
- A ticket can set `**Category:**` after `**Kind:**`, and the task ledger
  stores it (schema version 13). Without it, `add-map` takes the category
  from the ticket's skills and warns when it falls back to `general`.
- `horch ledger set-check T-n "<command>" --reason "<why>"` replaces the check
  of a task, or sets it to `none`. `horch ledger refresh T-n` reads the
  edited ticket of a queued or held task again. A ticket's `Check: none`
  now wins over the run's default check, and a report task finishes without
  a worktree.
- A worker's skill bundle now also holds each skill that a bundled skill
  links with `class: gating`, staged as offered.
- New skill `code-standard`: the fleet's code rules and the order of
  authority (the project's `AGENTS.md` and linters, then `code-standard`,
  then the craft skills, then the books). The code teammates, reviewers and
  platform builders link it, and the craft skills point to it in place of
  their own copies of its rules.
- New skill `ci-triage` for `qa-engineer` and `opus-hardening`, and new
  teammate `technical-writer`.
- 55 new clean-room skills: 33 book skills (engineering, design, product and
  marketing), 10 workflow skills `wf-*`, and `agent-evaluation`,
  `apple-hig-guide`, `dev-docs-style`, `drift-audit`, `finish-gate-review`,
  `incident-runbooks`, `perf-triage`, `property-testing`,
  `service-observability`, `threat-model`, `web-accessibility-audit` and
  `web-discoverability`. Teammates offer them under `available_skills`.
  `skills/README.md` lists them.
- `horch ledger hold T-n "<reason>"` holds a queued or running task for the
  operator. A running task's worker is stopped. The task leaves startable,
  `plan-workers` and the heartbeat until `horch ledger requeue` releases it.
- The heartbeat and the "Tasks can start" wake repeat an unchanged message
  after 30 min, 1 h, 2 h, then every 4 h. "Tasks can start" now changes only
  when the ready tasks or the spawn plan change.
- `horch ledger stop` takes several workers (`horch ledger stop w1 w2
  "<reason>"`) and sends 1 "Tasks can start" wake for the final state.
- A `QUESTION T-11:` or `BLOCKED T-11:` line from a worker is an open
  question, and `horch tell --answers` accepts a reply to it.
- `horch tell <role> --answers <id>` closes the question of a worker that
  the task ledger records as ended, and does not fail because its pane is
  gone.
- A worker that ran `horch ledger done` sends no `BLOCKED: My agent
  exited ... before horch done` line when its agent exits.
- Cleanup of a worktree whose folder is gone removes its stale
  `.git/worktrees` entry before it deletes the branch. A locked entry fails
  the cleanup, and the watchdog retries it. `horch ledger finish` completes
  after the watchdog cleaned the worktree.
- The watchdog sends the orchestrator 1 `NOTE:` when a worker waits at a
  permission prompt. The note names the worker, its task and the command.
- `skill-intake`: `intake cr scan --locate` writes `C/leaks/<draft>.txt`,
  with each field of a rejected draft that copies a run of the source or a
  source identifier. Its output shows only the count. A retry analyst brief
  (`--retry <draft>`) names that file, so the analyst fixes the draft in 1
  round.

## v0.7.10 - 2026-12-18

- Fix: a release now ships the complexity analyser for TypeScript, JavaScript
  and Python. `horch install` and `horch self-update` place it next to `horch`
  as `complexity-sweep/`, and `horch ledger complexity` and the
  complexity-sweep finish step use it first. Before, no release archive held
  it, and the step failed with "analyser was not found" on a machine without
  the skill-marketplace plugin. It still needs `node` on `PATH`.

## v0.7.9 - 2026-12-15

- `horch skills search`, `horch teammates search` and `LOAD FIRST` find the
  right skill more often: a skill that explains more of the query ranks
  higher, skills of a domain that the query does not name rank lower, a `phase`
  condition of a link no longer reads a query word, and 11 bundled skills have
  new trigger cues.
- The orchestrator briefing tells the orchestrator to put the kind of work and
  the technology in a `horch teammates search` query.
- 24 bundled skills (list K13: `addictive-game-design-review` to
  `patch-around-audit`) fix each logic-graph finding and graph warning:
  steps that had no check or no trigger, references to files that are not
  in the skill, full section names in every graph citation, and fresh
  source digests.
- 8 bundled Blender skills (blender-facial-shapekeys, blender-hair-grooming,
  blender-modeling, blender-pbr-materials, blender-rendering,
  blender-retopology-uv, blender-scene-setup, blender-stylized-npr) fix
  their skill graph findings: export round-trip checks, headless commands
  tested on Blender 5.2, a render-pass setup step, and a Verify section.
  `build_pbr_material.py` no longer maps a 1-letter name part such as
  `crate_a_preview.png` to a texture slot unless it is the last part.
- 22 bundled Godot skills (list K04: `godot-math-essentials` to
  `godot-visual-verification`) fix each logic-graph finding: checks for
  steps that had none, corrected code checked on Godot 4.7.2 (a fade
  autoload that calls `Fader` by name, a screen shake with a new offset per
  step, no `make_unique()` call), a measured tween pitfall (freeing the owner
  kills the tween, so `finished` never fires), and full section names in
  every graph citation.
- 22 bundled Godot skills (list K01: `godot-2d-essentials` to
  `godot-inventory-system`) fix each logic-graph finding: one target engine
  version per skill, verify steps that prove the work, corrected code
  (`godot-component-system` hurtbox wiring, `godot-ability-system` cast time,
  `godot-dependency-injection` typed `SfxPlayer` export), and
  `godot-inventory-system` renames its loot table to `ItemLootTable`, so it
  no longer collides with the `LootTable` of `godot-economy-system`.
- `horch skills graph check --require-all` uses 1.1 s of CPU instead of
  2.9 s, and `horch skills search` is faster. The results do not change.
- `horch skills graph gaps` no longer reports `single_teammate` or
  `weak_only_coverage`. A skill that no offered, non-generic teammate links
  stays a `not_findable` row. `refactor-guru`, `frontend-developer` and
  `landing-page-builder` now expect 3 skills each: `refactor-guru` offers
  `seams-and-dependency-breaking`, `tdd` and `mutation-testing`;
  `frontend-developer` loads `design-system` only in a project with
  `tailwind.config.*`, `components.json` or `DESIGN.md`;
  `landing-page-builder` loads `web-platform-guides` only in a project with
  an `*.html` file at its root. The graph recipe defines each finding code.
- 13 bundled Unreal skills (ue-mass-entity, ue-materials-rendering, ue-mover,
  ue-networking-replication, ue-niagara-effects, ue-physics-collision,
  ue-procedural-generation, ue-project-context, ue-sequencer-cinematics,
  ue-state-trees, ue-testing-debugging, ue-ui-umg-slate,
  ue-world-level-streaming) fix their skill graph findings: new Verify steps
  that send the build to `ue-build-verify`, handoff lines for each Related
  Skill, missing routing rows, and triggers for deep reference sections.
- 21 bundled skills (the Rust, ddd, schema-design and other fleet
  engineering skills) fix the gaps their logic graphs found, and
  `ddd plan` now prints the `--own` paths of each per-context task.
- `horch skills graph check` exempts a skill from the orchestrator side of
  findability when each teammate that links it has `offered: false`. Every
  bundled skill and built-in teammate is now findable: new triggers for
  `make-videos` and `ship-run`, and new `brief_description` lines for
  `audio-reviewer`, `codex-reviewer` and `codex-reviewer-light`.
- 17 bundled skills (check, codebase-design, complexity-sweep, ddd-code,
  ddd-define, design-system, document, execute, grill,
  improve-codebase-architecture, mutation-testing, one-page-design,
  orchestrate, pixel-vfx, research-codebase, skill-creator, trace) fix the
  gaps their logic graphs found: missing checks, unclear commands and
  stale section citations.
- The 26 bundled Apple skills (App Store Connect, accessibility auditors,
  Swift, SwiftUI, SwiftData and WidgetKit) close their logic-graph gaps:
  added verify and report steps, fixed wrong cross-references and stale
  examples, and removed findings that the graph already covered.
- 20 bundled Unreal skills (`ue-actor-component-architecture` to `ue-serialization-savegames`) close their logic-graph gaps: Verify sections, one copy of each repeated fact, reasons for each related skill, and the `ue-project-context` skill named where its file is read.
- 16 more bundled skills (pixel-vfx-library, pre-flight, product-requirements,
  retro, safe-swap, seams-and-dependency-breaking, security-review, ship-run,
  skill-intake, tdd, test-oracle-audit, ui-prop-tester, ui-redesign, ui-taste,
  web-platform-guides, writing-for-interfaces) fix the gaps their logic graphs
  found: done conditions, recovery steps, defined scales and missing checks.
- 22 bundled Godot skills (godot-3d-essentials to godot-library in list
  K03) fix the gaps their logic graphs found: missing checks and final
  report steps, unnamed owners, wrong facts (navigation agent radius,
  Dialogue Manager CSV re-import, `--quit-after` units) and a stale section
  citation in godot-cutscenes.
- 18 Godot skills (list K02) fix the gaps their logic graphs found. Wrong engine facts are corrected against Godot 4.7.2 and the pinned addons: Popochiu item use, the 4.7.2 `.csproj`, runtime stretch changes, pixel-art integer scaling, safe-area units, gdUnit4 6.2.1 exit codes, OpenXR action names and XR grabbing.
- 25 bundled Blender skills fix the gaps their logic graphs found. Script
  fixes: `export_asset.py --preset roblox` no longer bakes animation unless
  asked, `batch_process.py` needs `--out` to convert and exits 1 when a file
  fails, `gn_builder.py` refuses unknown arguments, `garment.py` takes
  `--weights-from` for layered clothing, `vse_edit.py` decodes its output,
  `sim_setup.py` refuses `--to-keys` without `--bake`, `mesh_stats.py`
  checks Roblox MeshParts one by one, and `make_lods.py --cleanup-only`
  cleans without making LODs. The skills also gain missing checks, finish
  steps, "use instead" lines and the names of the skills that own each tool.
- 21 bundled video and media skills (game-highlight-reel, hark, make-videos,
  motion-gsap, sound-sourcing and the 16 `video-*` skills) fix the gaps their
  logic graphs found: conflicting numbers, missing checks and exits, unnamed
  owners and commands, and stale section citations.
- `horch skills graph check` counts a weak (`available_skills`) link on the
  orchestrator side of findability when search returns its offered,
  non-generic teammate as eligible. The miss reason "no strong link from an
  offered teammate" is now "no link from an offered teammate" (JSON
  `no_link`).
- `horch teammates search` names the candidates to start together: the
  eligible teammates that score 0.6 or more of the first and whose name or
  `brief_description` holds a word of the query, at most 4, and only 1 of 2
  with the same skill links. It also names the confident skill hits to
  put in the tickets. `--json` adds `start_together`. The orchestrator
  briefing tells the orchestrator to select from the candidates: it starts
  each candidate for which it can name a part of the work, in parallel when
  2 or more have a part.
- New command: `horch teammates search "<ticket title>"` ranks the teammates
  that can take a ticket. Each row is `eligible` or `related`, generic
  teammates are listed as fallbacks, 1 line counts the teammates that are not
  offered in the project, and the skill hits of the same text follow.
  `--file <ticket>` adds a ticket's text, `--limit` sets the number of
  teammates and `--json` prints JSON. It says nothing about quota: use
  `horch route` for that. The orchestrator briefing names it, and the Codex
  orchestrator may run it.
- `horch skills search` ranks with BM25: a short skill that matches exactly
  ranks above a long skill that holds the word by chance. A plural or an
  "-ing" or "-ed" form finds its base word, and the synonyms in
  `synonyms.yaml` (such as `sfx` and `sound effect`) match at half weight.
  The reason names a synonym match.
- `horch skills search --persona <name>` shows the link of that teammate to
  each skill hit (`link`), or `none`.
- The `specificity` part of a search hit now holds the phrase bonus. The JSON
  key keeps its name, and the value is never negative.
- `LOAD FIRST` on `horch ledger claim` names a confident match by its lead
  over the next hit, not by a fixed score, so extra operator skills no longer
  silence it. A failed search prints its reason instead of an empty list.
- `horch skills graph check` also checks that search finds each skill by its
  own triggers and each teammate by its `brief_description`. It prints each
  query and its rank. A built-in miss fails; a miss on your own teammate or
  skill is a warning and a `not_findable` row in the gap report.
  `horch teammates --new` prints this check for the new name.
- `horch skills graph gaps --skill <id>` shows the gaps of 1 skill.
- Search prints a warning for a teammate file that does not parse, instead of
  skipping it without a word.
- `horch tell` from a worker no longer types a report into the orchestrator pane when the channel relay answers with an error and then misses a ping on a busy machine. The courier redelivers the report through the relay.
- On macOS, the channel relay waits for a sender that is slow to write on a busy machine. Before, it dropped the connection at once, so `horch tell` failed with `Broken pipe` or `error: timeout`, and a live relay could look dead.
- `horch skills search` ranks by the text of the query. A skill with no text match is not listed, links between skills only reorder near ties, and the claim names a skill in `LOAD FIRST` only when it leads the next match by a clear margin.
- `hark critique --fast` no longer downloads the CLAP model. A critique
  that does not measure realness no longer loads the realness model.
- The telemetry page no longer stays blank on its first load. The telemetry
  web server now serves each connection on its own thread, so a page module
  no longer waits until the browser closes another connection. The server no
  longer uses `tiny_http`.
- The skill graph: every skill has a logic graph in `graph/logic.yaml`, and a
  teammate can state its link conditions in a `skill_links` property. The
  graph is outside the `verbatim` rule, the size budgets and the content
  digest, and still ships in each skill bundle.
- New commands: `horch skills graph check` validates the graphs (a stale
  digest is a warning), `horch skills graph gaps` prints the ranked gap
  report, `horch skills search "<task>"` ranks skills and teammates with the
  reason for each match, and `horch ledger step <skill> <step-id>` records a
  step as `done`, `skipped` or `blocked`. `horch ledger show` lists the
  reports. `horch ledger finish` does not wait for them.
- The skill graph covers your own teammates in `~/.config/horch` and your
  operator skills. Each gap row shows its origin, `builtin` or `user`. A
  teammate that names a skill that does not exist is an `unknown_skill` gap.
  A skill without `graph/` is a `missing` node, not an error.
- `horch ledger claim` adds skills that match the ticket to `LOAD FIRST`
  (3 at most) and prints a trigger list of at most 12 lines and 1,600 bytes
  for the persona.
- The trigger list of `horch ledger claim` lists the shallowest triggers
  first. Each expected skill of the persona gets its entry trigger before a
  skill gets a 3rd line.
- `horch skills read <id>` prints the step map after `SKILL.md`, and
  `--raw` prints `SKILL.md` alone. Each read counts as 1 skill load in
  telemetry.
- The step map shows the steps of a `reference` skill too, and for each step
  whether it is optional, whether a skip needs a reason, and its source
  section. `horch skills graph check` warns on a `source.section` that
  matches no heading (a section can be a list) and on a required step that
  needs a conditional step. `horch skills graph gaps` ranks `conflict` first
  and `unannounced_branch` last at equal severity and impact.
- `horch teammates --check` fails on a bundled skill that no built-in
  teammate links. `sound-engineer` now offers `audio-review`, and
  `sonnet-sweep` offers `complexity-sweep`.
- The telemetry page has a Skill Graph view with a teammate view, a skill
  view and the gap report, with measured load and step report rates.

## v0.7.8 - 2026-12-12

- The telemetry page has a new Agents view (`g a`). It lists every live pane
  under Needs input, Working, Idle or Finished, from the status that Herdr
  reports for the pane. Click the pane id of a row and Herdr focuses that
  pane (`herdr agent focus`). You still switch to the terminal window
  yourself, and a pane in another Herdr session than the collector's gets no
  button.

## v0.7.7 - 2026-12-10

- `recreate verify` now passes a web unit whose scenario checks the page:
  a DOM assert step counts when a current `scenario-compare` record shows it
  the same on the outside and the internal app. A current `standin-probe`
  record that shows the stand-in answering an endpoint of the unit otherwise
  than the live app stops the pass. `recreate status` shows both results of a
  unit, and `recreate next` offers `scenario-compare` when a page check has no
  current comparison.
- The `recreate` briefs of the analyst, observer and auditor now name the
  analysis records that each role reads, read only. The sanitizer, writer and
  reviewer read none of them.
- `recreate` has 26 new analysis commands. Each writes 1 record on the
  contaminated side, and `recreate next` lists the ones that are due in
  `analysis`. Inputs: `unpack` (nested packages), `apk`, `apple-bundle`,
  `electron`, `dotnet` and `binary` read packaged and compiled apps without
  running them, and `web-import` imports mitmproxy, Fiddler SAZ and HTTP/3
  qlog captures with protobuf and gRPC bodies. Understanding the app: `flow`,
  `app-graph`, `trace`, `routes`, `contracts`, `endpoints`, `unbundle`,
  `compare-bundle`, `compare-versions` and `runtime-reconcile`. Recording and
  replay: `web-record` (the operator works in 1 isolated tab),
  `web-listeners`, `observe-compare` (with file and process effects in
  `observe-run`), `scenario-compare` and `standin-probe`. Evidence and trust:
  `evidence`, `obligations`, `unknowns` and `readiness`. `web scenario` can
  send requests, save values and record the accessibility tree.
  `standin build` lists each write that it does not model. `triage` holds a
  malicious finding of a test, fixture or tooling file for acknowledgement at
  GATE 1 and no longer aborts on a decode-then-run or credential finding
  without a flow.
- New skill `app-recreate`, with the teammates `app-recreator` and
  `intake-observer`, for a clean-room rebuild of an outside app. Its
  `recreate` tool quarantines a source repository or takes a web origin with
  no source, lists its capabilities,
  dependencies, licences and assets, and stops for the operator to choose what
  to build. Role workers then rebuild each chosen capability from behavior
  specs, behind a leakage wall between the source and the writers. It has
  sandboxed observation with secret redaction, its own Chrome DevTools client
  for web capture, a stand-in backend made from recorded traffic, and a
  per-capability gate with a multi-layer copied-text check. Passed
  capabilities go to a standalone git repository that you own, and
  `recreate compare` shows what the outside app added since.
- In plain mode, `recreate handoff` moves a draft only when the operator
  lists its unit and SHA-256 in `O/draft-approvals.json`. `recreate status`
  prints the digest of each draft to approve.
- The Chrome DevTools client of `app-recreate` answers a close frame from
  Chrome only after it holds the write lock, for at most 1 s. A close no
  longer mixes its bytes into a message that another thread writes.
- `python3 -B scripts/skill-intake/run_recreate_tests.py` runs the
  `app-recreate` test suite in parallel, 1 process per test file, in about 3
  minutes. The serial `unittest discover` command still works.

## v0.7.6 - 2026-12-09

- The fleet runs Domain-Driven Design. Ask the orchestrator for a DDD run,
  or resume a `ddd/` workspace: it loads the new `ddd-orchestrate` skill,
  plans the tasks with `ddd plan`, and takes the workspace through 10 steps
  with 11 new `ddd-*` teammates. It stops for your review at 2 DDD gates,
  after step 04 and after step 07, with `ddd/review.html`, the open
  decisions and the blocking questions. The teammates are offered only in a
  project with a `ddd` folder.
- New step 07, `ddd-balance`, rates each cross-context integration on
  strength, distance and volatility with Khononov's balance rule and
  proposes remedies before the tactical steps start. Its Run 2,
  `ddd balance final`, runs after step 10, rejects a contract that carries
  another context's domain type, and adds architecture fitness tests to
  Slice 0 of the implementation plan.
- Steps 08 to 10 (`define`, `code`, `contracts`) run 1 worker per bounded
  context in parallel, then 1 merge task.
- `horch doctor` checks for Node.js 18 or later when an offered teammate
  sets `requires: [node]`.
- Codex workers can run `horch skills path`: the worker execpolicy allows
  it.

## v0.7.5 - 2026-12-09

- 4 bundled skills for safe refactoring: `change-impact-map`,
  `characterization-tests`, `seams-and-dependency-breaking` and `safe-swap`.
  The new teammate `refactor-guru` uses all 4.

## v0.7.4 - 2026-12-08

- The watchdog types 1 line into each worker pane that stays idle for 10
  minutes: `talk to the orch, let him know where you are, and see what he
  wants you to do next`. It sends 1 line per idle stretch, and none to the
  orchestrator, a worker with an open question or a pane at a usage limit.
- A land that waits for the land lock shows who holds it. Each notice adds
  `waiting for the land lock; <holder> holds it` to the land log, and the
  first notice records 1 progress event, so `horch ledger events` shows it.

## v0.7.3 - 2026-12-07

- The telemetry page gets a taste pass on layout, alignment, charts and
  organization in all 6 views and both drawers.

## v0.7.2 - 2026-12-07

- hark checks its Python packages only when it runs. A gap prints 1 line,
  `hark-deps-missing: <what> in <python>. Fix: <command>`, and exits 3; hark
  installs nothing. The gate checks the hark test packages only when hark
  files change, and fails with the same line instead of a pytest crash. A
  fleet worker sends the line to the orchestrator, which asks the operator
  before anyone runs the fix.
- Opening the task ledger no longer fails with `database is locked` while
  other workers write to it. A horch command now takes the ledger's write lock
  only to migrate an old schema, so `horch worker` checkins and other commands
  no longer wait behind a long write.
- `horch cost` and telemetry price each call at the rate of its own time. A
  promotional rate ends on its date: `gpt-5.6-sol` costs $5 / $30 from
  2026-11-21, `gemini-4-argon` $4 / $20 from 2026-11-30 and
  `gemini-3.8-flash` $1.50 / $7.50 from 2027-01-01. A row of a `--pricing`
  file can set `until` and `then` to date its rate.
- Fix: the complexity sweep of `horch ledger finish` charges a changed line
  only to the function that contains it. Before, a change to a `const`, a
  `struct` or other module code after a function counted as a change to that
  function, and a Python function with a multi-line string ended inside the
  string. The sweep now flags no unchanged function for these changes.
- Fix: every hark bank sound passes its sfx check. 9 takes that failed are
  retuned, and 8 sounds that were missing are in the bank:
  `mallet/pluck`, `whoosh_big/thump_deep` and the 6 `pro_typing_run` sounds.
  The `launch` kit uses `mallet/pluck` again for its text role.

## v0.7.1 - 2026-12-06

- `database-dojo` is a new plan seat that designs data models. It carries 3
  new skills, `schema-design-relational`, `schema-design-nosql` and
  `schema-design-graph`: each interviews for the requirements, gives the
  options with their benefit and cost, and writes a model that scales today
  and is easy to extend and to contract later. The plan, research, Godot and
  UE lead seats can load the 3 skills, and the orchestrator spawns
  `database-dojo` before a task that makes or reshapes a data model.

## v0.7.0 - 2026-12-06

- New teammate `mutation-test-engineer` (Opus, high effort, validation phase).
  It writes tests that are proven able to fail: for each test it applies a
  named fault to the code, sees the test fail at an assertion, and reverts it.
  It also finds existing tests that cannot fail and triages surviving mutants.
  It comes with 3 new skills: `mutation-testing`, `test-oracle-audit` and
  `cargo-mutants` (the last only in a project with a `Cargo.toml`).

## v0.6.0 - 2026-12-06

- Fix: a worker keeps its `spawn_only` and `sandbox` limits when it runs
  `horch spawn`. Before, a worker pane whose brief could not be read, or whose
  brief named its teammate without the resolved copy, spawned as if it had no
  limits. Now such a brief takes the limits of its teammate in the roster, and
  a worker pane without a readable brief is refused with a message that names
  its role. The orchestrator pane, and panes that `horch register` named
  without a spawn, spawn as before.
- Fix: horch no longer passes `ANTHROPIC_API_KEY` to 2 harness commands that
  kept it: `opencode session list`, which finds the session of an OpenCode
  worker, and `codex queue`, which delivers a message to a Codex worker.

## v0.5.12 - 2026-12-06

- New clean-room skill `decision-options`, named by both orchestrators and `staff-engineer`. Imported with `skill-intake` from https://github.com/kentcdodds/kcd-skills (MIT); specs in `docs/cleanroom/decision-options/`.
- The orchestrator asks 1 question at the start of a session: grill a
  document, a spec or an idea; do a retro of a recent run; get ideas for
  what to do next; or something else. It does not ask on a respawn, when a
  run has open tasks, or when the first message names the work.
- New skill `grill`, named by both orchestrators. It interviews the operator
  1 decision at a time, each with a recommended answer, and writes the
  settled decisions to `ai_docs/plans/<slug>/brief.md`. It is the new first
  step of "From a rough idea to tickets"; the spec writer does not reopen a
  decision the brief records.
- New skill `retro`, named by `staff-engineer`. It reads what the task ledger
  recorded for a run and what the workers reported, and writes
  `ai_docs/reflections/<run>/retro.md`: findings, most severe first, each
  with 1 proposal. An approved friction proposal becomes a GitHub issue with
  the label `friction`.
- A worker records durable friction when it hits it:
  `horch note "FRICTION <blocker|major|minor>: ..."`.
- The teammate key `hidden: true` is now `offered: false`. A teammate file
  that still says `hidden` fails to load with a message that names the new
  key. `horch route` gives the reason `not_offered` in place of `hidden`,
  and `horch teammates` prints "not offered".
- `skill-intake`: the install mapping accepts a teammate that exists, offered
  or not, so an imported skill can go to an orchestrator. It refuses the intake roles
  and a teammate with no file, and each message gives the reason.

## v0.5.11 - 2026-12-05

- Fix: a spawned worker gets its persona. `horch spawn` puts the resolved
  teammate into the worker's brief file, and the persona is not serialized
  (`#[serde(skip)]` on `Teammate::persona`). So the supervisor read the teammate
  back with an empty persona, and `{persona}` in the `fleet-worker` base
  rendered as nothing: each worker ran without the text of its teammate file,
  for built-in and project teammates. This was so from the first commit. The
  supervisor now takes the persona from the roster entry of the same name.
  The brief now carries the persona selected at spawn, with the roster lookup
  as a fallback for older briefs.

## v0.5.10 - 2026-12-04

- The watchdog sees the progress of an `antigravity` worker. horch finds the
  transcript of its conversation under `~/.gemini/antigravity-cli/brain/`, so
  a growing transcript is a proxy check-in, and `horch doctor` no longer warns
  that the watchdog cannot see the harness. `horch cost` reads the token
  counts of agy sessions from the same file.
## v0.5.9 - 2026-12-04

- `horch worktree triage` now applies `DELETE` and `ARCHIVE` to a worktree
  that is on another branch than its recorded one, or that has a detached
  HEAD. The trash or archive ref holds the worktree's HEAD, and no branch is
  deleted in the other-branch case.

## v0.5.8 - 2026-12-03

- Fix: a Codex worker can finish its task. The `fleet_write` profile of a
  Codex pane made the state root writable (`~/.local/state/horch`), but not the
  folder of the task ledger (`~/.horch` by default). So `horch ledger progress`
  and `horch ledger done` failed with `attempt to write a readonly database`
  after the work landed, and the watchdog then reaped the idle worker and
  queued its task again. The profile now makes the ledger folder writable too,
  as the sandbox block of the Claude harness already does. A `HORCH_LEDGER_DB`
  inside the state root adds no folder. The sandbox of the land step does not
  change.

## v0.5.7 - 2026-12-03

- An `antigravity` worker in auto mode no longer leaves its pane open after
  `horch done`. agy's sandbox refuses every Unix socket, so `horch done`
  cannot reach herdr to close the pane. It now records the failed close in
  the task ledger, and the worker's supervisor, which runs outside the
  sandbox, ends the agent at its next check-in. The pane then closes.

## v0.5.6 - 2026-12-03

- The orchestrator now asks you to review each spec and each ticket map before
  the next step starts. Your notes go to a notes file whose `Result` line is
  `approved`, `annotated` or `dismissed`. `annotated` sends the notes back to
  `spec-writer` or `ticket-writer`, which changes only what a note names.
  `dismissed` is not an approval. When you answer in chat, the orchestrator
  writes the notes file in your words.
- `design-system` now generates color palettes from your seed colors with a
  new `palette.py` script. It derives the light and dark color roles so that
  text and UI boundaries meet their contrast targets, and `palette.py check`
  proves it. The skill also writes a theme record beside `DESIGN.md`.
- 3 web rules of the design skills are corrected. A modal built on a native
  `<dialog>` gets no added `inert`, focus trap or Escape handler. Animation to
  an intrinsic size follows current platform support. A decorative
  scroll-linked effect uses a CSS scroll timeline first, and GSAP only for
  what CSS cannot do. A new precedence rule settles conflicts: modern platform
  guidance wins on platform API use and browser support, and `ui-taste` and
  the direction contract win on look.
- Fix: on the `hc` backend, `skill-intake` detects fleet mode, and a
  controller pane in a sandbox can spawn its report workers. A failed spawn
  now prints the whole error.
- Fix: `horch ledger worktree new` removes the branch it made when the
  worktree cannot be created.
- `horch review <file>` is a new terminal tool for the review of a spec or a
  ticket map. Run it in a pane, select line ranges, add `change`, `question`
  or `delete` notes, and finish as approved, annotated or dismissed. It writes
  the notes file and sends the orchestrator 1 mail line with its path. It
  needs no browser and no network.
- A sandboxed Claude ledger worker now makes its worktree, commits, resolves a
  land conflict, lands and pushes with no orchestrator help: its parent process
  does these git writes for it. The new `horch ledger commit -m <message> --
  <paths>` is the commit command, and `rebase-continue` and `rebase-abort`
  handle a conflict. Such a worker has its worktree in a folder of its own
  outside the project. The parent's git commands read only the repository's
  configuration, so a signature or Git LFS that is set up only in your user
  configuration does not apply to these commits. This needs git 2.32 or later.
  This is a convenience, not a security boundary: a worker with
  `horch_access: full` can still change the ledger that the parent trusts. agy
  workers do not have this. Verified on macOS only.
- The new `web-platform-guides` skill holds 211 short guides to native HTML,
  CSS and browser APIs, each with its rules, a fallback and dated support
  data. The `frontend-developer`, `landing-page-builder`, `motion-engineer`
  and `design-critic` teammates list it.
- `ui-taste`, `motion-gsap`, `landing-page`, `ui-redesign` and
  `design-system` now agree with those guides: native dialog, popover and
  `details` before scripted widgets, CSS scroll timelines before GSAP, and
  `:user-invalid` for form errors. Look rules do not change, and a project
  that has shadcn or Radix primitives keeps them.
- Fix: the complexity check of `horch ledger finish` no longer reports
  unchanged Rust functions when a task changes 2 or more crates.
- Fix: `ui-prop-tester` waits for its page to close before it returns, and
  starts Chrome again, at most 3 times, when Chrome hangs at its start. A
  Chrome that needs more than 30 seconds to start now fails.
- Usage readings now refresh every 5 min, on an account switch, on a collector
  start and after a limit reset. `horch quota --refresh` now always gets a new
  reading.
- The telemetry collector serves a web page at `http://127.0.0.1:<port>/`.
  It has 6 views (Overview, Pools, Teammates, Sessions, Explore, System),
  a session and a teammate drawer, a time brush, filters in the URL, live
  updates and CSV export. `horch fleet` and `horch telemetry ensure` print
  the URL. `horch telemetry url` prints it, and `horch telemetry open` opens
  it in the browser. The server listens on `127.0.0.1` only, checks the
  `Host` of every request, and accepts a `POST` only with the page's
  `Origin` and token.
- The terminal screen of `horch telemetry` and `horch telemetry render` are
  gone. `horch telemetry` now runs the collector, the web server and a short
  status line. When a collector is already live, it prints that
  collector's URL and exits.
- `horch quota set` overrides the use of 1 pool window
  (`--window 7d --used 85%`) or forces a pool state
  (`--state ok|tight|exhausted`). `horch quota clear` removes the overrides.
  An override holds until a newer probe reads the pool, or with `--pin`
  until you clear it. `horch quota`, `horch route`, the spawn gate and the
  web page read the same merged state and mark it `(manual)`.
- `horch spawn` and `horch fleet` record each launch attempt, refusals and
  launch failures included, in
  `<state root>/telemetry/invocations-YYYY-MM.jsonl`. The collector records
  each change of a pool window or state in `quota-history-YYYY-MM.jsonl`.
  Both are kept 400 days. At its first start the collector backfills the
  invocation log from the ledger records.

## v0.5.5 - 2026-12-03

- Branches, run slugs and worktree folders have readable names. `horch ledger
  task` names a new solo run from the title of its first task
  (`solo-fix-the-quota-refresh`, branch `fleet/fix-the-quota-refresh`) and no
  longer from the workspace id. Active solo runs of an older horch keep their
  names and take new tasks. `horch ledger run new` and `horch ledger worktree
  new` refuse a name that holds 12 or more hex characters in a row with a
  digit.

## v0.5.4 - 2026-12-03

- 1 headless `chrome-headless-shell` now serves each fleet, so parallel workers
  stop starting their own. It is never the operator's Google Chrome, so no
  Chrome window appears from the Dock. The state of each fleet is in
  `browser/fleets/<workspace id>/`, and the binary is in `browser-bin/`.
  `horch browser binary`, `endpoint`, `status` (`--all`), `stop` (`--all`),
  `run-exclusive` and `mcp` manage it, and a supervisor stops it after an idle
  time. `HORCH_BROWSER_CHROME` replaces `HORCH_CHROME_BIN`. `ui-prop-tester` attaches to it in shared mode with a limit of 4
  contexts, and falls back to its own Chrome when the shared one is not
  available. The exclusive lock serializes cooperating dedicated Chrome launches;
  it does not serialize use of the shared Chrome. The watchdog counts fleet
  Chrome processes and guards against too many. The frozen-frame gate of
  `check_plate.py` applies only to plates with a sidecar. The skill scripts
  need the `horch` of this release for the shared Chrome.

## v0.5.3 - 2026-11-22

- The video team grows from 7 to 10 seats, plus 1 Blender seat, so that a film
  can mix kinds of scene. `video-illustrator` builds painted and hand-drawn
  scenes in code (living paintings in an art style, doodles, line boil,
  loops). `video-3d-animator` builds three.js scenes with particles and a
  post-processing finish that render the same on every run.
  `video-math-animator` renders Manim scenes, and `blender-cinematographer`
  renders Blender shots; both hand over a frame-exact plate with a sidecar.
  The director now gives each direction a named style with testable features
  and a `Renderer` line that tells the orchestrator which seat builds a scene.
- Every scene builder carries the new `video-motion-craft` skill: durations
  by size and distance, easing by role, budgets, transitions planned on both
  sides of a cut, and an audit that finds template motion. 5 more skills are
  new: `video-motion-styles` (15 styles and the launch-film form),
  `video-art-motion`, `video-plates`, `video-manim` and `video-webgl`.
- `godot-cutscene-director` is a new Godot seat with the new `godot-cutscenes`
  skill. It builds cutscenes that a player can skip: 1 clock, 1 function that
  sets the end state on a full play and on a skip, a gameplay lock, a borrowed
  camera, subtitles from translation keys, music sync and Movie Maker capture.
  Its GDScript was written on a host with no Godot: run the gate on a host
  with Godot 4.7.2 before you rely on it.
- `sync_sheet.py` of `video-audio` takes `--words-dir`: word times from
  WhisperX or another aligner give a measured sync sheet. New reference pages
  cover librosa beat grids, the Openverse search for `sound-engineer`, and
  motion checks that do not depend on pixels for a reference match. Manim,
  three.js libraries, librosa, WhisperX, EffectCraft and Remotion stay
  optional: no teammate installs or downloads one.

## v0.5.2 - 2026-11-21

- Fix: the video, design and `ui-prop-tester` tools no longer leave copies of
  Google Chrome on a macOS disk. Chrome copies its app into a
  `code_sign_clone` folder at each start. A Chrome that a tool killed during
  its start left that copy behind, about 2 GB apparent size for each one, and
  macOS recorded each copy as one more "Google Chrome" in its Local Network
  privacy list. With many conflicting records, the operator's own Chrome can
  lose access to devices on the local network (`ERR_ADDRESS_UNREACHABLE`).
  Each tool now starts Chrome with `--disable-features=MacAppCodeSignClone`,
  so Chrome makes no copy. The tools are `render_frames.mjs`,
  `text_audit.mjs`, `capture.mjs`, `materials.mjs`, `check_page.py` and
  `ui-prop-tester`. The commands in the `video-direction` and
  `video-motion-match` skills have the switch too. Old copies stay in
  `$TMPDIR/../X/com.google.Chrome.code_sign_clone/`: quit Chrome, then delete
  that folder.

## v0.5.1 - 2026-11-17

- The `incremental-game-design` skill of `game-design-incremental-specialist`
  is replaced by its design-first version. The first version reviewed and
  simulated a game, and it had no gate: it could present a design that failed
  its own targets. The skill now asks the play pattern and the targets, lets
  the designer select systems from a catalog, solves the costs, unlocks and
  resets from proven ranges, and proves them with a proof sheet and a
  simulation of several player types. The verdict is "ready", "ready
  (simulated)" or "not ready" with the fix: do not build from a "not ready"
  design. For a built Godot game it reads the math out of the code and
  proposes the smallest change. On request it installs a tuning bench in a
  Godot game: a panel with controls and meters (game length, time between
  upgrades, effect of an upgrade) that a simulation of the real game code
  fills. The teammate sends the interview to the orchestrator, and a game
  build needs a design task for it before the specification and a balance
  task after the build. The scripts need Python 3; the pacing workbook
  (.xlsx) needs `openpyxl`; the tuning bench needs Godot 4.

## v0.5.0 - 2026-11-17

- New tool and skill `ui-prop-tester`: it walks a web page (in Chromium) or a
  terminal program (in a pseudo-terminal) with seeded random clicks, keys and
  navigation, and checks rules you write (`always`, `eventually`, `next`,
  deadlines) after every step. With no rules it still catches HTTP errors,
  uncaught exceptions, console errors, nonzero exits and malformed terminal
  output. Each run writes a trace you can read (`trace`), view (`browser
  inspect`), replay after a fix (`--reproduce`) and cut down to its shortest
  failing steps (`shrink`). `qa-engineer` and `frontend-developer` can load
  the skill; its launcher builds the tool from your checkout on first use, or
  run `cargo install --path crates/ui-prop-tester`.

## v0.4.11 - 2026-11-16

- New orchestrator skill `make-videos`: ask the orchestrator for devblog
  videos of a game and it turns the git history into a series, 1 milestone per
  episode. It shows you the episode plan, then the scripts, and renders only
  after you approve both. It asks once per series for the length (short or
  long), the cuts (YouTube, vertical feeds, Steam), the call to action and the
  voice. YouTube episodes open with the studio logo; Steam cuts open on
  gameplay and keep the studio logo small on the end card. Ask again later and
  it adds episodes for the new commits or changes the episodes that exist.

## v0.4.10 - 2026-11-16

- New teammate `game-design-incremental-specialist` for incremental, idle and
  upgrade-driven games. Run `horch spawn game-design-incremental-specialist` in
  a game project, or hand it a design document or a one-page idea. It reviews
  a build, designs the math of a new game, designs core and meta loops, and
  proposes new systems. Its new `incremental-game-design` skill turns the game
  into a model, plays it under 3 reset habits, and writes a pacing workbook
  (.xlsx) that shows the beats, the lulls and the cause of each lull. A
  proposed system is tested against a numbers-only control. On a Godot project
  the skill's scan finds the cost formulas, the unlock signals and the
  feedback each one fires. The scripts need Python 3 and `openpyxl`.
- New teammate `addictive-game-design-reviewer` for a gameplay review of a
  built incremental, idle or upgrade-driven game. Run
  `horch spawn addictive-game-design-reviewer` in a game project and name the
  game directory or its src folders. Its new `addictive-game-design-review`
  skill maps the loop of the game, builds the timeline of a new player, and
  runs 18 checks from research on reward and progression. The report ranks
  what to rebalance, redo, add, remove, automate or reveal; each finding has
  a file, a line, 1 change and a test. A system that holds a player by
  pressure, loss or deceit is a finding to remove. The seat changes no game
  file.
- Every task now loses the comments it added before it lands. The new finish
  step `comment-sweep` runs right after the check in every verification
  profile (`minimal`, `light` and `full`): horch queues 1 task for the new
  teammate `comment-remover`, which deletes the comments on the lines the task
  changed and commits in the author's work folder. A change with no code file
  skips it. `comment-remover` carries the new clean-room skill
  `comment-pruning`. The first horch with this step migrates the task ledger to
  version 8 and keeps a backup.
- New teammate `root-cause-auditor`: run `horch spawn root-cause-auditor` in
  any project and it finds the places where code was patched around instead
  of fixed: guards, special cases, flags and wrappers piled beside a comment,
  test or core block that nobody changed. Its report lists each site with the
  commits that patched it, the root cause, and the decisions it needs from
  you first. Tell it which sites to fix and it rewrites each at the root,
  1 commit per site. It runs on Opus at high effort.
- Godot teammates now carry a reference library, the `godot-library` skill:
  35 shelves of advanced and less-common Godot 4.7 techniques (engine
  internals, GDScript and C# speed, threads, servers, rendering, physics,
  navigation, networking, world streaming, deterministic simulation, design
  iteration tools and more), written from the whole official manual, the class
  reference and the engine team's release notes and articles. Each of the 19 `godot-*` teammates
  names the shelves for its role at the top of its briefing and reads the
  version ledger first, so old engine advice does not leak into new code.
  One shelf, `principles-and-performance`, shows where a performance
  technique also serves SRP, DRY, KISS or YAGNI, and every Godot teammate
  reads it before it adds a class, a manager or an optimization.

## v0.4.9 - 2026-11-11

- New teammate `game-design-juicer`: run `horch spawn game-design-juicer` in a
  game project, or hand it a design document, and it writes a ranked report of
  "juice" ideas (hit-stop, squash and stretch, screen kick, particles, sound
  variety), each with starting values and how to check it, balanced so frequent
  actions stay light and big moments stand out. It runs on Fable and falls back
  to Opus when Fable's own usage window is used up.

## v0.4.8 - 2026-11-09

- Video skills now separate short form (15-90 s) from long form (3-15 min YouTube episodes).
- horch no longer types mail over your prompt when the channel relay is live.
  The courier's redeliveries and the `horch fleet` startup probe go through
  the relay, and the probe no longer asks the orchestrator to run `horch inbox`.
  When a live relay refuses or does not confirm a `horch tell orchestrator`
  line, the courier redelivers it through the relay instead of typing it.
- A stalled network no longer hangs `horch ledger finish`. Every git fetch,
  ls-remote and push that horch runs now stops after 10 min (push) or 3 min
  (others) and reports the command, so you can run finish again.

## v0.4.7 - 2026-11-08

- `herdr-fleet` starts again while another fleet runs in the same project.
  In v0.4.6 the new orchestrator exited at launch and its workspace closed,
  while `horch fleet` still said "Done". Now the new fleet leaves the other
  run alone and starts its own, and a fleet whose orchestrator does exit at
  launch reports an error. `horch install` run from a gate or task worktree
  no longer bakes that worktree's roster into the `herdr-fleet` launcher; it
  uses the main checkout's.
- `herdr-fleet sol` launches its Codex orchestrator on `gpt-6.1-sol`.
- A fleet run's PR now says what each task did: the subjects of the task's
  own commits and the files they touch, folded. A task that added no commit
  of its own, such as a gate task, gets no section, and steps that did not
  run are left out instead of showing `-`.
- The `video-*` skills take the promo film's lessons: capture staging,
  zoom plans, beat grids, music continuity, caption holds and stricter QA.
- New bundled engine `hark`: a clean-room sound engine with analysis,
  timeline, recipes and a sound bank, with its skill, the `sound-sourcing`
  skill and the `sound-engineer` and `audio-reviewer` teammates. Every
  hark code file is under 30 % similarity to its reference.
- Video pipeline: the orchestrator delivers finished videos through git LFS
  in 1 PR. QA checks report pass, fail or skip, and a skip that applies, an
  empty scan or a stale report fails. A designed payoff silence is gone, the
  audio ends on the song's real ending, and renders drop `-shortest`.
- The test suite runs faster: the e2e delivery probe, the done push budget
  and slow unit tests no longer wait on real timeouts, and tautological
  tests are rewritten or removed.
- `horch skills path` prints a stable skill script path. A task with no
  commits finishes without a land or push, and 2 first openers of a new
  ledger no longer collide.

## v0.4.6 - 2026-11-06

- Fleet work now flows to an end with no silent stop. Pull is the only
  dispatch model: `horch assign` is gone, `horch spawn` refuses task text,
  and a one-off goes through `horch ledger task "<title>" --persona <p>`.
  Tickets follow `docs/specs/ticket-format.md`, and `horch ledger add-map
  --dry-run` checks them first. A run has a default check (`run new
  --check`), and a task with no check does not land unless its ticket says
  `**Check:** none`. `horch ledger run gate` records the whole-run check, and
  `run close` needs a passing gate and a merged or declined PR. horch spawns
  the code-sweep reviewers itself, at most 3 rounds of at most 3 reviewers.
  Every mail line shows its id, and `horch tell <role> --answers <id>`
  closes 1 question. `horch ledger handoff <path>` hands a task to a fresh
  worker. Wakes are durable and the watchdog reconciles every 30 s. horch
  respawns a dead orchestrator, rarely; `horch fleet stop` prevents it.
  `horch ledger cancel` always stops the worker. Session records move from
  the JSON session ledger into the task ledger. A task-less spawn joins only
  the active run of its own workspace: a run made outside herdr by an older
  horch has no workspace id, so spawn its workers with
  `horch spawn <persona> --run <slug>`. A run that is already open when you
  install this version gets 1 extra wake line for each unresolved event at
  the first watchdog pass, because the wake keys changed. It is harmless.
- Removed competitive dataset rounds. The `multi-herdr-dataset` binary, the
  judge teammate and the fleet run rows are gone. Release archives now hold
  `horch` and `herdr-install`, and `horch install` deletes an old
  `multi-herdr-dataset` file from the install directory.

- Unread mail no longer floods the orchestrator. The courier sends a
  message's full text 1 time only when no first push of it went or the push
  can have missed. Then a NOTE gets nothing, and other unread mail gets 1
  digest line after 5 min and every 15 min after that. Worker panes keep
  their per-message redelivery.
- The `skill-importer` teammate imports a skill repo with the new `skill-intake`
  skill: a security sweep, a clean-room rewrite by 5 hidden, sandboxed role
  workers (`intake-auditor`, `intake-analyst`, `intake-sanitizer`,
  `intake-writer`, `intake-reviewer`), a verify gate, and an install.

## v0.4.5 - 2026-11-05

- A new `one-page-design` teammate and skill turn a design into a one-page
  design document in Stone Librande's style, with a starter page and a page
  checker. The pr finish step is now not applicable for a task that landed
  no commit the main branch lacks.

## v0.4.4 - 2026-11-05

- New teammate `pixel-vfx-artist` makes pixel art effects and sprite
  animations as code: impacts, slashes, spells, fire, pickups, transitions.
  Its new `pixel-vfx` skill drafts an effect, renders a contact sheet, looks at
  it and refines it at least 3 times, adds hit-stop timing, and exports sprite
  sheets with Aseprite-style JSON for Godot, Unity, Phaser and other engines.
  Hits are acted out on a stand-in character with a reacting target, effects
  chain into whole moves, and previews come as contact sheets, GIFs and
  side-by-side comparisons. A second skill, `pixel-vfx-library`, holds
  ready-made example effects in 21 categories to search, copy and recolour.
  The skill's tool needs only Node 18 or later.

## v0.4.3 - 2026-11-02

- Teammates can set `system_prompt: <name>` to start Claude with
  `teammates/system_prompt/<name>.md` appended to its system prompt
  (`--append-system-prompt-file`). Every Opus teammate now starts with
  `sr_eng_system_prompt`, a clear and concise communication guide. A
  fallback to another harness drops it, and `horch teammates --check` fails
  an unknown name.

## v0.4.2 - 2026-11-01

- `horch fleet --verify full|light|minimal` picks how much each task is
  verified before it lands, for the whole run. `light` is the new default:
  the task's check and complexity-sweep, with no AI reviewer workers.
  `full` is the old behaviour, with code-sweep's AI reviewers and recheck;
  `minimal` runs only the check. `horch fleet` prints the profile at
  startup, the orchestrator's briefing names it, and its `horch ledger run
  new` uses it. `HORCH_VERIFY` sets your own default, and `horch ledger run
  new --verify` sets it for 1 run. A run created before keeps its steps;
  `horch fleet` names an active run whose steps differ.

## v0.4.1 - 2026-11-01

- horch now removes stale state whose owner is gone: old spool files, dead
  channel sockets, the registries and mail of closed workspaces, finished
  skill bundles and Codex homes, and killed temp files. Records of closed
  panes end as `PaneVanished`. `horch fleet` and `horch spawn` sweep at most
  once an hour; `horch doctor` counts the stale state, and
  `horch doctor --clean` removes it.
- Worker reports and task-ledger wakes remain queued until `horch inbox`
  acknowledges them. Missing orchestrator registrations no longer drop
  mail, and the courier keeps retrying while the orchestrator is available.
  An expired Claude login pauses delivery and sends one operator notification.
- `horch inbox` shows worker state and unanswered questions. `horch peek
  <role> --lines <n>` reads a worker's recent pane output without typing.
- The watchdog recognizes waits for reviews, unanswered questions and
  background commands, with deadlines and visible reasons. A dead agent
  process is still detected immediately.
- `horch ledger worktree new --from <ref>`, `scratch`, and `drop` support
  alternate branches and disposable work. Drop refuses dirty or unique work;
  `--keep-branch` retains commits when removing a clean worktree.
- `horch sessions` and `horch context` default to the caller's workspace.
  Both accept `--all-workspaces`, `--live` and `--role`; closed panes are
  marked, and multiline session summaries remain readable.
- Codex session discovery matches a unique launch token, so workers started
  together do not share the wrong session or transcript.
- A worker's handoff note can schedule compaction automatically. Ledger
  notes and progress now run the context check, and compaction completion
  counts as progress.
- Fleet startup prints its version and checks message acknowledgement.
  Offline stale-binary checks, live-orchestrator warnings and host-load
  notes make conflicting work visible. Doctor also tests delivery, Docker,
  MCP command availability and sandbox support, and warns about proxy hosts.
- Quota parsers cover captured replies from current Claude Code, Codex and
  Antigravity CLIs. Unknown readings show their reason in `horch quota`.
- `horch note --fact` shares bounded, deduplicated project facts with later
  worker briefs and claims. Briefs name the host and its command-line tools.
- Worker and orchestrator instructions now cover reversible questions,
  background waits, exact permission denials, one completion report and
  delegated verification. Orchestrators retain decisions and get a command
  card on resume; Claude workers pre-allow common read-only commands.
- A Codex worker's exec policy allows only its own `horch ledger`
  subcommands outside its sandbox (`claim`, `worktree`, `progress`, `status`,
  `show`, `steps`, `finish`, `done`); `add`, `add-map` and `reopen` are
  refused. A Codex pane's private codex home, which holds these rules, is
  now in horch's data folder, so a sandboxed worker cannot edit it. `finish`
  runs the check command of a Codex worker inside `codex sandbox`, in the
  same `fleet_write` profile as its pane: the check can write only the
  worktree and horch's state folder, and it keeps the task's check timeout.
  Only the git, push and `gh` steps of `finish` run outside the sandbox.
  On Windows, horch removes the old broad
  `horch ledger` worker rule from the shared codex rules file. That file
  serves every codex session, so after a Codex orchestrator starts, its
  broad `horch ledger` rule applies to Windows workers too. Every worker
  briefing tells the worker to run each `horch ledger` command alone and
  carries the network-safety rule. `horch teammates --check` fails for a
  Codex teammate without these lines, and for a Codex pane with the network
  whose briefing says it has none. The Codex orchestrator briefing no longer
  says its sandbox has no network. An overlay of `_base/fleet-worker.md`
  must merge the new ledger lines and the `== Network ==` section.
- The task ledger upgrades to schema 6. Older horch binaries refuse the
  upgraded database, so every fleet that shares `~/.horch/ledger.sqlite3`
  needs the updated binary. The upgrade keeps every existing row.
- Parked worktrees now reach an operator decision. `horch worktree triage`
  (`--json` for scripts) lists each worktree under `.worktrees/` that no live
  worker holds and no step settles, with its commits ahead and behind,
  diffstat, uncommitted files, conflicts and disk. `horch worktree triage
  apply <file|->` runs the decisions of a reply table (`LAND`, `PR`,
  `FINISH`, `ARCHIVE`, `KEEP`, `DELETE`) and refuses the whole reply when
  1 line is bad. No decision forces git or loses a commit: `ARCHIVE` and
  `DELETE` keep the tip under `refs/horch/archive/` or `refs/horch/trash/`.
  `horch worktree restore <name>` makes the folder again from that ref, and
  `horch ledger gc` deletes trash refs older than 30 days. `horch fleet`
  starts the `worktree-steward` teammate beside the orchestrator when triage
  finds 1 or more parked worktrees.
- `horch ledger run close` and `run close --abandon` refuse while a parked
  worktree of the run is on disk with no decision. `--abandon` still cancels
  the open tasks, but the run stays active until `horch worktree triage
  apply` decides each worktree.
- `horch ledger status` prints `Parked worktrees: N (X GB, measured <age>
  ago)`. The size is the one `horch worktree triage` stored, so `status`
  walks no folder. Rows triage did not measure add `; K not measured`, and
  with no measurement the line says `(disk not measured; run horch worktree
  triage)`.
- In the worker's own pane, `horch ledger finish` runs its steps detached.
  It prints `finish runs (PID n); horch tells you the result. End your turn
  now`, exits 0, and mails the result to the worker when the steps end. A
  second finish while that run is alive starts nothing. `--wait`, `--json`
  and a call from any other pane run the steps in the foreground as before.
- The finish check has a timeout: 20 minutes by default, set per task with
  `horch ledger add --check-timeout <seconds>`. A check past it fails and
  its whole process group is stopped. `land` runs the check outside the land
  lock, and a land that waits names the holder every 30 s. A failed push is
  retried by the next `finish`, and a commit after the land runs the check,
  review and land again.
- `horch ledger add --shared` tasks run 1 at a time. A shared claim refuses
  unless the main checkout is on the run branch and prints the `git switch`
  line; land refuses a task with no commit since its claim.
- Code-sweep rounds belong to the task, so a replacement worker reuses a
  finished round. `horch ledger finish --rereview` starts a new round for
  the same tree, and the orchestrator can rule that 1 finding does not block
  with `horch ledger waive`. A reviewer that cannot run hands the round to
  the other reviewer persona. Complexity-sweep no longer sends `.rs` or `.gd`
  files to the TypeScript analyser.
- Task-ledger git runs with repository hooks off (`core.hooksPath=/dev/null`)
  and `GIT_CONFIG_NOSYSTEM=1`, as worktree landing already did. Ledger push,
  rebase, merge and `worktree add` no longer run repo hooks. git, the check,
  `gh` and the complexity tool get no inherited `GIT_DIR` or
  `GIT_WORK_TREE`, and git never prompts.
- `horch ledger run close [--abandon]` ends a run, and `run new
  --max-attempts <n>` sets how often a task is tried (default 3). After the
  last attempt the task is held with 1 `QUESTION` wake; `horch ledger
  requeue` releases it. `horch ledger unblock <task> --from <blocker>` drops
  1 dependency, and `status` names tasks that wait for a cancelled task.
  `horch ledger cancel --stop` also stops the worker. `finish`, land and
  `done` refuse a cancelled task. `horch spawn --run <run>` names the run a
  worker joins; ledger commands use the run of the caller's workspace, and
  `horch assign` refuses only in the workspace that owns an active run.
- A failed or refused spawn ends its worker row as `launch_failed`. The
  watchdog ends pre-claim rows whose process is gone, wakes once for a live
  worker that does not claim in 10 minutes, and `ledger status` marks stale
  rows `STALE`.
- `horch ledger status` (text and `--json`) shows the watchdog's version and
  binary, and ends the line with `OLD BINARY: ...` when the watchdog runs
  another build. `horch install` and the next ledger command stop a watchdog
  of another build by its recorded PID and start time, then start one on the
  current binary.
- A herdr `working` state with no timer and no transcript counts as a
  check-in for up to 2 times the stall rounds; then the worker is `suspect`
  with 1 wake, and dead at the next check. Each check note names the signals
  the watchdog could not read. Detached horch processes no longer inherit
  the starting pane's identity, so a wake goes to the run's own workspace.
- `horch doctor` warns when `codex-reviewer` or `architect-reviewer` cannot
  run on the host (not in the roster, or its binary is missing or broken),
  and for an offered harness with no timer format and no transcript lookup,
  whose workers the watchdog cannot see progress.
- `horch fleet` and `horch doctor` warn while herdr resumes agents on
  restore, and name `herdr update --handoff`. A pane that herdr resumed for
  a registered worker gets that worker's identity back.
- Inside a fleet, `horch inbox` acknowledges the orchestrator's mail only in
  the registered orchestrator pane. Another pane gets the mail as with
  `--peek`, and 1 stderr line that says so. A worker's `horch inbox` prints
  and acknowledges the mail to its own role. horch's own notices to a worker,
  such as reviews-in, stay queued until the worker acts on them.
- horch refuses a registry or mail folder that another user owns or that
  others can write, and names the path. New registry, mail, spool and compact
  folders are mode 0700 and their files 0600. An old temp registry is copied
  once into the state folder, and one that others can write is not copied.
- `horch telemetry ensure` no longer waits a fixed 5 s for the collector it
  starts, so a slow start on a loaded host no longer opens a second collector
  workspace. A later `ensure` reports a start in progress and starts no
  other. `ensure`, `horch telemetry` and `horch quota` report a failed start
  on stderr, and the next `ensure` starts the collector again.
- When `horch telemetry ensure` (and so `horch install`) replaces a collector
  that runs an old binary, it now says why: the binary was rebuilt or
  reinstalled at the same path, or the collector ran another path. It no
  longer prints the same path twice.
- A failed `horch fleet` or `horch orchestration` start leaves no workspace
  and no live orchestrator record. With `HORCH_STATE_DIR` set and
  `HORCH_LEDGER_DB` unset, `fleet`, `spawn` and `doctor` warn that the task
  ledger is still shared; with `HORCH_LEDGER_DB` set, the orchestrator pane
  gets it too.
- Agent CLI updates run once at a time per CLI and skip a CLI checked less
  than 24 hours ago (`horch update` always runs). An updater past the timeout
  is left running, not killed, and later runs skip it until it ends.
- `horch context --over` shows how long ago each compaction request was
  made, marks a request with no `COMPACT-READY` after 20 minutes as
  `request-stale`, and lists a failed compaction with its step. `--request`
  asks again on a stale or failed row, at most 2 times in one cycle.
- `horch done` and `horch worktree list` skip a worktree whose folder is
  gone, with a `skipped worktree <path> (...)` note on stderr, and report the
  rest. They report only worktrees under the repo's `.worktrees/` folder that
  the task ledger does not record, so your own checkouts and other workers'
  ledger worktrees are no longer `UNREGISTERED`.
- `just verify` and CI run `cargo doc` with warnings as errors, and clippy
  fails on an `unsafe` block without a `// SAFETY:` note
  (`undocumented_unsafe_blocks`).

## v0.4.0 - 2026-10-29

- Fleet role registrations, briefs and launch records now live in horch's
  state folder, so clearing temporary files no longer breaks a running
  fleet. Fleets started before the upgrade still resolve their old records,
  and worker panes inherit the fleet's state-folder setting.
- `horch done` and `horch ledger done` record completion before pushing the
  report and limit all pushes together to 20 seconds. Reports stay queued
  for the courier when the orchestrator is slow or still starting, so a
  worker can finish within its command timeout.
- A ledger claim now gives a usable absolute ticket path when the ticket
  is absent from the worker's worktree, including tickets in ignored
  folders. Queue wait reasons now name the task holding a shared file.
- `horch inbox` now prints the role list first, then pending messages, and
  ends with `N messages acknowledged`. It used to print messages first.
  `horch inbox --roles` prints only the roles and leaves mail pending.
  `horch inbox --peek` prints mail and leaves it pending. Mail is for the
  orchestrator only: a worker gets only the role list. A script that read
  the role list from `horch inbox` should use `--roles`. A script that must
  not acknowledge mail should use `--peek`. The reminder other commands print
  now reads "N messages are not acknowledged", without "worker". If herdr
  does not answer for 5 seconds, `inbox` stops that herdr call, marks the
  pane states unknown, and still prints mail.

## v0.3.1 - 2026-10-28

- `horch fleet` and `horch orchestration` install a newer multi-herdr
  release before the fleet starts, then restart on it. `--no-update` or
  `HORCH_NO_UPDATE=1` skips it; a failed update starts the fleet on the
  version you have.
- Codex workers and the Codex orchestrator can write anywhere in the folder
  they start in, `.git` included, so they can commit and make worktrees.
  Outside that folder everything is read-only, `/tmp` too, and a worker can
  stop only processes it started. They now have the network and live web
  search. `--approve-for-me` is gone: a command the sandbox refuses fails.

## v0.3.0 - 2026-10-28

- The task ledger: `horch ledger` is now a queue the orchestrator and its
  workers share (`~/.horch/ledger.sqlite3`). The orchestrator queues tickets
  (`run new`, `add-map`, `plan-workers`) and spawns workers with no task;
  each worker claims its own, and cannot finish until `horch ledger finish`
  has run the review and complexity sweeps, landed the work on the run
  branch, updated the run's pull request and safely removed its worktree.
- Workers check in every 30 s, and a watchdog replaces a worker that stops
  making progress. A worker is stopped only by the process IDs the ledger
  recorded (`horch ledger stop`); nothing stops processes by name any more.
- `horch ledger import` brings in the old session ledgers, and
  `horch ledger unfinished` lists past work that never landed.
- The old ledger plumbing moved to `horch ledger legacy`. In a ledger run,
  `horch assign` refuses: queue work with `horch ledger add` instead.

## v0.2.1 - 2026-10-27

- The agent CLI update step waits out a 7-day release cooldown: a CLI updates
  only once its newest release is at least 7 days old, and the package
  managers its updater calls (npm, pnpm, yarn, uv, pip) get the same cutoff.
  Antigravity and Prime, whose release dates horch cannot read, no longer
  update automatically. `HORCH_UPDATE_COOLDOWN_DAYS` sets the cooldown.

## v0.2.0 - 2026-10-25

- Codex workers and the Codex orchestrator start with `--approve-for-me`:
  a request to act outside the sandbox goes to Codex's automatic reviewer
  instead of failing. Plan panes stay read-only with the same reviewer.
- Worker reports stay queued until `horch inbox` acknowledges them. The
  courier resends them to an idle orchestrator.
- Prebuilt releases for macOS, Linux and Windows, with `horch self-update`
  and a boot-time notice when a newer release exists.
- `horch tell` keeps long messages in a folder per workspace, so one fleet
  can no longer read another fleet's messages.
