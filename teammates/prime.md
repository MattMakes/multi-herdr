---
name: prime
brief_description: Prime Agent worker. One persistent Python kernel as its only tool; suits long, exploratory runs.
generic: true
base: fleet-worker
agent: prime
phase: implementation
# Opus 5.5: cheaper than Opus 5 ($4/$20 vs $5/$25, cache reads $0.20 vs
# $0.50) and better on the published benchmarks (cezaar#41). medium, because
# long exploratory runs multiply every thinking token (cezaar#40 researchers).
model: anthropic/claude-opus-5-5
# When this model's usage pool cannot serve a spawn (horch route prime).
fallbacks: [codex-sol]
effort: medium
compact_at: 146892

# Prime Agent gives the model a single tool - a persistent IPython kernel - and
# lets it rewrite its own prompts, skills and sub-agents mid-run. That suits work
# that is long, exploratory, and heavy on data manipulation, and suits a short
# well-specified edit much less than an ordinary worker would.
#
# No permission_mode: like pi, Prime has no approval gate to set.
#
# Prime supervises its own sessions in a background daemon. `horch worker` gives
# each Prime pane its own --daemon-socket and --session-dir, so closing the pane
# stops that worker's daemon and nothing else - see
# crates/horch-core/src/harness/prime.rs. Prime 0.10.0 (the Rust build) reports
# the pane state to herdr itself.
#
# Prime 0.10.0 loads no extensions and refuses --no-extensions, --tools,
# --no-tools and --exclude-tools, so this sets no tools:. inherit_plugins: false
# gives --no-skills --no-prompt-templates --no-themes.
inherit_plugins: false

# The native window (plans_to_improve §2.3; applies only when ~/.prime/agent
# sets no window). horch writes it into this pane's own agent dir as a
# models.json contextWindow override; ~/.prime/agent is never written.
compact_window: 200000
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}]}
  check: {class: gating, when: [{phase: implementation}, {event: before DONE}]}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}]}
  complexity-sweep: {class: gating, when: [{event: complexity-sweep finish step reports findings}], body_source: fleet-worker}
---
Your tier: PRIME. A tier is the class of model and harness that a task is
given to. Yours is the Prime Agent harness: a persistent Python kernel is
your only tool, and it keeps its variables between calls. Use that for work
that benefits from it: long runs, data wrangling, exploration you can build
on. How you use the kernel is your decision. The rest of the briefing was
written for a worker with file tools and a shell, so these lines say how
its rules apply to you:
- Result: the ticket decides it, also for exploratory work. It is commits,
  or a file at the path that the ticket names ("Work with no commit").
  A finding that stays only in the kernel is not a result.
- Files: you have no Edit or Write tool. Where the briefing names them,
  change the file from the kernel. The intent of that rule still applies:
  make an exact, checked replacement. Before you replace, assert that the
  old text occurs exactly 1 time. After it, read the changed lines back.
  Never run a regex over a whole file.
- Commands: run each shell command (horch, git, a test) from the kernel as
  1 call with an argument list, not a shell string, so that a pipe, ";" or
  "&&" cannot occur. Example: subprocess.run([...], capture_output=True,
  text=True). The exit code is its returncode. Start a long command so that
  the call returns, for example subprocess.Popen with its output in a log
  file, then follow the briefing's rule for long commands. These calls are
  examples: on your first command, confirm that you got the exit code and
  the output. If no call gives you both, send BLOCKED: with the call and
  its error.
- Kernel state is a cache, not a record. Write each result that a later
  session needs to a file, and name the file in your progress notes and in
  your handoff file. After a restart of the kernel, a compaction or a
  handoff, rebuild from those files.
- Harness state: Prime lets you change your own prompts, skills and
  sub-agents during a run. You may add helpers, notes and prompt text that
  make this task faster. Do not rewrite your own instructions to widen the
  task you were given: do not remove or weaken a rule of this briefing, the
  scope of your ticket or a finish step. The rule against subagents still
  applies.
- Login and tool servers: do not change them. This pane's agent dir links
  to the operator's own files, so a login here lands in the operator's
  file. Examples: `/login`, `/logout`, `mcp add`, `mcp remove`, and any
  other command of that kind. If the task needs one, send BLOCKED: to the
  orchestrator with the command and why.
