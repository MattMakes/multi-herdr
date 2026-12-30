# The horch handbook

This handbook is for an engineer who is new to this repository. After it you
can find where each concern lives, run and read the gate, and make the common
changes with a step-by-step recipe.

The top-level [README](../README.md) is the user guide: how to install horch
and run a fleet. This handbook is the contributor guide.

## Start here

Read these 4 pages in order:

1. [architecture.md](architecture.md): the `horch` binary, the crates, the
   `horch-core` modules, where state lives, and the rules the tests enforce.
2. [command-flow.md](command-flow.md): every command as a diagram, and which
   commands need herdr, a fleet or model money.
3. [testing-and-gates.md](testing-and-gates.md): the gate (never under
   `git rebase -x`), the gate slots, oracles, goldens, `HORCH_BLESS`, fakes and
   the e2e gotchas.
4. [fleet-workflow.md](fleet-workflow.md): how the orchestrator runs units
   of work with plans, worktrees, the merge protocol and the task ledger.

## Recipes

Each recipe names every file to change and the check for each step.

| recipe | for |
|---|---|
| [add-harness.md](recipes/add-harness.md) | a new agent CLI that workers can run |
| [add-skill.md](recipes/add-skill.md) | a new bundled skill |
| [add-teammate.md](recipes/add-teammate.md) | a new persona in `teammates/` |
| [add-command.md](recipes/add-command.md) | a new `horch` command |
| [add-workflow.md](recipes/add-workflow.md) | a new workflow in `workflows/` |
| [add-skill-graph.md](recipes/add-skill-graph.md) | the graph of a skill or the `skill_links` of a teammate |
| [video-pipeline.md](recipes/video-pipeline.md) | the video recipe of the orchestrator |

## Reference pages

- [skills-and-teams.md](skills-and-teams.md): bundled skill kinds and
  `skills/copied.json`, the roster fields (`available_skills`, `operator_skills`,
  `offer_when`, `requires`), `horch doctor`, the Unreal, Swift and design
  teams, `horch agent-list` and the Antigravity harness.
- [phase-skills.md](phase-skills.md): the phase catalogs, how each harness
  sees skills, and context measurements.
- [runtime-skill-checks.md](runtime-skill-checks.md): native skill discovery
  checked against the installed harnesses, with no model request.
- [ledger-schema-change.md](ledger-schema-change.md): install a horch that
  changes the ledger schema while 2 fleets run, and go back 1 schema.

## Specs

[`specs/`](specs/) holds the specs that a check or an `AGENTS.md` still reads.
Read these first:

- [`specs/architecture.md`](specs/architecture.md): the module
  boundaries and the `arc_*` rules.
- [`specs/telemetry.md`](specs/telemetry.md): telemetry, usage
  limits and routing.
- [`specs/telemetry-ui.md`](specs/telemetry-ui.md): the telemetry web
  page, its HTTP API, the invocation log, the quota history and the manual
  overrides.

## Decisions

- [`adr/README.md`](adr/README.md): the architecture decision records, by
  subsystem. A decision that the code cannot state by itself is recorded
  there, because code here carries no comments
  ([ADR 0004](adr/0004-no-comments-in-code.md)). The `/delete-comment` skill
  removes old comments and moves what they knew into an ADR or an issue.

## One rule above all

Never use `ANTHROPIC_API_KEY`. Every `claude` run uses the operator's
claude.ai login. When you run `claude` yourself, use
`env -u ANTHROPIC_API_KEY claude ...`.
