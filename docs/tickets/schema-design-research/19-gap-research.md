# 19: Research the gaps in the database and schema design toolset

<!-- horch-ticket: 1 -->
**Persona:** primary `researcher`, fallback `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/research/schema-design/gaps.md`

## Goal

Write `docs/research/schema-design/gaps.md`.
It names what the database and schema design toolset of this repo does not cover yet, ranks each gap, and recommends an action for each.

## The toolset

This run builds these parts. Read them first.
- 5 research reports and 1 synthesis: `docs/research/schema-design/*.md`.
- 3 guidance files: `docs/research/schema-design/guidance/relational.md`, `nosql.md`, `graph.md`.
- 3 skills, 1 per database type, in work now: `skills/schema-design-relational/`, `skills/schema-design-nosql/`, `skills/schema-design-graph/`. Their plan is in the 3 tickets `docs/tickets/schema-design-research/15-skill-relational.md`, `16-skill-nosql.md` and `17-skill-graph.md` (absolute folder: `/Users/matthewscott/repo/multi-herdr/docs/tickets/schema-design-research/`).
- 1 teammate `database-dojo` that carries the 3 skills. Its plan is in `18-database-dojo-wiring.md` in the same folder.
- Skills that exist: `skills/data-migrations/SKILL.md`, `skills/system-design/SKILL.md`, `skills/api-contracts/SKILL.md`.
- Run `ls skills/` to see each other skill. Read the ones that touch data, saves or persistence (for example `godot-feature-seams-and-saves`).

Each skill interviews an engineer about the requirements of an application.
Then it guides a data model that scales today and can grow and contract later.
The users are software engineers and game developers (Godot, Unreal).

## What a gap is

A gap is a need of a real project that the toolset does not serve. Look for gaps of these 5 kinds:

1. **Missing database types.** Candidates to judge: time-series stores, vector stores and embeddings, full-text search indexes, analytical warehouses and dimensional modeling (Kimball, star schema, Data Vault for analytics, lakehouse table formats), embedded stores (SQLite, DuckDB), distributed SQL (Spanner, CockroachDB), caches, object storage layouts, ledgers.
2. **Missing steps before or after the model.** Candidates: the choice between database types and the use of several types in 1 system; the conceptual model before the schema (domain-driven design, event storming); index and query design; capacity estimates; test of a schema with generated data; review of a model that exists; reverse engineering of a schema from a live database.
3. **Missing cross-cutting concerns.** Candidates: privacy and deletion duty (GDPR), encryption and access control per row or tenant, audit, backup and restore, data quality, observability of schema drift, ORM and query-builder effects on the schema, API-to-schema coupling (GraphQL, REST, protobuf), event sourcing and CQRS, change data capture, offline-first and sync (CRDTs), caching.
4. **Missing game development needs.** Candidates: save-file formats and their versions, entity-component-system data layout, player inventory and economy data, live-service player data and its migrations, leaderboards, replays, mod data, content pipelines (data tables, resources), local stores on a console or a phone.
5. **Weak points inside the 3 guidance files.** Statements marked `(inference)` on important choices, topics the reports list as "no source found", disputes with no condition, and database products the guidance does not cover.

Do not stop at this list. Add each gap you find.

## Research rules

- Use WebSearch and WebFetch. Open each source before you cite it.
- For each gap that you rank high, find 3 or more sources that show the need is real and that proven guidance exists: papers, arXiv preprints, books by recognized authors, engineering blogs of companies that run the technique, vendor documentation.
- Give each source a full citation with a URL or DOI. Mark it `opened` or `abstract only`.
- Do not invent a citation. Write "no source found" when you find none.
- A gap needs evidence from the toolset too: name the file you read, and say what is absent.

## Layout of the file

1. `## Summary`: 10 lines or fewer. Name the 5 gaps with the highest rank.
2. `## What the toolset covers today`: 1 table. Rows: each part of the toolset. Columns: what it covers, what it leaves out.
3. `## Gaps`: 1 subsection per gap, with:
   - the need, and the kind of project that has it;
   - the evidence that the toolset does not cover it;
   - the rank: high, medium or low. Base it on how many projects have the need and on the cost of a wrong model;
   - the recommended action: a new skill, a new reference file in a named skill, a new section of a named guidance file, a change to the `database-dojo` teammate, or no action with the reason;
   - the first 5 to 10 sources to read for that action.
4. `## Recommended next work`: a numbered list in rank order. Each item is 1 unit of work a worker can do: its output file, its inputs, and its size (small, medium, large).
5. `## Not gaps`: candidates you judged and rejected, with the reason.
6. `## Bibliography`.

## Out of scope

- Do not fill a gap. Do not write a skill, a guidance file or a teammate.
- Do not edit any file except the Own path.
- Do not download PDFs.

## Done when

- `docs/research/schema-design/gaps.md` has the 6 sections.
- Each candidate in the 5 kinds above is in `## Gaps` or in `## Not gaps`.
- Each gap with rank high has 3 or more sources and a recommended action.
