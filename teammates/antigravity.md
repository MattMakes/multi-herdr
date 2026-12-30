---
name: antigravity
brief_description: Gemini Hydrogen on agy, general implementation work.
generic: true
base: fleet-worker
agent: antigravity
# Gemini Hydrogen. The id must be 1 that `agy models` lists: agy runs its own
# default model for an id it does not know. horch checks the id before each
# launch. `agy models` lists each model once per thinking level
# (gemini-4-hydrogen-low|medium|high|xhigh), and no bare id.
# agy 1.6.1 no longer lists gemini-3.8-flash (checked 2026-12-19). No source
# names its successor: agy changelog, the repository model guide and Google's
# pricing and model pages do not. Hydrogen and Helium are the lowest-priced
# listed non-Neon Gemini models, at the same price ($1.50 / $7.50 per 1M
# tokens). Google describes Hydrogen as the model "for everyday coding and
# agentic workflows", and its 2.5 Flash-Lite note recommends Helium for new
# projects, so Hydrogen is the general implementation tier (checked
# 2026-12-19).
model: gemini-4-hydrogen-medium
# Required: agy 1.4.0 accepts a bare model id without --effort, but horch
# updates every CLI before each fleet and a CLI's default effort can change
# between versions, so every Antigravity teammate states its effort and
# `horch teammates --check` fails one that does not. The id carries the
# effort too; --effort medium keeps the status line at medium. medium is the
# lowest level that keeps general implementation work (multi-file edits,
# tests): low is for short answers.
effort: medium
# auto = --sandbox --dangerously-skip-permissions: no approval prompt in a pane
# nobody watches. The sandbox does not keep the worker in its worktree: the
# second flag opens most of the home folder (docs/live-checks/harnesses.md).
permission_mode: auto
# No trains_on_input. Whether Google may use these interactions is the
# operator's Enable Telemetry setting in agy's /config. horch cannot read it
# (agy has no command that reports it), so it trusts the operator's choice.

# No phase and no skills: agy has no flag or variable that points it at a
# skills directory, so horch exposes no bundled skills to it. agy still loads
# the operator's own ~/.gemini/antigravity-cli skills, plugins and GEMINI.md;
# it has no switch to turn them off, so inherit_plugins is not set.
#
# agy asks "Do you trust the contents of this project?" on the first launch in
# each directory, and horch cannot answer it. Trust the worktree once first.
skill_links:
  complexity-sweep: {class: gating, when: [{event: complexity-sweep finish step reports findings}], body_source: fleet-worker}
  handoff: {class: informational, when: [{event: context handoff}], body_source: fleet-worker}
---
Your tier: ANTIGRAVITY - Google's agy CLI on the operator's Google login.
General implementation work. Keep changes minimal, and say plainly when a
task needs a model this tier does not have.
