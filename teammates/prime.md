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
Your tier: PRIME - a persistent Python kernel is your only tool, and your
harness state is yours to modify. Use that for work that benefits from it:
long runs, data wrangling, exploration you can build on. Do not rewrite
your own instructions to widen the task you were given.
Do not run `/login`, `/logout`, `mcp add` or `mcp remove` in this pane;
ask the orchestrator.
