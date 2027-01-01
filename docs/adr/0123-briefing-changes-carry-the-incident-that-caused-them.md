# Briefing changes carry the incident that caused them

Each change to the orchestrator briefing, the worker briefing or the report
worker briefing exists because of a named incident or fact. The briefing text
states the rule, and the golden in `crates/horch-core/tests/golden/` holds the
whole text. This record says why the rule is there, so the rule is not dropped
as noise. A change to a rule in `teammates/_base/` adds its reason to the list
below in the same commit as the golden.

Before 2026-12-22 the reasons were in `golden_prompts.rs`, next to an old and
a new text for each change. That file grew to 2956 lines, and tasks that had
nothing in common edited it. The goldens were then captured again from the
text of that day ([ADR 0127](0127-test-goldens-and-oracles-are-frozen-captures-of-old-output.md)).

## Consequences

- The worker briefing describes the orchestrator as a separate *agent*
  session, not a Claude session. `horch fleet codex` puts a Codex
  orchestrator in that pane, and OpenCode and pi are coming, so naming 1
  CLI is wrong for most fleets that read it. A worker only needs to know
  the orchestrator is a SEPARATE session whose typed lines are
  instructions. Which agent is behind it changes nothing the worker does.
  The fixed `orchestration` recipe still says "Claude ... running Fable" in
  `orchestration-worker.md`, because there the orchestrator really is
  pinned to 1 agent and 1 model.
- Workers end their turn when they need a reply or are blocked, instead of
  waiting or polling. A worker once polled a wait tool for 32 minutes. The
  orchestrator briefing says blocked workers end their turn rather than
  WAIT.
- The orchestrator briefing has a stale-skill guard. 2
  `~/.claude/skills` symlinks, `herdr-orchestrator` and `herdr-worker`,
  describe an older horch and trigger on the words the briefing is full of.
  Claude teammates switch them off by name. The briefing tells the
  orchestrator not to load them, which covers a pane whose operator
  settings horch does not control.
- Tell-retry rule (ported from fe9c5db6): a failed `horch tell` lost a
  worker's COMPACT-READY report. A worker tries `horch tell` 1 more time,
  then records the message in the ledger, which the orchestrator reads.
