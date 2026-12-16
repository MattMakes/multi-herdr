# Recipe: add a teammate

## When

You want the orchestrator to be able to spawn a new persona: a markdown file
in `teammates/` with launch settings in its frontmatter and the prompt in its
body.

## Role-split test

Add a new teammate only when all 3 are true. Otherwise sharpen the persona
of the closest existing teammate, and stop here.

1. The work needs a different launch: another model, effort, tool set,
   permission mode or phase.
2. No existing persona can hold the new rules without contradicting the
   rules it already has.
3. The orchestrator can tell from 1 `brief_description` line when to pick
   the new teammate over the closest one.

Each new teammate costs the orchestrator 1 roster line on every run, so a
rule that fits an existing persona goes there.

## Before you start

- `teammates/README.md`, sections "Rules" and "Adding a specialist".
- `teammates/_template.md`: every field, with a comment that says what it
  does per harness.

In the steps, `<name>` is the teammate id, for example `design-critic`.

## Steps

1. Scaffold the file: `just teammate-new <name>` (it sets
   `HORCH_TEAMMATES_DIR` to the repo's `teammates/`), or
   `horch teammates --new <name> --dir teammates`. It copies
   `teammates/_template.md` to `teammates/<name>.md` and sets `name:`.
   Check: the file exists and `name:` equals the file name.
2. Edit the frontmatter. Write `brief_description` first: 1 line, at most
   120 characters, "when would I reach for this?". It is the only field the
   orchestrator reads. Set `agent`, `model`, `effort`, `phase`, `skills`,
   `permission_mode` and tools. Drop `generic:` for a specialist. A
   specialist sets `categories:` to 1 or 2 different values (the words of
   `teammates/_template.md`). A `generic: true` teammate writes no
   `categories:`. `horch teammates --check` fails on either mistake, and on a
   category other than `general` that no specialist holds. Do not use
   `fable` or `gpt-6-astra`: only the orchestrator and the 2 code-defined
   creative seats may use them, and adding a file cannot grant a seat.
   Optional skill fields (see [Skill fields](#skill-fields)):
   `available_skills` and `operator_skills`.
   A spawnable `agent: claude` teammate needs `disallowed_tools: [Agent]`.
   Do not put a colon followed by a space inside `brief_description`; it
   breaks the YAML.
   A domain teammate (Unreal, Swift) sets `offer_when` to name globs, for
   example `offer_when: ["*.uproject"]`. The orchestrator is then offered it
   only when the project has a matching file or directory at the top level
   or 1 level down. `horch spawn <name>` still works in any project. If it
   needs Xcode, also set `requires: [xcode]` so `horch doctor` checks
   `xcodebuild`. If it needs Blender, set `requires: [blender]` so
   `horch doctor` checks `blender` on PATH or `BLENDER_PATH`. If it needs
   Godot, set `requires: [godot]` so `horch doctor` checks `GODOT_PATH`,
   then `godot` on PATH, then `/Applications/Godot.app` (macOS), and
   requires Godot 4.3 or later. Leave `requires` out for a general teammate.
   Check: `horch teammates` prints an "offered when the project has" line
   under it.
3. Write the body: the persona only. Do not restate the `horch tell` /
   `horch note` / `horch done` protocol; `teammates/_base/fleet-worker.md`
   owns it. Include 1 line that starts `Not responsible for:` and names the
   work this teammate hands off, and the teammate that takes it. Check: the
   body has that line.
4. Do not register it in Rust. `crates/horch-core/build.rs` globs
   `teammates/`. Check: `cargo build --workspace --bins` and then
   `./target/debug/horch teammates --check` exits 0, and
   `./target/debug/horch teammates --matrix` shows a row for `<name>`.
5. Tell the tests about it. All 3 are needed or the gate fails. Do not
   create oracle files for it: the oracle tests cover only the 33 A0
   teammates that have oracle files, and
   `arc_01_baseline_oracles_present` counts exactly 33 launch oracles.
   - In `crates/horch-core/src/roster/validation.rs`, test
     `builtin_phase_defaults_are_portable_and_disabling_conflicts`: add
     `<name>` to the arm of its phase, unless its phase is `implementation`
     (the default arm). A teammate with no `phase` goes in the `None` arm.
   - In the same file, test
     `roster_check_demands_the_subagent_deny_on_every_claude_fleet_pane`:
     raise the count by 1 for a spawnable `agent: claude` teammate.
   - In `crates/horch-e2e/tests/fleet18_brief_worktree.rs`, test
     `g58_claude_workers_share_read_only_preapprovals`: raise the count by 1
     for an `agent: claude` teammate whose `base` is `fleet-worker` or
     `report-worker`. Its `allowed_tools` must equal those of `sonnet`.
   Check: `cargo test -p horch-core --test baseline_oracles`,
   `cargo test -p horch-core --test all skills_catalog::`,
   `cargo test -p horch-core roster::`,
   `cargo test -p horch-e2e --test all fleet18_brief_worktree::`.
6. Add the teammate to the team tables in `teammates/README.md` and, for a
   commonly used role, to the teammate table in `README.md`. If the
   orchestrator needs to know when to use it beyond the `brief_description`,
   add a paragraph to `skills/orchestrate/SKILL.md` (D07 added section 9,
   "Design work"). Check: read them once.
7. Run the gate: `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate`.

## Files this recipe touches

| file | change | required or optional |
|---|---|---|
| `teammates/<name>.md` | the teammate | required |
| `crates/horch-core/src/roster/validation.rs` | phase-defaults arm; Claude fleet-pane count | required when not implementation phase; required for a spawnable Claude teammate |
| `crates/horch-e2e/tests/fleet18_brief_worktree.rs` | Claude worker count in `g58_claude_workers_share_read_only_preapprovals` | required for a Claude `fleet-worker` or `report-worker` teammate |
| `teammates/README.md` | team table | required |
| `README.md` | teammate table | optional |
| `skills/orchestrate/SKILL.md` | when to pick it | optional |

## Tests and oracles

- No oracle file is added for a new teammate. The oracle loops skip names in
  `SKIP_NEW_TEAMMATES` that have no oracle file.
- Changing an EXISTING teammate (A0 roster) changes its oracles:
  `crates/horch-core/tests/oracles/launch/<name>.json` and
  `crates/horch-core/tests/oracles/skills/<name>-*.txt`. Change them only
  when your plan says so, bless 1 test at a time (`oracle_launch_matches`,
  `oracle_skills_match`), and report the diff (see
  [testing-and-gates.md](../testing-and-gates.md#horch_bless)).
- Editing `skills/orchestrate/SKILL.md` changes `skill_file_bytes` in
  `crates/horch/tests/oracles/skills/skills-json.txt`.

## Verification

Type `/validate-teammate <name>` in an operator session. It runs the horch
checks and searches for the teammate and ends with a short report of what to
fix (`.claude/skills/validate-teammate/SKILL.md`).

## Skill fields

A teammate gets skills from 4 fields. The page
[skills-and-teams.md](../skills-and-teams.md) explains the fields, the offer
gate and the domain teams. Each field has a different cost in
the worker's briefing.

| field | what the worker gets | briefing cost |
|---|---|---|
| `phase` | the phase's bundled skills | names only |
| `skills` | named bundled or marketplace skills, expected | name and description |
| `available_skills` | named bundled or marketplace skills, offered | name only, under "Also available" |
| `operator_skills` | skills from a directory on the operator's machine, expected | name and description |

- Use `available_skills` for a related skill that the persona uses
  sometimes. Each name is materialized. The harness still lists every
  materialized skill's description in its own skill list, so keep the list
  short. A name in both `skills` and `available_skills` fails `--check`.
- Use `operator_skills` for a skill that cannot ship in this repo, for
  example Apple's Xcode skills. Xcode 27 or later exports them with
  `xcrun agent skills export --output-dir ~/.agents/skills` (add
  `--replace-existing` to refresh them after an Xcode update):

  ```yaml
  operator_skills:
    dir: ~/.agents/skills
    names: [swiftui-whats-new-27, test-modernizer]
  ```

  - `~/` expands against the launch's home (`$HOME` of the launch context).
  - Each name must be `<dir>/<name>/SKILL.md` with a matching `name:`.
  - The launch copies each directory into the skill bundle and checks the
    copy's tree digest. The plan records the version as
    `operator+<digest12>`. Every harness that exposes skills sees them.
    On Claude they appear as `horch:<name>`, like bundled skills.
  - A skill that changed between spawn and launch fails the launch: "the
    skills changed since <id> was spawned ... Spawn the worker again".
  - A host that lacks the skill is normal: each host exports its own copy.
    When `dir` or `<dir>/<name>/` does not exist, `--check` prints a
    `warning:` line and passes. The launch skips the skill, and the
    briefing says "Skipped: operator skill <name> is not installed on this
    host ...", so the worker can tell the orchestrator.
  - `--check` fails on a name that is named twice, a name that a bundled
    or marketplace skill already has, a `dir` that exists but cannot be
    read, and a `<dir>/<name>/` without a readable, valid SKILL.md. The
    name rules apply on every host, also where the skill is missing.
  - `--check` refuses a subagent skill: `device-interaction`, or a SKILL.md
    that contains "SUBAGENT skill" or "Agent tool". Fleet panes start no
    subagents.
  - The ledger record (`horch spawn`) lists the operator skills that the
    launch copied, with their `operator+<digest12>` version.
- A fallback launch keeps all 4 fields of the original teammate.

### `skill_links`

`skill_links` is a 5th field. It changes no launch: it states, for the skill
graph, when this teammate uses each skill that it names. Each key is a skill
id. Each entry has `class` (`gating` or `informational`), a non-empty `when`
list, an optional `note`, and `body_source` (`persona_body` or a base name such
as `fleet-worker`) for a skill that only the prose names. A teammate on a
harness with no skill exposure needs `body_source` on every entry.

- `horch teammates --check` fails on a key that is not a catalog skill, on an
  empty `when`, and on a skill with no `body_source` that front matter does not
  activate. It also fails when a bundled skill has no link from any built-in
  teammate. A skill with only weak links (`available_skills` or a
  `body_source` entry) passes and appears in the gap report.
- Steps and examples: [add-skill-graph.md](add-skill-graph.md).

## Gotchas

- A teammate on a harness with no skill exposure (`antigravity`) must have no
  `phase` and no `skills`; the spawn refuses it otherwise.
- `trains_on_input: true` is required on a teammate whose provider trains on
  what it is sent. It adds a warning block to the worker's briefing.
- The `orchestrate` and `skill-creator` skills and `remote_control: true` are
  for the orchestrator only; `horch teammates --check` refuses them on any
  other teammate.

## Worked example

`git show --stat 841f434` (D07) added 6 design personas: 6 teammate files,
`SKIP_NEW_TEAMMATES` in 2 test files, the phase arms in
`roster/validation.rs`, the README team table and section 9 of
`skills/orchestrate/SKILL.md`. It also attached skills to 2 existing
teammates (`designer`, `frontend-developer`), which re-blessed their oracles
on purpose.
