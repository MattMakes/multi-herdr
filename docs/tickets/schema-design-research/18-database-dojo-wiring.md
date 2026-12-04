# 18: Register the 3 schema-design skills and add the database-dojo teammate

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `rust-developer` · **Parallel:** no
**Kind:** feature
**Review:** none
**Check:** `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate && HORCH_TEAMMATES_DIR=teammates cargo run --quiet --bin horch -- teammates --check`
**Own:** `teammates/`, `skills/copied.json`, `skills/README.md`, `skills/orchestrate/`, `skills/system-design/SKILL.md`, `skills/data-migrations/SKILL.md`, `crates/horch-core/src/skills.rs`, `crates/horch-core/tests/`, `docs/skills-and-teams.md`, `CHANGELOG.md`
**Do not touch:** `skills/schema-design-relational/`, `skills/schema-design-nosql/`, `skills/schema-design-graph/`, `docs/research/`

## Goal

The 3 skills `schema-design-relational`, `schema-design-nosql` and `schema-design-graph` are in the horch skill catalog.
A new teammate `database-dojo` carries them.
The teammates that design, plan or research software and games can load them.

## Context

Tasks 15, 16 and 17 wrote the 3 skill folders under `skills/`. They are on the run branch.
The skills are own text. Their research is in `docs/research/schema-design/`.
Each skill interviews an engineer about requirements, then guides a data model that scales today and can change later.

## Steps

1. Find how a bundled skill is registered. Run `grep -rn "data-migrations" crates skills docs teammates --include='*.rs' --include='*.md' --include='*.json'`. Read each hit. Read `skills/README.md` and `teammates/README.md`.
2. Add 1 entry per skill to `skills/copied.json`: own text, `"copied_files": []`. Keep the file sorted by name.
3. Register the 3 skills in `crates/horch-core/src/skills.rs` the way `data-migrations` is registered. Do not add them to a phase catalog. A teammate names them.
4. Update the tests in `crates/horch-core/tests/` that count or list the bundled skills (start with `skills_catalog.rs`).
5. Add the 3 skills to `skills/README.md` and `docs/skills-and-teams.md`, in the same form as the other own-text skills. Say that their sources are in `docs/research/schema-design/`.
6. Make the teammate. Run `just teammate-new database-dojo`, or copy the frontmatter of `teammates/staff-engineer.md`. Set:
   - `name: database-dojo`
   - `brief_description: Data model design. Asks for the requirements, then designs a relational, NoSQL or graph schema that scales and can change.`
   - `agent: claude`, `model: opus`, `effort: high`, `phase: plan`, `fallbacks: [codex-sol]`
   - `skills: [schema-design-relational, schema-design-nosql, schema-design-graph]`
   - `available_skills: [data-migrations, system-design, api-contracts]`
   - `inherit_plugins: false`, `disallowed_tools: [Agent]`, `disabled_skills: [herdr-orchestrator, herdr-worker]`
7. Write the body of `teammates/database-dojo.md`. It says:
   - You design data models. You do not write application code.
   - First decide the database type. Read the fit check of each of the 3 skills. One application can need more than 1 type; then write 1 model per type and the border between them.
   - Then follow the skill of the chosen type from its step 1 to its last step.
   - Software has no rules. Give options with the benefit and the cost of each, recommend 1, and record the rejected options.
   - Answer each interview question from the ticket, the brief, the spec and the code first. Send the open questions to the orchestrator in 1 `QUESTION:` message. The orchestrator asks the operator. Record each question with no answer as an assumption.
   - Write the data model record to the path the ticket names, or to `ai_docs/plans/<slug>/data-model.md`. Reply with the file path.
8. Add the 3 skill ids to `available_skills:` of these teammates. Do not add them to `skills:` (the limit is 3). Keep each list valid under `horch teammates --check`:
   - `staff-engineer`, `opus-architect`, `opus-domain`, `backend-developer`
   - `researcher`, `product-lead`, `spec-writer`
   - `godot-tech-lead`, `godot-systems-programmer`, `ue-tech-lead`
   If a teammate cannot take the field (for example, its harness has no skill support), leave it and name it in your DONE message.
9. Add `database-dojo` to `teammates/README.md`: 1 short section with what it does and when the orchestrator spawns it.
10. In `skills/orchestrate/SKILL.md` (or the reference file where it lists which teammate to choose), add 1 entry: spawn `database-dojo` before a task that makes or reshapes a data model, a schema, a save format or a persistence layer. This applies to software and to games. Keep the file within its size budget.
11. In `skills/system-design/SKILL.md` and `skills/data-migrations/SKILL.md`, add 1 line that names the 3 skills for the design of a new data model. Keep each file at or under 12288 bytes.
12. Update the launch oracles under `crates/horch-core/tests/oracles/launch/` for each teammate you changed. Add an oracle for `database-dojo` if each teammate has one. Use the method the tests document to regenerate them.
13. Add 1 line to `CHANGELOG.md` under the unreleased heading, in the style of the lines there.
14. Run the Check command. Fix each failure at its cause.

## Out of scope

- Do not edit the 3 skill folders. If the gate fails on a skill's content (size, a forbidden file, a broken link), send `BLOCKED:` to the orchestrator with the test name and the file.
- Do not add the skills to a phase catalog.
- Do not change a teammate's model, effort or tools, except in the new file.
- Do not release. Do not bump the version.

## Done when

- The Check command passes.
- `cargo run --quiet --bin horch -- skills show schema-design-relational` prints the skill. The same holds for `schema-design-nosql` and `schema-design-graph`.
- `cargo run --quiet --bin horch -- teammates` lists `database-dojo`.
- The DONE message lists each teammate that got the skills, and each one that did not, with the reason.