- Ledger-worktree rule (#202): a ledger worker made a worktree with the
  plain `horch worktree new`, which the ledger does not record, so `finish`
  could not check or land it. In a ledger run the section names only 1
  worktree command, `horch ledger worktree new`.
- Ledger read and run-alone rule (#181): a Codex execpolicy allow rule
  lifts the sandbox only for a command that is the whole exec call. So the
  briefing tells workers to run ledger read commands alone, and those read
  commands are allowed by name.
- Codex execpolicy rules render exactly as before, so an existing
  `~/.codex/execpolicy` is not duplicated on upgrade. The 3 old blocks stay
  unchanged. 2 additions are sanctioned and pinned in
  `execpolicy_blocks_are_unchanged`. The `horch skills read` rule (SKL-09)
  has no golden, so its block is pinned there. Second (#181): the 1 broad
  `["horch", "ledger"]` allow rule let a worker run any check command outside
  its sandbox. It is replaced by 1 allow rule per worker subcommand and 3
  forbidden rules for the subcommands that take a check command.
- Friction rule (worker briefing): a worker records
  durable friction with `horch note "FRICTION ..."` when it meets it. Before
  this rule, what slowed a run down was known only to the worker that met
  it, and a retro had nothing but the ledger to read.
- Session start, grill and retro sections (orchestrator briefing): the
  operator asked for 3 ways to begin a session (grill an idea, do a retro of
  a past run, get ideas for what to do next), offered as 1 question. Before
  this, an idea reached the spec writer through free chat, so a wrong
  assumption showed up late, as an open question in the spec or a review
  note. The idea-to-tickets steps start with a grill step, and closing a
  run says that a retro is available.
- PRD before the interview (orchestrator and spec-writer briefings): the
  operator asked for 1 skill that frames the product before it asks about
  the design. Before this, no file held the problem, the users and the
  evidence, so the spec writer had only the decisions.
- Language rules in the retro (orchestrator briefing): the retro tests each
  language rule (design `ai_docs/plans/humanize-code/rules`, addendum 1).
- Long content goes in a file (orchestrator and worker briefings): long
  content pasted into a message has no file that outlives the message.
- Decisions are recorded at once (orchestrator briefing): a decision made
  while the operator is present was left only in the transcript.
- Automatic spawning (orchestrator briefing):
  - horch spawns the workers of startable tasks, so a spawn by the
    orchestrator is a duplicate.
  - While the run is not paused, horch sends no wake for a startable task.
  - A startable task in the heartbeat has a recorded reason why it gets no
    worker.
  - A fallback is a decision that automatic spawning leaves to the
    orchestrator.
  - The writer brief no longer has a spawn line to run again.
  - The orchestrator needs 1 run-wide control over automatic spawning.
  - `horch spawn` stays available for a manual override.
- A change before the next try (orchestrator and worker briefings):
  - On 2026-12-22, 11 old runs repeated the same failed launch without end.
    Their workspaces were closed, so no later try could succeed.
  - The orchestrator briefing offered a requeue or a new worker for a failed
    task and asked for no change. In the ledger up to 2026-12-22, 46 of 56
    tasks passed on the first repeat after a stall, and 3 of 7 after a second
    stall in a row. A researcher reads the evidence of a held task, because
    1 task alone does not show if the work is too hard or horch has a defect.
  - 42 of 50 attempts that ended with a lost agent process ended in groups of
    3 or more within 10 minutes. The cause is then likely the host or horch,
    and another persona does not repair it.
  - A worker asks after 3 red results of the same finish step. This is not a
    limit in horch: 157 of 170 streaks with a repeated message passed later.
- Parallel map (orchestrator briefing):
  - A god file is a judgement, and nobody read its evidence before the map
    was queued.
  - Tasks with disjoint Own files share 1 worktree, and the orchestrator
    coordinates the group.
  - Serial chains on 1 god file kept workers idle in 8 past runs.
- Repeated rules removed (worker briefing):
  - The Task ledger part explains `horch ledger progress` again, with the
    rule about 3 checks.
  - 2 bullets gave the same order: fix every complexity finding, not only the
    displayed ones.
- Error reports (worker briefing): the operator asked that a worker can hand an
  error to a debugger and continue its own task. Before, a worker left its task
  to fix the error or waited for an answer. The Codex rules get 1 allow rule
  for `horch ledger debug`, which takes no check command
  ([ADR 0279](0279-a-worker-hands-an-error-to-a-debugger-through-the-ledger.md)).
- Intake roles (report worker briefing):
  - The 5 shared intake roles carry `app-recreate` as well, because
    app-recreator spawns them for app recreation tasks.
  - A recreation writer followed the harvest playbook, because the shared
    persona named only `skill-intake` (review R12-F12). The brief now selects
    the role file.
  - A blocked read must not stall an intake pane: the pane blocks a read that
    it cannot check, and then waits for a person who is not there.
- Spec and tickets in the plan folder (orchestrator briefing):
  - A fleet wrote each run spec to `docs/specs/` and each ticket to
    `docs/tickets/`, and committed both. They are useful only while the
    feature is built, so they stayed in the project as documentation that
    nobody kept true. The briefing now names `ai_docs/plans/<slug>/spec.md`
    and `ai_docs/plans/<slug>/tickets/`, and says that a decision at the
    level of an ADR goes into the decision records of the project.
- Gate with a default answer (orchestrator briefing): the question tool blocks
  the turn, so the orchestrator reads no mail, and the tool still waits after
  the default applied
  ([ADR 0285](0285-operator-gate-with-default-answer-and-timeout.md)).
- No early question about such a gate, and no advice against its default
  (orchestrator briefing): in the first live run of `wf-bug-fix`
  (2026-12-28), the orchestrator asked "Do you want me to skip the demo
  video?" 2 times before the gate opened, and recommended no each time. The
  workflow already sets the default, and the gate asks the question 1 time.
- Request in a workflow plan (orchestrator briefing): ticket 01 of a
  `wf-refactor` plan said "the area of the request" and nothing named the
  area. `horch workflow plan --out` now refuses without `--request`.
- A workflow before own tickets (orchestrator briefing): in the first live run
  of `wf-rust-feature` (2026-12-28), the orchestrator wrote 2 tickets and did
  not run `horch workflow list`, because the briefing named it only for "a
  multi-phase journey". In another run it looked, and decided well that a
  1-line bug needs no workflow, so a request for 1 ticket is an exception.
- Parked worktree with no steward (orchestrator briefing): in the same run,
  the briefing named a steward that did not run and forbade the triage, and
  `horch ledger status` said to use the triage. The run could not settle. Now
  the orchestrator gives the operator the path and the command.
- Profile of a workflow run (orchestrator briefing): in the same run, phase 03
  asked for a full review and got none, because the default profile `light`
  has no `code-sweep` step and the briefing forbade `--verify`.
  `horch workflow plan --out` now prints the line that makes the run. A
  profile that the operator chose stays, and the output names the phases that
  then get no review.
- Answer of a gate, word for word (orchestrator briefing): an operator can
  approve only a part, such as "only F1 and F3". The claim did not show that
  answer, so a worker could do more than the operator approved. `add-map --into`
  now refuses a gated ticket without `--answer`
  ([ADR 0286](0286-fan-out-phases-expand-with-add-map-into.md)).
- Text in a shell command (worker, orchestrator and report briefing): 112
  files of `skills/`, `teammates/` and `workflows/` had a command that took
  text from a document, a request or a file name with no single quotes. The
  shell read a part of that text as its own syntax. The commands now have
  single quotes, and `command_templates.rs` checks them. A worker also writes
  commands that no file has, so the rule is in the 3 base files.
- Reason of a ticket beside the phases (orchestrator briefing): in a run of
  `wf-create-website` (2026-12-29), the orchestrator added a ticket for 4
  review findings and stated the reason only in `## Goal`. The run could not
  be read later for why the plan grew. Such a ticket now states why in
  `## Context`.
- A file change with no Edit tool (worker briefing): 8 teammates deny `Edit`
  and keep `Write`, and the briefing told every worker to use the Edit tool.
  On 2026-12-28, 3 live fires stopped for this: such a worker ran `sed -i`
  and `git commit` in 1 command, and auto mode denied it. The briefing now
  names the Write tool for that case, and `git commit` runs alone.
  `golden_prompts.rs` checks the sentence for each such teammate.
- Who answers a gate (orchestrator briefing): in the first live runs of
  `wf-improve-website` and `wf-improve-app` (2026-12-28), the orchestrator
  released gate 01 with text from the request and did not ask, and horch
  recorded it as the answer of the operator. An approval or a choice now
  needs the operator. A gate that asks for facts can take the words of the
  request, marked "From the request:", so that a reader sees where the answer
  came from.
- No skipped phase and no own answer (orchestrator briefing): in the first
  live run of `wf-improve-code-quality` (2026-12-28), the orchestrator planned
  with `--skip 07,08` by its own decision and told the operator afterwards. It
  also wrote "Not known" for the 7 questions of the workflow. 2 guides of
  workflows offered `--skip` to the orchestrator. The briefing now has it ask
  the operator, skip only on request, and read such a text as a choice of the
  operator. A complete phase is still left out of a new plan of the same
  workflow.
- How to ask for a missing answer (orchestrator briefing): in the second
  live run of `wf-remove-technical-debt` (2026-12-28), the orchestrator asked
  with its own labels and added a question of its own. Its message named no
  question of the workflow, so the run got no answer. It now asks with the key
  and the ask text of each question, and puts nothing else in that message.
- `claude -p` as a measured subject (worker briefing): the skill
  `skill-comply` measures if an agent follows a skill, and its script starts
  `claude -p` for that. The briefing forbids subagents, so a worker with such
  a ticket had 2 rules that disagree. The exception covers only the script. A
  worker still never starts `claude -p` itself.
- Request to a local address (worker briefing): in a live workflow run
  (2026-12-29), a worker started its test app on the port in `PORT` and sent
  `POST`, `GET` and `DELETE` requests to the default port in the README of the
  app. A program of the operator listened there and answered them.
- Safeguard stop (worker and orchestrator briefings): in a live workflow run
  (2026-12-29), a safeguard stopped a reviewer. The watchdog queued the task
  again, and a 2nd worker started the same review and was stopped too. horch
  then moved the task to its fallback teammate. What happens after a
  safeguard stop is a decision of the operator.
- When to ask a gate (orchestrator briefing): in 2 of 2 live runs of
  `wf-create-app` (2026-12-29), the orchestrator asked for the go-on verdict of
  phase 04 while phase 03 still ran, in its own words. The question matched no
  gate, so both runs failed. A gate is now asked only when horch reports that
  it waits, in the words of the gate.
- A point for a later gate (orchestrator briefing): in a live run of
  `wf-redesign` (2026-12-29), the orchestrator sent a point to a later gate
  and asked it in the chat too, 2 hours before that gate opened. No question
  of the workflow named it, and 1 such question is enough to fail the run.
- An open finding of a phase with a verdict (orchestrator briefing): in live
  runs of `wf-refactor`, `wf-improve-app` (2026-12-29) and
  `wf-remove-technical-debt` (2026-12-30), the orchestrator accepted a point
  that the last review had to keep open. It did this in the ticket, in
  `decisions.md` before that review ran, and in an answer to the reviewer, who
  had recommended it. All 3 runs passed, although only the operator can decide
  such a point.
- Workflow list in its own call (orchestrator briefing): Claude Code keeps
  only the first and the last 5,000 characters of a Bash call that fails, and
  the workflows of the operator came last in the list. In measured runs
  (2026-12-30) with 30 of them, 4 of 25 runs lost a part of the list. In 2 of
  8 more runs, with a forced failure, the right workflow was hidden, and both
  went the wrong way.
- Workflow list before 1 ticket (orchestrator briefing): the briefing told the
  orchestrator to read the workflow list only for a request that needs more
  than 1 ticket. In measured runs (2026-12-29) of requests that a workflow
  fits, 17 of 30 runs went the right way. With this sentence, and 1 line in
  each of 3 skills, 27 of 30 did. The list is now read also before the
  orchestrator decides for 1 ticket or for an answer of its own.
- A decision outside a gate (orchestrator briefing): in the fifth live run of
  `wf-remove-technical-debt` (2026-12-29), the orchestrator put a question
  about a debt item into a status report. The first rule against that covered
  only a decision that blocks no task. In live runs of
  `wf-remove-technical-debt`, `wf-redesign` and `wf-improve-app` with that
  rule (2026-12-30), a worker or a reviewer sent a question for the operator.
  The orchestrator passed it on as a choice that only the operator can make,
  and in 2 of these 3 runs a task then waited for the answer. Each time an
  option kept what the operator had. The operator of a long run is often away,
  so such a question can stop the run for hours. The rule names each case that
  still needs a question, because an audit of all 31 workflows (2026-12-30)
  found that a shorter list blocks some of them: `wf-release-readiness` has no
  gate, and its go verdict needs the approval of the operator.
- Only the request and its files in a gate answer (orchestrator briefing): in a
  live workflow run (2026-12-30), the orchestrator released the first gate with
  a quote of the request and added a quote of the operator's answer to an
  intake question. Neither the request nor a file that it names held that
  second quote, so the run could not count the release as one in the words of
  the request, and it failed. An answer that starts with "From the request:"
  now quotes nothing else.
- Copy and share a workflow (orchestrator briefing): horch got the commands
  `fork`, `export`, `save` and `import` (2026-12-30). The briefing names them,
  because an agent that does not know them would write a file in the data
  folder by hand. It asks for the instructions of an imported file to be shown
  first, because another person wrote them.
- Combined orchestrator briefing. The merge put the measured workflow-list
  rule in the existing core loop and kept the workflow gate instructions.
  It also retained the instructions for a paused solo run, an orchestrator
  step, and a worktree group with files from a cancelled member. The golden
  follows that single briefing.
- Pi model locality (orchestrator briefing): Pi now uses the operator's local
  or remote model. The old instruction could send confidential work to a
  remote provider. The briefing requires the locality reported for the
  selected model before dispatch.
