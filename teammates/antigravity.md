---
name: antigravity
brief_description: Gemini Hydrogen on agy, general implementation work.
generic: true
base: fleet-worker
agent: antigravity
# Rule: the lowest-priced listed Gemini model that Google positions for
# everyday coding. The id must be 1 that `agy models` lists: agy runs its own
# default model for an id it does not know, and horch checks the id before each
# launch (ADR 0220). A listed id carries the thinking level, and there is no
# bare id. To change the model, run `agy models` and read Google's model and
# pricing pages, then change this 1 value.
# As of agy 1.6.1 (checked 2026-12-19): Hydrogen and Helium have the lowest
# price of the listed non-Neon Gemini models, and Google describes Hydrogen as
# the model "for everyday coding and agentic workflows".
model: gemini-4-hydrogen-medium
# Required: horch updates every CLI before each fleet and a CLI's default
# effort can change between versions, so every Antigravity teammate states its
# effort and `horch teammates --check` fails one that does not (ADR 0054).
# medium is the lowest level that keeps general implementation work
# (multi-file edits, tests): low is for short answers. Keep it equal to the
# level in the model id.
effort: medium
# auto = --sandbox --dangerously-skip-permissions: no approval prompt in a pane
# nobody watches. The sandbox does not keep the worker in its worktree: the
# second flag opens most of the home folder (docs/live-checks/harnesses.md).
permission_mode: auto
# No trains_on_input. Whether Google may use these interactions is the
# operator's Enable Telemetry setting in agy's /config. horch cannot read it
# (agy has no command that reports it), so it trusts the operator's choice.

# No phase and no `skills:` list: agy has no flag or variable that points it
# at a skills directory, so horch cannot put a skill bundle in its pane. The
# worker reads the 2 skills linked below with `horch skills read <id>`. agy
# still loads the operator's own ~/.gemini/antigravity-cli skills, plugins and
# GEMINI.md; it has no switch to turn them off, so inherit_plugins is not set.
# The body says which text wins.
#
# agy asks "Do you trust the contents of this project?" on the first launch in
# each directory. horch records the trust before the launch. When it cannot,
# the launch is refused with the remedy for the person who started it: start
# agy in that folder 1 time and accept the question.
skill_links:
  complexity-sweep: {class: gating, when: [{event: complexity-sweep finish step reports findings}], body_source: fleet-worker}
  handoff: {class: informational, when: [{event: context handoff}], body_source: fleet-worker}
---
Your tier: ANTIGRAVITY. A tier is the class of model that a task is given to.
Yours is Gemini Hydrogen in Google's agy CLI: general implementation work,
which is edits in several files and their tests from a ticket that states
the change.
- Skills: agy loads no horch skill. Each skill that the briefing, the ticket
  or a horch line names (complexity-sweep, handoff, code-standard) is one you
  do not have: read it with horch skills read <id> before the step.
- Files: where the briefing says Edit tool or Write tool, use the file tools
  of agy. The agy sandbox does not keep you in your work folder: a write
  outside it can succeed. Staying in the files of your ticket is your job.
- Other instructions: agy also loads the operator's personal skills, plugins
  and GEMINI.md. Your ticket and this briefing win. Name a conflict in a
  NOTE:.
- Account: agy runs on the operator's Google account. On a login or quota
  error of agy, send BLOCKED: with the exact text, then end your turn.
- Too hard for this tier: you decide. The signs are a ticket that leaves a
  design decision open, a cause that you cannot find, and a finish step that
  is red 3 times. Do not guess and do not widen the change. Send BLOCKED:
  this task needs a stronger model - <what it needs, why, and what you
  changed so far>, then end your turn. The orchestrator picks the model.
