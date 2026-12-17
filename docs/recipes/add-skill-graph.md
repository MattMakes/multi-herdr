# Recipe: add or update the graph of a skill or a teammate

## When

- You added or changed a bundled skill, and it needs its `graph/logic.yaml`.
- You added or changed a teammate that names skills, and it needs its
  `skill_links`.
- `horch skills graph check` or `horch skills graph gaps` reports a problem.

## Before you start

- [GLOSSARY.md](../../GLOSSARY.md): skill graph, link, logic graph, step map.
- [ADR 0205](../adr/0205-a-skill-keeps-its-logic-graph-in-graph-and-a-teammate-keeps-its-link-conditions-in-front-matter.md):
  why `graph/` is outside the verbatim rule, the size budget and the content
  digest.
- Never edit the `SKILL.md` body of a skill to fit its graph. The graph
  describes the skill as it is.

In the steps, `<id>` is the skill id and `<name>` is the teammate name.

## Steps: the logic graph of a skill

1. Build the binary: `cargo build --workspace --bins`.
2. Get the digest of the skill without `graph/`:
   `./target/debug/horch skills show <id> --json`. Copy the value of
   `content_digest`, with its `sha256:` prefix.
3. Create `skills/<id>/graph/logic.yaml`. Its keys are, in this order:
   - `schema_version: 1`, `skill: <id>`, `source_digest:` (the value of step 2)
     and `kind:` (`procedure`, `workflow` or `reference`).
   - `category:` (required): 1 of `godot`, `unreal`, `blender`, `apple`,
     `video`, `ddd`, `rust`, `backend`, `web`, `design`, `art`,
     `game-design`, `audio`, `product`, `fleet`, `general`. An unknown value
     fails `horch skills graph check`. A missing value fails it for a
     bundled skill. A skill that is not bundled reads as `general` and gets
     1 warning.
   - `intent`: 1 or 2 sentences, including the branches that the 1,024-byte
     description leaves out.
   - `triggers`: at least 1. Each has `phrase`, `when`, `depth` (0 for the
     description, 1 or more for a section or a reference file) and `source`
     (`file`, and `section` for a deeper trigger). Add 1 trigger for each
     branch that is 3 or 4 links deep.
   - `skill_links`: typed edges to other skills: `depends_on`, `specializes`,
     `composes_with`, `similar_to` or `conflicts_with`. Each has `type`,
     `target`, optional `class` and `when`, and `reason`. `depends_on` and
     `conflicts_with` gate; the others inform.
     Only a link that sets `class: gating` explicitly, and is not
     `conflicts_with`, adds its target to the bundle of each teammate that
     holds the skill ([ADR 0224](../adr/0224-skill-bundles-close-over-explicit-gating-edges.md)).
     A workflow (`wf-*`) links to its phase skills only with
     `class: informational`; the check fails a gating one.
   - For `procedure` and `workflow`: `scenes`. Each scene has `id`, `type`
     (`PREPARE`, `ACQUIRE`, `REASON`, `ACT`, `VERIFY`, `RECOVER` or
     `FINALIZE`), `goal`, `entry_conditions`, `exit_conditions` and `steps`.
     Each step has a kebab-case `id` that is unique in the skill, `when`,
     `do`, `check`, `needs` (step ids), `optional`, `report_skip_reason` and
     `source`. A step that some requests skip is `optional`, or no required
     step lists it in `needs`.
   - For `reference`: `topics`, and `scenes` when the skill has steps. Each
     topic has `id`, `title`, `triggers`, `summary` and `source`. The step map
     prints both.
   - `findings`: what you found wrong. Each has `code`, `severity` and
     `detail`. Record a finding. Do not fix the skill text. The codes and the
     severity rule are in [Finding codes](#finding-codes).
4. Point each `source` at a file of the skill and a heading that exists in it.
   `source.file` never names `graph/`. `section` is 1 heading or a list of
   headings, for example `section: [Setup, Gotchas]`. Cite every section that
   the part covers.
5. Check: `./target/debug/horch skills graph check --skill <id>`. It prints
   the file and the line of each problem. Exit code 1 means a problem. It
   also prints 2 warnings on stderr, with exit code 0:
   - A `section` of a markdown file that matches no heading. The compare
     ignores case, extra spaces, `` ` ``, `*` and `:`. Sections of other
     files are not checked.
   - A required step that needs a conditional step that is not `optional`.
     The rule finds only a `when` that holds 1 of these whole words: `if`,
     `only`, `unless`, `except`, `whenever`, `optionally`.

## Finding codes

Use the 1 code that fits. Use `other` only when no other code fits.

- `missing_verify`: a step changes something and no step checks the result.
  Example: the skill builds the app and never runs the tests.
- `missing_finalize`: the skill ends with no step that reports, cleans up or
  hands over. Example: a capture skill leaves its temp folder and names no
  output path.
- `untriggered_step`: the text has a step that no `when`, trigger or other
  step leads to. Example: line 82 says to run `raster-sizes.json`, and no
  step names it.
- `dead_skill_ref`: the text names a skill that is not in the catalog.
  Example: `bot-balance-loop` where the skill is `godot-bot-balance-loop`. A
  teammate name is not a `dead_skill_ref`: asking for a teammate is correct.
- `dead_command_ref`: the text names a command, script or path that the
  skill does not ship. Example: `run_in_blender.py` of the upstream
  repository.
- `near_duplicate`: another skill has the same purpose and neither says when
  to use the other. Example: `blender-baking` and `blender-texture-baking`.
- `unannounced_branch`: a branch of the skill that no description cue and no
  `logic.yaml` trigger reaches. Example: `app-intents` covers Focus Filters,
  and nothing routes to it. A branch that SKILL.md links and a trigger
  reaches is not a finding.
- `conflict`: 2 statements, or a statement and a shipped file, disagree.
  Example: a reference says Godot 4.3 or later and SKILL.md says 4.7.
- `other`: a true defect that no code above names. Example: a duplicate
  `## 7. Checklist` heading.

Severity: `medium` when a worker who follows the text gets a wrong result,
else `low`. Example: a script name that does not exist is `medium`, and a
duplicate heading is `low`. `high` is for the gap rows that the report
computes itself (`unlinked_skill`, `unknown_skill`), not for a finding.

## Steps: the skill_links of a teammate

1. Open `teammates/<name>.md`. Add `skill_links:` to the front matter, 1 key
   for each skill that the teammate activates (`skills`, `available_skills`,
   `phase`, `skills_when`) or that its persona body or base briefing names.
2. Give each entry `class` (`gating` or `informational`) and a non-empty
   `when` list. A predicate is `always` or 1 of `{file_glob: ...}`,
   `{ticket_keyword: ...}`, `{phase: ...}` and `{event: ...}`.
3. A skill that front matter does not activate needs `body_source`:
   `persona_body`, or the name of a base such as `fleet-worker`. A teammate on
   a harness that loads no skills (`antigravity`) needs it on every entry.
4. Do not move a name from `skills`, `available_skills` or `skills_when` into
   `skill_links`. `skill_links` changes no launch.
5. Check: `./target/debug/horch skills graph check --teammate <name>`, then
   `./target/debug/horch teammates --check`.

## Steps: test a new trigger with search, before you commit

A skill is findable when a worker's search returns it for its own depth-0
triggers. A teammate is findable when the orchestrator's search returns it
as eligible for its `brief_description`.

1. Search with each depth-0 trigger phrase alone:
   `./target/debug/horch skills search "<trigger phrase>"`. The skill must be
   in the top 3 skills. If another skill wins, read its reason line, then
   make your trigger more specific or add a phrase that only your skill holds.
2. Search as a linked teammate:
   `./target/debug/horch skills search "<trigger phrase>" --persona <name>`.
   The reason of your skill starts with `link <type>`: the strongest link
   type of the teammate to it, or `none`.
3. Search as the orchestrator:
   `./target/debug/horch teammates search "<trigger phrase>"`. At least 1
   eligible teammate that is offered and not generic must have a strong or
   weak link to the skill. A `blocks` link does not count.
4. Run the check that the gate runs:
   `./target/debug/horch skills graph check --skill <id>`, or
   `--teammate <name>`. It prints each query, the rank it got and pass or
   fail. A built-in item that is not findable exits 1.
5. If a word of your trigger has a common other form in the skills, such as
   `sfx` and `sound effect`, add a synonym group to
   `crates/horch-core/src/skill_graph/synonyms.yaml` and run step 4 again.

## Verification

- `./target/debug/horch skills graph check --require-all` checks every skill
  and every teammate. A stale digest is a warning on stderr and exit 0.
- `./target/debug/horch skills graph gaps` lists the gaps. Your skill and your
  teammate must not appear as `unlinked_skill` or `missing_graph`.
- `./target/debug/horch teammates --check` fails on a bundled skill that no
  teammate links.
- `cargo test -p horch-core --test all skill_graph::`
- Type `/validate-skill <id>` for a skill, or `/validate-teammate <name>` for
  a teammate. Each runs these checks and the searches, and ends with a short
  report of what to fix.

## Files this recipe touches

| file | change | required or optional |
|---|---|---|
| `skills/<id>/graph/logic.yaml` | the logic graph | required for a skill |
| `teammates/<name>.md` | `skill_links` | required for a teammate that names a skill |
| `crates/horch-core/src/skill_graph/synonyms.yaml` | a synonym group | optional |

## Gotchas

- Edit `SKILL.md`, `references/` or `scripts/` later, and the digest changes.
  The graph is then stale: copy the new `content_digest` into `source_digest`
  after you re-read the graph.
- Edit `graph/logic.yaml` alone, and the digest does not change.
- A verbatim skill keeps `"verbatim": true` and adds no `graph/` file to
  `copied_files` in `skills/copied.json`.
- A `needs` cycle, a duplicate step id and an unknown key fail the check.
