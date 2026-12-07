# Specification: Persona and Skill Graph (`persona-skill-graph`)

## Problem Statement

The horch fleet ships 122 built-in teammates and 261 bundled skills. Today, the relationships between teammates and skills live across many separate places: teammate front matter fields (`skills`, `available_skills`, `phase`, `skills_when`, `disabled_skills`, `operator_skills`, `plugin_skills`), persona body prose, base-prompt prose, and an untyped word matcher that scans skill markdown. No single inspectable model shows how teammates and skills connect, when a skill should activate, or how a skill's internal steps fit together.

This implicit wiring causes four concrete problems for the operator, the orchestrator, and workers:

1. **Silent coverage and wiring gaps.** Two bundled skills (`audio-review` and `complexity-sweep`) have 0 front matter links to any teammate, and 88 skills connect to only 1 teammate. No check verifies that every skill is linked to at least 1 teammate, that skill names cited in prose exist, or that two instructions reaching the same worker do not conflict.
2. **Skills fail to load when needed.** Measured across fleet runs, a ticket-named `LOAD FIRST` skill loaded 87 of 87 times, whereas a persona's expected skills loaded at 26% (14% excluding `comment-pruning`) and offered ("Also available") skills loaded at 4%. A worker only sees each skill's 1,024-byte description, which frequently omits conditions and workflows buried 3 or 4 links deep in reference files or sub-branches.
3. **No structured step guide or visibility below the skill level.** When a worker does load a long procedural skill, it must keep every rule, branch, and verification step in context across long turns and context compaction. Telemetry records only skill-level loads (and misses `horch skills read` entirely), so the operator cannot tell whether a skill was loaded via CLI or whether required steps inside a loaded skill were completed or skipped.
4. **No visual or searchable map.** Neither the operator nor a worker or orchestrator can inspect per-teammate or per-skill connections, trigger conditions, measured load rates, or ranked structural gaps in one place without manually grepping hundreds of markdown files.

## Solution

Make the structure of the fleet's teammates, skills, and intra-skill procedures explicit as a compiled-in **skill graph** stored right beside the teammates and skills it describes, so any edit to a teammate or skill keeps its graph in view.

- **Co-located graph data beside teammates and skills.** Store each teammate's link conditions inline in its teammate front matter (on 1 new property, `skill_links`, keeping all existing `skills_when` values valid and unchanged), and store each skill's **logic graph** in a fixed `graph/` subfolder inside that skill directory. Treat `graph/` as horch's own structured metadata so the 66 `verbatim: true` imported skills keep their verbatim status, `graph/` stays outside skill size budgets, and staleness compares against the skill's content digest excluding `graph/` — while `graph/` ships inside every materialized skill bundle.
- **Typed links with checkable activation conditions.** Build teammate-to-skill links from the resolved skill activation plan plus `skills_when`, persona body references, and base-prompt references. Annotate each link with checkable `when` predicates and classify links as either execution-gating or informational. Pair them with typed skill-to-skill links (`depends_on`, `specializes`, `composes_with`, `similar_to`, `conflicts_with`).
- **Structured logic graphs and ranked gap reporting.** Model every skill — procedural, workflow, and knowledge-reference — with entry triggers (covering deep branches), typed scenes (`PREPARE`, `ACQUIRE`, `REASON`, `ACT`, `VERIFY`, `RECOVER`, `FINALIZE`), ordered steps with stable IDs and `when <event>, do <action>, then check <evidence>` clauses (or topic nodes for reference skills), and structured audit findings. Compile all findings, weak-coverage skills, and stale-digest warnings into 1 deterministic, ranked **gap report** without altering any `SKILL.md` body text in this run.
- **Coverage enforcement and gentle staleness warnings.** Fail the roster check (`horch teammates --check`) whenever a bundled skill has 0 teammate links, and give `audio-review` and `complexity-sweep` teammate links in this run. Allow skills with only weak links to pass while listing them in the gap report. Warn without failing the verification gate when a skill's content digest changes without updating its logic graph.
- **Deterministic graph search.** Add `horch skills search` to rank matching skills and teammates from a task description using trigger phrases, specificity weighting, synonym links, and graph traversal — with clear match reasons and zero embedding models or network calls, while preserving stable node IDs so the parallel `fleet-memory` run can attach embeddings later.
- **Right-sized delivery and step tracking.** At `horch ledger claim`, surface ticket-matched skills as `LOAD FIRST` and print a strictly size-capped **trigger list** for the claiming persona (with an explicit elision count and search command when truncated). On `horch skills read`, print the skill's **step map** with step IDs and record 1 skill load in telemetry. Let workers record completed or skipped step IDs via 1 task ledger command (`horch ledger step`), while keeping `horch ledger finish` non-blocking until skip rates are measured.
- **Interactive Skill Graph view in Observatory.** Add a new Skill Graph view to the local telemetry web page showing per-teammate and per-skill subgraphs, link conditions, measured load rates, step maps with measured step report rates, and the filterable ranked gap report.

## User Stories

### Graph Data and Authoring

1. As an operator, I want each skill's logic graph to live in a fixed `graph/` subfolder inside that skill's folder, so that anyone editing a skill immediately sees its logic graph beside the skill text.
2. As an operator, I want each teammate's skill-link conditions to live inline in that teammate's YAML front matter, so that anyone editing a teammate immediately sees and updates its link conditions in the same file.
3. As an operator, I want all existing `skills_when` entries across the 23 teammates that use them to remain 100% valid and unchanged in runtime behavior, so that adding link conditions never breaks existing project-file activation rules.
4. As an operator, I want the `graph/` subfolder treated as horch's own metadata excluded from the `verbatim: true` file check and the skill directory size budget, so that the 66 verbatim imported skills keep their unchanged-copy status without altering `copied_files` or tripping size budgets.
5. As an operator, I want each logic graph to record the SHA-256 content digest of its skill excluding `graph/`, so that editing `graph/` alone never marks the logic graph stale while editing `SKILL.md`, references, or scripts does.
6. As a worker, I want each skill's `graph/` folder shipped inside my materialized skill bundle and reachable via `horch skills read`, so that I can inspect the step map directly from the bundle or CLI.
7. As a skill author, I want procedural and workflow skills to model ordered scenes (`PREPARE`, `ACQUIRE`, `REASON`, `ACT`, `VERIFY`, `RECOVER`, `FINALIZE`) with step IDs and `when / do / check` clauses, so that every deterministic action and verification check is explicit.
8. As a skill author, I want knowledge-reference skills with no step-by-step workflow to use topic nodes with trigger cues instead of artificial steps, so that reference skills fit the schema naturally without awkward boilerplate.
9. As a skill author, I want each step or topic in a logic graph to record its exact source file and section heading inside the skill folder, so that workers and reviewers can jump straight to the backing prose.
10. As a skill author, I want each logic graph to capture entry triggers for branches 3 or 4 links deep inside reference files, so that personas can discover deep capabilities that do not fit inside the 1,024-byte skill description.
11. As a skill author, I want skill-to-skill relationships typed as `depends_on`, `specializes`, `composes_with`, `similar_to`, and `conflicts_with`, so that prerequisites, variants, synergistic pairs, near-duplicates, and incompatibilities are machine-readable.
12. As an operator, I want links that gate execution separated from links that only inform, so that prerequisites and required skills drive task delivery while informational cross-references do not clutter worker execution.
13. As an operator, I want all skill-graph data compiled into the `horch` binary alongside built-in teammates and bundled skills (with runtime directory overrides for local checkouts and tests), so that an installed `horch` binary works without a repository checkout.

### Validation, Coverage, and Staleness

14. As a contributor, I want a validator command (`horch skills graph check`) that refuses any logic graph or teammate link-condition entry with an unknown schema field, missing step ID, unknown skill name, unknown teammate name, `needs` dependency cycle, or dead source file reference, reporting the exact file and line number, so that I can fix graph errors quickly.
15. As a contributor, I want the validator to verify that every teammate's front matter link conditions agree with the resolved skill activation plan, `skills_when` rules, and declared body or base references, so that teammate graph metadata cannot drift from the actual roster.
16. As an operator, I want a repository test asserting that every bundled skill has a valid `graph/` folder and every built-in teammate has valid front matter link conditions, so that newly added teammates or skills never ship without graph entries.
17. As an operator, I want `horch teammates --check` to fail when any bundled skill has 0 links of any kind to any built-in teammate, so that orphaned skills cannot accumulate silently.
18. As an operator, I want a skill whose only links are weak (`may_use` or body references) to pass `horch teammates --check` and appear in the gap report, so that the check catches total orphans without forcing rushed edits to teammate expected lists.
19. As an operator, I want `audio-review` and `complexity-sweep` linked to teammates in this run, so that the repository immediately passes the coverage check with 0 orphaned skills.
20. As a contributor, I want a skill whose content digest differs from its logic graph's recorded digest to emit a warning and a stale marker in the gap report while exiting 0, so that routine skill edits are not blocked by the verification gate while staleness stays visible.

### Analysis Fan-Out and Gap Report

21. As an operator, I want all bundled skills (including imported copies) analyzed into logic graphs and findings without editing any `SKILL.md` body, so that I receive a complete audit before approving any prose changes.
22. As an operator, I want the validator and 6 worked examples of different skill shapes reviewed before fanning out analysis across all ~261 skills and ~122 teammates, so that schema defects are caught before spawning hundreds of workers.
23. As an orchestrator, I want each Stage 2 skill analysis task to own only its skill's `graph/` folder and each Stage 2 teammate task to own only the link-conditions front matter property of its teammate file, with the validator as each task's check, so that hundreds of analysis tasks can run in parallel across all available pools without file conflicts.
24. As an operator, I want each skill analysis to record structured findings for missing `VERIFY` or `FINALIZE` scenes, steps without triggers, dead references to skills or `horch` commands, near-duplicate skills, and deep branches omitted from the skill description, so that concrete quality gaps are surfaced systematically.
25. As an operator, I want a single combined, deterministically ranked gap report combining coverage gaps, stale or missing graphs, analysis findings, and low measured usage, so that I can prioritize follow-up fixes by impact.

### Graph Search

26. As an operator, I want to run `horch skills search "<task text>"` and receive ranked skills and teammates, each with the reason it matched, so that I can find the right skills and personas for an idea or ticket without reading 261 skill descriptions.
27. As an orchestrator, I want `horch skills search` to accept `--persona <name>` and `--project <dir>` flags and emit machine-readable `--json`, so that ticket writing and planning can match skills to both the project files and the assigned persona.
28. As a worker, I want `horch skills search` to rank skills using trigger phrases (including deep branches), specificity weighting (penalizing generic words shared across many skills), synonym links, and prerequisite/composition graph links, so that specific deep skills outrank broad generic ones.
29. As a worker, I want `horch skills search` to run locally and deterministically without an embedding model, API key, or network call, so that search is fast and works inside offline or sandboxed panes.
30. As an operator, I want the skill graph's node identifiers and text summaries structured so that the parallel `fleet-memory` run can attach vector embeddings externally without changing the skill-graph schema or coupling the skill graph to memory.

### Claim-Time and Load-Time Delivery

31. As a worker, I want `horch ledger claim` to list ticket-matched skills under `LOAD FIRST`, so that high-confidence skills for my task reach my session before my first edit.
32. As a worker, I want `horch ledger claim` to include a compact, size-capped trigger list ("when this, load that", deep branches included) for my persona's linked skills, so that I know when to load supporting skills without bloating my prompt.
33. As a worker on a persona with many linked skills, I want the trigger list to stay strictly under its line and byte cap and print an elision notice naming how many triggers were omitted and the `horch skills search` command to reach them, so that my claim output stays short and I never miss omitted entries silently.
34. As a worker, I want `horch skills read <id>` to print the skill's step map (scenes, step IDs, `when / do / check` summaries, `needs`, and how to report steps) alongside `SKILL.md`, so that I have an explicit execution manifest whenever I load a skill.
35. As a worker reading a reference skill, I want `horch skills read <id>` to print the skill's topic map with topic IDs and section locations, so that I can locate the exact section I need immediately.
36. As a tool or worker that needs unmodified file bytes, I want `horch skills read <id> <file>` and `horch skills read <id> --files` to stay clean and `horch skills read <id> --raw` to emit raw `SKILL.md` bytes, so that scripts and exact-content callers are never broken by the appended step map.
37. As a worker running on any harness (including harnesses without native skill exposure such as Antigravity, or Codex workers reading skills via CLI), I want every `horch skills read` call recorded as 1 skill load in telemetry, so that actual skill usage is measured accurately across the whole fleet.

### Step Reporting

38. As a worker, I want to report each completed (or intentionally skipped/blocked, with a reason) step ID with 1 simple command (`horch ledger step <skill> <step-id>`), so that my procedural progress lives outside my context window in the task ledger and survives context compaction.
39. As a Codex worker running inside a sandboxed pane, I want `horch ledger step` and `horch skills search` allowed in the worker execpolicy and documented in the worker base briefing, so that I can search skills and report steps without hitting a sandbox denial.
40. As a worker, I want `horch ledger finish` to succeed even if some step IDs of a loaded skill were not reported, so that imperfect or newly authored step maps never block legitimate work from landing in this run.
41. As an operator, I want `horch ledger show <task>` (and `--json`) to display recorded step reports for the task, so that I can inspect which steps ran during an attempt.

### Telemetry Integration and Observatory Web View

42. As an operator, I want `horch cost` to compute expected skills from the execution's resolved skill list (rather than only static teammate front matter), so that phase, `skills_when`, overlay, and ticket skills are reflected accurately alongside `horch skills read` loads.
43. As an operator, I want a new Skill Graph view on the Observatory telemetry web page shipped inside the `horch` binary, so that I can explore the graph visually in my browser without installing external tools or running a build step.
44. As an operator, I want a Teammate view inside Skill Graph that draws 1 teammate's linked skills with link types, gating vs informational classes, `when` conditions, and measured load rates, so that I can see which links work and which links go unused.
45. As an operator, I want a Skill view inside Skill Graph that draws 1 skill's incoming teammates, typed skill-to-skill neighbors, and internal logic graph (scenes, steps, `when / do / check`, `needs` edges, and measured step report rates), so that I can audit how a skill activates and where steps get skipped.
46. As an operator, I want clicking a skill node in the Teammate view to pivot directly to that skill's view (and clicking a teammate node in the Skill view to pivot to that teammate), so that I can traverse the fleet graph interactively.
47. As an operator, I want a Gaps view inside Skill Graph listing all ranked coverage, staleness, analysis, and usage gaps with filters by severity, gap kind, teammate, and skill, so that I can triage gaps directly from Observatory.
48. As an operator, I want the Skill Graph view to render cleanly even when telemetry has 0 recorded sessions (showing static graph structure with clear "no data" rate indicators), so that the view is useful immediately on a fresh machine.
49. As an operator, I want the Skill Graph view to honor Observatory's dark and light themes, URL-encoded view state, time-range filter (for measured rates), and `127.0.0.1` loopback security rules, so that it behaves consistently with the rest of the web page.

### Isolation, Shipping, and Documentation

50. As an operator, I want the skill graph to operate with zero dependency on the `fleet-memory` run, ship in its own single PR, and produce identical results whether memory is enabled or disabled in a fleet session, so that the two runs stay cleanly decoupled.
51. As a contributor, I want updated architecture documentation, glossary entries, ADRs, skill/teammate rules, a recipe for adding or updating a skill graph, and a changelog entry, so that future contributors can maintain the graph without guesswork.

## Test Seams

The design uses **1 new pure domain seam** and **5 existing high-level seams**. No separate daemon, store, or HTTP server is introduced.

1. **Skill graph domain seam (new, core domain seam)** — the pure `skill_graph` module API in `horch-core` (load logic graphs from `SkillCatalog` or an on-disk skills directory and link conditions from `Roster`, validate against `Roster` and `SkillCatalog`, detect stale content digests, build the ranked gap report, query subgraphs, render step maps and capped trigger lists, and run deterministic search).
   - *Why new:* No existing module owns logic graphs, teammate link conditions, or graph ranking. Concentrating all graph parsing, validation, ranking, and rendering behind 1 pure domain API keeps unit and integration tests fast, deterministic, and independent of CLI process spawns, git, or panes.
   - *Covers:* Schema validation with file and line numbers, missing step IDs, unknown skills/teammates, `needs` cycles, dead `source.file` references, stale content-digest warnings (and non-staleness when only `graph/` changes), weak-only vs 0-link classification, gap report ranking, specificity-weighted search ranking, trigger-list capping and elision, and repository-wide completeness (every bundled skill has a valid `graph/` folder and every built-in teammate has valid front matter link conditions).
2. **Roster and catalog check seam (existing)** — `Roster::check` / `horch teammates --check` and the bundled skill catalog test suite in `horch-core`.
   - *Covers:* Coverage enforcement (0-link skill fails; weak-only skill passes and appears in the gap report), coverage of `audio-review` and `complexity-sweep`, `verbatim: true` and size-budget exemptions for `graph/`, content digest excluding `graph/`, `Teammate` field/template/merge alignment for `skill_links`, and Codex execpolicy alignment with the `fleet-worker` base briefing.
3. **Skills CLI seam (existing)** — real-binary `horch skills` integration tests (extending existing `horch skills read` and `horch skills` test suites).
   - *Covers:* `horch skills graph check` (exit 1 on invalid graph or invalid teammate link conditions, exit 0 + stderr warning on stale content digest), `horch skills graph gaps` (text and JSON), `horch skills search` (fixed task-text oracle returning expected skills in top 3 with reasons), and `horch skills read` (appends step map with step IDs on `SKILL.md` read, keeps named-file reads unchanged, includes `graph/logic.yaml` in `--files`, supports `--raw`, and records 1 skill load to the telemetry directory).
4. **Task ledger seam (existing)** — `horch-core` task ledger store/operation tests and `horch ledger` CLI tests.
   - *Covers:* Forward schema migration from v11 to v12 (`skill_steps` table), `horch ledger claim` rendering ticket-matched `LOAD FIRST` skills and a trigger list that stays strictly under the size cap even for teammates with many skills, `horch ledger step` recording `(task, skill, step_id, status, recorded_at)` in SQLite, `horch ledger show` surfacing recorded steps, and `horch ledger finish` passing with unreported steps.
5. **Telemetry query and HTTP server seam (existing)** — pure `horch-core` telemetry query tests, in-process telemetry HTTP server tests, and `horch-e2e` telemetry UI API tests.
   - *Covers:* Tailing `skill-loads-*.jsonl` alongside transcript skill loads, joining graph structure with measured link load rates and step report rates, `GET /api/skill-graph/*` responses (200 payloads, 404 for unknown teammate/skill, 400 for invalid query params), and existing loopback `Host` security checks.
6. **Observatory Web UI seam (existing)** — `node --test` UI module tests for pure rendering/state logic, the embedded-asset registration test, and `ui-prop-tester` browser property tests against a live local telemetry server.
   - *Covers:* Teammate view, Skill view (links, scenes, steps, report rates), Gaps view (filters, stale/missing badges, click-through navigation), empty-telemetry rendering, dark/light theme parity, URL state round-trips, and property invariants under seeded random interactions.

## Implementation Decisions

### 1. Co-Located Graph Data, Skill `graph/` Rules, and Teammate Front Matter

- **Skill logic graphs live in a fixed `graph/` subfolder inside every skill.** Each bundled skill stores its logic graph at the fixed relative path `graph/logic.yaml` inside its own skill directory. Because the `horch-core` build script already globs every file under the bundled skills directory, `graph/logic.yaml` is compiled into the binary and materialized into every worker's launch bundle automatically, with no separate build glob.
- **Teammate link conditions live in 1 new front matter property: `skill_links`.** Keep `skills_when` completely unchanged (preserving all 23 existing teammates' project-file-glob activation behavior and validation rules). Add 1 new optional inline YAML map property `skill_links` on `Teammate`, keyed by skill ID, with `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`.
  - *Why a new property instead of extending `skills_when`:* `skills_when` actively mutates `teammate.skills` at spawn time based on project-file globs and forbids overlap with `skills` or `disabled_skills`. Graph link conditions must annotate links already coming from `skills`, `phase`, `available_skills`, `skills_when`, `disabled_skills`, and prose-only `body_ref` loads (including on `SkillExposure::None` harnesses such as `audio-reviewer` on Antigravity) without altering spawn-time skill promotion. A dedicated `skill_links` property keeps both concerns clean, readable inline, and 100% backward-compatible.
  - Adding `skill_links` to `Teammate` updates the 3 compiler-enforced tables (`every_field` and the JSON round-trip test in the teammate model module, and the owner table of `merge` in the routing decision module) plus the teammate template so all existing roster template tests stay green.
  - `skill_links` is permitted on `SkillExposure::None` harnesses when entries declare `body_source` (for skills read via `horch skills read` in the persona body), while existing harness restrictions on `skills`, `available_skills`, and `phase` remain unchanged.
- **Verbatim and size-budget rules for `graph/`.**
  - The `graph/` subfolder is horch's own structured metadata, never upstream copied text.
  - Exclude paths starting with `graph/` from the verbatim file check (`skills_verbatim_lists_every_file`) so all 66 `verbatim: true` skills remain `verbatim: true` without adding `graph/logic.yaml` to `copied_files` in `copied.json`.
  - Exclude paths starting with `graph/` from skill directory byte totals in the size-budget checks (`skills_bundled_size_budget`, `skills_budget_exempt_only_over_budget`, and Godot wave skill size checks).
  - Prose mention scanning (`outside_bundle`) already scans `.md` files only, so YAML files under `graph/` do not pollute prose mention counts.
- **Dual digests (full bundle digest vs content digest excluding `graph/`).**
  - Keep the full-tree `digest` on `CatalogEntry` (over all files in the skill directory including `graph/`) so materialized skill bundles and caches refresh automatically whenever `graph/logic.yaml` changes.
  - Add a second `content_digest` on `CatalogEntry` (computed at build time in the build script and on-disk for non-bundled skills using the exact same sorted path + SHA-256 + executable-bit algorithm, but skipping any path under `graph/`).
  - Logic-graph staleness compares `source_digest` inside `graph/logic.yaml` strictly against `content_digest`. Editing `graph/logic.yaml` alone leaves `content_digest` unchanged and never triggers a stale warning; editing `SKILL.md`, `references/`, or `scripts/` changes `content_digest` and marks the logic graph `stale`.
- **Bundle shipping and runtime overrides.**
  - Because `graph/logic.yaml` is part of the bundled skill files, `MaterializedSkills` ships it in every worker's launch bundle so both workers and `horch skills read` can reach the step map directly.
  - On-disk directory overrides for teammates (already supported via `HORCH_TEAMMATES_DIR`) and an optional skills-directory override for the validator (`horch skills graph check --skills-dir <dir>`) let local edits and Stage 2 workers validate on disk without rebuilding the binary. All environment reads stay inside the runtime bootstrap layer (`arc_05_no_ambient_env_in_core`).
- **Serialization format.** Use YAML parsed via `serde_yaml`, which is already an allowed direct dependency of `horch-core`. Add zero new crate dependencies. Deserialize every schema struct with `deny_unknown_fields` so misspelled or deprecated keys fail validation immediately.

### 2. Core `skill_graph` Module in `horch-core`

Add 1 new `pub mod skill_graph` in `horch-core` (with a matching row in the architecture doc). It owns:

- **Schema and loader:** Loads logic graphs from `SkillCatalog` (bundled or on-disk `graph/logic.yaml`) and teammate link conditions from `Roster` (`Teammate.skill_links`). Preserves source file names and 1-based line numbers for diagnostics.
- **Logic graph schema (`graph/logic.yaml` inside each skill):**
  - `schema_version`: integer, currently `1`.
  - `skill`: typed skill identifier matching the containing skill folder name and bundled catalog entry.
  - `source_digest`: lowercase hex SHA-256 matching the skill's `content_digest` (all skill files excluding `graph/`) when the logic graph was authored.
  - `kind`: enum `procedure`, `workflow`, or `reference`.
  - `intent`: concise 1–2 sentence summary of what the skill accomplishes, including deep branches omitted from the 1,024-byte `SKILL.md` description.
  - `triggers`: non-empty list of entry triggers. Each trigger carries `phrase` (cue text), `when` (short checkable predicate or event), `depth` (0 for top-level `SKILL.md` description, 1 or higher for deeper sections or reference files), and `source` (`file` relative to the skill directory, plus `section` heading).
  - `skill_links`: list of typed directed edges to other catalog skills. Each edge carries `type` (`depends_on`, `specializes`, `composes_with`, `similar_to`, `conflicts_with`), `target` (catalog skill ID), `class` (`gating` or `informational`; `depends_on` and `conflicts_with` default to `gating`, others to `informational`), optional `when` predicates, and `reason`.
  - `scenes`: required and non-empty for `procedure` and `workflow` skills (optional for `reference` skills). Each scene carries `id` (unique within the skill), `type` (`PREPARE`, `ACQUIRE`, `REASON`, `ACT`, `VERIFY`, `RECOVER`, `FINALIZE`), `goal`, `entry_conditions` (list of short predicates), `exit_conditions` (list of short predicates), and `steps`.
  - `steps`: non-empty list inside each scene. Each step carries `id` (unique across the entire skill, lowercase kebab-case), `when` (exact triggering event), `do` (deterministic action), `check` (verifiable evidence: command, file, exit code, or output), `needs` (list of prerequisite step IDs in the same skill), `optional` (boolean, default `false`), `report_skip_reason` (boolean, default `false`, recommended `true` for verification and close-out steps), and `source` (`file` + `section`).
  - `topics`: required and non-empty for `reference` skills when `scenes` is empty. Each topic carries `id` (unique across the skill), `title`, `triggers` (list of cue phrases), `summary`, and `source` (`file` + `section`).
  - `findings`: list of structured audit findings from analysis. Each finding carries `code` (`missing_verify`, `missing_finalize`, `untriggered_step`, `dead_skill_ref`, `dead_command_ref`, `near_duplicate`, `unannounced_branch`, `conflict`, `other`), `severity` (`high`, `medium`, `low`), `detail`, and optional `target` (step ID, file path, command name, or other skill ID).
- **Teammate `skill_links` front matter schema (inline YAML map on each teammate):**
  - Maps `<skill-id>` to a structured link specification with:
    - `class`: `gating` or `informational` (default `gating` for `expects` / `in_phase` / `conditional` / `blocks`, `informational` for `may_use` / `body_ref`).
    - `when`: non-empty list of short, checkable predicates (`file_glob`, `ticket_keyword`, `phase`, `event`, or `always`).
    - `body_source`: optional string (`persona_body` or base template name such as `fleet-worker`), required whenever the skill is not activated by front matter (`skills`, `available_skills`, `phase`, `skills_when`, `disabled_skills`) so prose-only loads are explicit and validated.
    - `note`: optional short finding or rationale string.
- **Graph assembly from `plan_activation`:**
  - Derive the static teammate-to-skill edge type directly from `plan_activation` output (`Explicit` -> `expects`, `Deterministic` -> `in_phase`, `Offered` -> `may_use`), plus `skills_when` rules (`conditional`, inheriting their file globs as `file_glob` predicates alongside any additional `when` predicates in `skill_links`), plus `disabled_skills` `horch:<id>` entries (`blocks`), plus `body_ref` links declared in `skill_links` with `body_source`.
  - Strong links are `expects`, `in_phase`, and matched `conditional` links. Weak links are `may_use` and `body_ref` links. `blocks` links do not count toward coverage.
  - Link class separation is preserved everywhere: only `gating` links participate in prerequisite expansion and required-next reasoning; `informational` links aid discovery and visualization without gating execution.
- **Memory decoupling and embedding readiness:**
  - Every node exposes a stable canonical ID (`teammate:<name>`, `skill:<id>`, `skill:<id>#<step-or-topic-id>`) and structured text fields (`intent`, `triggers`, `when`).
  - The skill graph never reads memory stores, never depends on `fleet-memory`, and behaves identically whether a fleet session enables memory or not. `fleet-memory` can index these stable node IDs externally in its own module.

### 3. Validation, Coverage Check, and Stale-Digest Handling

- **Validator contract:**
  - Validates syntax, strict schema (`deny_unknown_fields`), typed identifiers, cross-references (every `skill` and `skill_links.target` exists in the catalog; every key in a teammate's `skill_links` exists in the catalog), step/topic ID uniqueness, `needs` target existence and DAG acyclicity (reporting the exact cycle), `source.file` existence in the skill's bundled file list (forbidding path traversal and references into `graph/` itself), and agreement between each teammate's `skill_links` and its resolved `plan_activation` + `skills_when` + `disabled_skills` + `body_ref` links (flagging both phantom keys without `body_source` and activated skills missing `when` conditions).
  - Every validation error includes the file path and 1-based line number (using `serde_yaml` error locations for parse failures and line-indexed YAML key lookup for semantic failures, accounting for the front matter offset in teammate markdown files).
  - Typed error variants map cleanly to exit codes through the existing CLI exit layer (no error-string matching, honoring `arc_22_no_error_string_matching`).
- **Stale and missing logic graph behavior (warn-only):**
  - Compare each logic graph's `source_digest` against the catalog's `content_digest` (excluding `graph/`).
  - A mismatch marks the skill `stale`; an absent `graph/logic.yaml` marks it `missing` in runtime modes (the repository completeness test still requires every bundled skill to have a valid `graph/logic.yaml` and every built-in teammate to have valid `skill_links`).
  - Stale digests emit warnings to stderr and entries in the gap report and Observatory UI, and exit 0. They never fail `horch skills graph check` or `just gate`.
- **Roster coverage check:**
  - Extend `Roster::check` (which backs `horch teammates --check` and `just teammates-check`) to check bundled skill coverage across the built-in roster using the assembled graph (including `expects`, `in_phase`, `may_use`, `conditional`, and `body_ref` links; excluding `blocks`), and to validate each teammate's `skill_links` entries against the catalog.
  - Any bundled skill with 0 teammate links produces a roster check problem (failing exit code 1).
  - A skill with only weak links (`may_use` or `body_ref`) produces no failure in `Roster::check` and is reported in the gap report under `weak_only_coverage`.
- **Resolving the 2 current orphans:**
  - Add `audio-review` to `sound-engineer`'s `available_skills` front matter (and record `audio-reviewer`'s `body_ref` entries for `audio-review` and `hark` in `audio-reviewer`'s `skill_links` front matter, respecting `SkillExposure::None` on Antigravity).
  - Add `complexity-sweep` to `sonnet-sweep`'s `available_skills` front matter (and record `_base` `fleet-worker` references in `skill_links` where applicable).

### 4. Ranked Gap Report

- Computed deterministically by a pure function in `skill_graph` over the validated graph, catalog content digests, and optional telemetry summary.
- Gap categories:
  1. `unlinked_skill` (0 teammate links, severity `high`).
  2. `stale_graph` or `missing_graph` (content-digest mismatch or missing `graph/logic.yaml`, severity `medium`).
  3. `weak_only_coverage` (only `may_use` or `body_ref` links, severity `low` or `medium` when paired with high usage).
  4. `single_teammate` (informational concentration flag, severity `low`).
  5. Logic graph and teammate analysis findings (`dead_skill_ref`, `dead_command_ref`, `conflict`, `missing_verify`, `missing_finalize`, `untriggered_step`, `near_duplicate`, `unannounced_branch`, overloaded expected skill lists above 3 skills), retaining their declared severities.
  6. Runtime usage gaps (when telemetry data is supplied): expected skills with measured load rates below threshold, and procedural steps with low report rates across loaded tasks.
- Deterministic sort order: severity (`high` > `medium` > `low`), then impact weight (affected teammate count + recent invocation count when present), then category, then skill/teammate ID.

### 5. Deterministic Graph Search (`horch skills search`)

- Add `horch skills search <query> [--persona <name>] [--project <dir>] [--limit <n>] [--json]`, `horch skills graph check [--skills-dir <path>] [--teammates-dir <path>] [--json]`, and `horch skills graph gaps [--json]` under the `horch skills` CLI command group.
- Ranking algorithm (pure function in `skill_graph`, zero network, zero embedding model):
  1. Normalize and tokenize `<query>` (ASCII lowercase, split on non-alphanumeric boundaries while keeping hyphenated identifiers intact, drop common English stop words).
  2. Match tokens and phrases against: skill IDs, logic-graph `triggers` (both depth 0 and deep branches, boosting exact phrase matches), step `when` clauses, topic triggers, `intent`, `description`, and teammate `skill_links` `when` predicates (plus `file_glob` matches when `--project` is supplied).
  3. Weight each matched cue by inverse skill frequency (`1 / matching_skill_count`) so narrow domain cues strongly outrank broad words such as "review" or "test".
  4. Run bounded Personalized PageRank / 2-hop graph propagation (damping factor `0.5`, seeded by lexical scores and, when `--persona` is provided, the persona's outgoing links weighted by `expects` > `in_phase` > `may_use`). Traverse `depends_on` in reverse-aware direction so required prerequisites surface alongside downstream skills, propagate through `specializes`, `composes_with`, and `similar_to` synonym links, and apply a penalty along `conflicts_with`.
  5. Rank matching teammates by aggregating scores of their linked skills (weighted by link strength and matching `when` predicates).
  6. Output top skills (default limit 10) and top teammates (default limit 5), each paired with a concise human-readable `reason` naming the matched trigger, deep branch, or graph link (and structured score components in `--json`).

### 6. Delivery at Claim Time and Load Time

- **Claim-time delivery (`horch ledger claim`):**
  - **Ticket-matched `LOAD FIRST` skills:** Run graph search against the claimed task's title and ticket snapshot (with the claiming worker's persona and project directory). Start from any explicit ticket `**Skills:**` entries, then append high-confidence graph-search matches up to a maximum of 3 `LOAD FIRST` skills total. Print them on the existing `LOAD FIRST` line.
  - **Capped persona trigger list:** Collect trigger entries for the claiming worker's persona across its linked skills (including deep branches). Deduplicate by `(skill, trigger)` and sort deterministically by link class (`gating` first), link strength (`expects` > `in_phase` > `conditional` > `may_use` > `body_ref`), and specificity. Render compact single-line cues (`when <condition> -> horch skills read <skill>`) under a hard cap of **12 lines and 1,600 bytes**. If any triggers are omitted, append 1 explicit elision line stating how many triggers were omitted and the exact command (`horch skills search "<topic>" --persona <persona>`) to reach the rest.
  - Leave the rest of the skill graph outside the claim prompt.
- **Load-time delivery (`horch skills read`):**
  - When reading the default `SKILL.md` without `--raw`: append a clearly delimited step map block (`--- STEP MAP (<id>) ---`) rendered from the skill's `graph/logic.yaml`. For `procedure` and `workflow` skills, list each scene type/name and each step's `id`, `when`, `do`, `check`, and `needs`, followed by the 1-line reporting instruction (`horch ledger step <id> <step-id>`). For `reference` skills, list the topic IDs, triggers, and `file#section` pointers.
  - When reading a named secondary file (`horch skills read <id> <file>`, including `graph/logic.yaml`), listing files (`--files`), or passing `--raw`: print the exact raw bytes/file list without an appended step map.
  - If the skill's logic graph content digest is stale, emit 1 warning line to `stderr` (never mixing warnings into `stdout`).
- **Recording `horch skills read` loads:**
  - On every successful `horch skills read <id>` (except `--files`), append 1 JSON line to a monthly skill-load log (`skill-loads-YYYY-MM.jsonl`) inside the telemetry state directory using durable `O_APPEND` file I/O via `fsx` (400-day retention, matching the invocation log).
  - Record fields: `ts` (from `clock`), `skill`, `file` (default `SKILL.md`), `source` (`skills_read`), and optional context fields from `RuntimeContext` when running inside a worker pane (`worker_id`, `role`, `persona`, `task_id`, `run`, `project`, `workspace`).
  - Recording fails soft: if the telemetry directory cannot be written, `horch skills read` still prints the skill and exits 0.

### 7. Task Ledger Step Reports and Codex Execpolicy

- **Task ledger schema migration (ADR 0092):**
  - Bump the task ledger schema version forward by 1 (from 11 to 12) in a new migration step, leaving all prior migrations untouched.
  - Add table `skill_steps` with columns: `id` (primary key), `task_id` (foreign key to `tasks`), `attempt` (integer), `worker_id` (nullable text), `persona` (nullable text), `skill_id` (text), `step_id` (text), `status` (text constrained by a model enum via `sql_words`, honoring ADR 0093: `done`, `skipped`, `blocked`), `note` (nullable text), and `recorded_at` (ISO-8601 UTC timestamp from `clock`).
  - Add indexes on `(task_id, skill_id, step_id)` and `(skill_id, step_id)` for fast per-task lookup and telemetry aggregation.
- **CLI command `horch ledger step`:**
  - Signature: `horch ledger step <skill> <step-id> [--status done|skipped|blocked] [--note <text>] [--json]`. Default status is `done`.
  - Runs in a `BEGIN IMMEDIATE` transaction (ADR 0091). Resolves the calling worker's active task and attempt (same identity resolution as `horch ledger progress`).
  - Validates `<skill>` against the catalog (stripping an optional `horch:` prefix). When a logic graph exists for `<skill>`, validates that `<step-id>` is a known step or topic ID in that logic graph; rejects unknown IDs with a typed error listing valid IDs.
  - Inserts the `skill_steps` row and appends a matching task-ledger progress/step event so the watchdog recognizes worker liveness.
  - Re-reporting the same `(task_id, attempt, skill_id, step_id)` is allowed and appends or updates cleanly so a step that moved from `blocked` to `done` reflects its latest state in queries.
- **No finish-step enforcement:**
  - `horch ledger finish` does not fail or block when steps of a loaded skill have no `skill_steps` row.
  - `horch ledger show <task>` includes recorded step reports in both text and JSON output.
- **Codex execpolicy and worker base briefing:**
  - Add allow rules for `"horch", "ledger", "step"` and `"horch", "skills", "search"` to the Codex worker execpolicy base file, and document both commands in the `fleet-worker` base briefing so Codex sandboxed workers can invoke them directly and the roster's `unused_rules` check stays green.

### 8. Telemetry Aggregation and Observatory Skill Graph View

- **Collector and usage integration:**
  - Extend the telemetry collector tick to tail the monthly skill-load logs (`skill-loads-YYYY-MM.jsonl`) in the telemetry state directory incrementally (by stamp/offset, honoring ADR 0106) and merge CLI loads with existing transcript-parsed `SkillLoad` records into the telemetry query state.
  - Update `horch cost` expected-skills resolution to read the execution record's resolved `skills` list when present (falling back to static teammate fields for legacy records), and include `skill-loads-*.jsonl` entries in `skills_used`.
  - Read `skill_steps` rows from the task ledger (read-only) inside the telemetry query layer to compute per-step report rates (`done`, `skipped`, `blocked`, and `unreported` against tasks that loaded that skill).
  - Keep all query logic pure and completely free of routing imports (`arc_23_telemetry_never_routes`).
- **HTTP API endpoints (on the existing `127.0.0.1` `tiny_http` server):**
  - `GET /api/skill-graph/summary` — optional `from`/`to` time range; returns graph counts (teammates, skills, links, strong/weak counts, stale/missing counts, gap counts by severity), plus summary lists of teammates and skills for pickers.
  - `GET /api/skill-graph/teammate/<name>` — optional `from`/`to` time range; returns 1 teammate's resolved outgoing links (edge type, strength, gating/informational class, `when` predicates, measured load count, eligible session count, load rate), linked skill summaries, and teammate findings. Returns 404 for unknown teammates.
  - `GET /api/skill-graph/skill/<id>` — optional `from`/`to` time range; returns 1 skill's intent, kind, digest status (`fresh`, `stale`, `missing`), entry triggers (with depth and source), incoming teammate links (with measured load rates), incoming and outgoing typed skill-to-skill links, full scenes and steps (with `when`/`do`/`check`, `needs`, source, and measured step report rates) or reference topics, and findings. Returns 404 for unknown skills.
  - `GET /api/skill-graph/gaps` — optional `from`/`to`, `severity`, `kind`, `teammate`, `skill` filters; returns the ranked gap report entries.
  - All endpoints inherit the server's existing `Host` header validation and loopback-only binding.
- **Observatory Web UI (Skill Graph view):**
  - Register a new `Skill Graph` view in the Observatory navigation bar, implemented as plain ES modules and CSS under the existing UI folder with zero build step and zero third-party JS libraries, embedded via `include_bytes!` and registered in the UI asset table.
  - Three sub-modes persisted in URL query state (`view=skill-graph`, `mode=teammate|skill|gaps`, `teammate=<name>`, `skill=<id>`):
    - **Teammate mode:** Searchable teammate picker, summary metrics, layered own-SVG graph of the teammate centered with its linked skills grouped by link strength and class (color-coded for strong/weak and gating/informational, with load-rate labels on edges), and a sortable link detail table showing `when` conditions and measured load rates. Clicking any skill node or row switches to Skill mode for that skill.
    - **Skill mode:** Searchable skill picker, digest freshness badge (`fresh` / `stale` / `missing`), intent and entry triggers (highlighting deep branches), layered own-SVG graph showing incoming teammates on the left, the skill in the center, and typed skill-to-skill neighbors on the right, followed by an interactive own-SVG flowchart and detail table of the skill's scenes and steps (displaying `when / do / check`, `needs` dependencies, source file/section, and measured step report rates) or topic list for reference skills, plus the skill's findings. Clicking any teammate or neighbor skill pivots directly to it.
    - **Gaps mode:** Severity and category filter chips, search box, and ranked table of all gaps (coverage, stale/missing, analysis findings, and low usage) with one-click links to the affected skill or teammate view.
  - Honors Observatory's global dark/light theme via CSS custom properties, global time brush (applied to measured load and step report rates), and graceful empty states when 0 sessions or 0 step reports exist.

### 9. Documentation Updates

- Add the `skill_graph` module row to the architecture doc.
- Update the skill folder documentation, teammate documentation, and root agent-instructions note on skill digests to describe the `graph/` subfolder (exempt from `verbatim` and size budgets, excluded from `content_digest`, still shipped in bundles) and the teammate `skill_links` front matter property.
- Add the new domain terms to the project glossary.
- Add a contributor recipe explaining how to add or update a skill's `graph/logic.yaml` and a teammate's `skill_links` front matter, and verify them with `horch skills graph check` and `horch teammates --check`; update the add-skill and add-teammate recipes to reference it.
- Record the 2 ADRs listed in `## Further Notes` and register them in the ADR index.
- Add a concise operator-visible entry to the changelog.

## Testing Decisions

### Principles of Good Tests Here

- **External behavior only.** Assert on validation diagnostics, exit codes, CLI text/JSON outputs, SQLite state transitions, HTTP JSON payloads, and rendered DOM/SVG semantics — not private helper internals or internal graph layouts.
- **Hermetic and deterministic.** Pin time through `HORCH_NOW`, isolate state in temporary `HORCH_STATE_DIR` and `HORCH_LEDGER_DB` directories, and construct minimal fixture skill/teammate directories for negative tests (cycles, dead refs, stale digests, unlinked skills) so tests never mutate shared state or depend on host transcripts.
- **No silent weakening.** Every test runs unconditionally in the workspace suite; never use `#[ignore]`, skip assertions, or relax thresholds. Existing checks whose contract intentionally changes for `graph/` and `skill_links` (verbatim file check, skill directory size budget, `horch skills read` default output and `--files` list, teammate template field parity) are updated cleanly to reflect the new contract.

### Modules and Behaviors Tested

1. **Skill graph core module (`horch-core::skill_graph`):**
   - Rejects a logic graph with a missing step ID, duplicate step ID, unknown skill name, `needs` cycle, dead `source.file` reference, reference into `graph/`, or unknown YAML key, asserting the error reports the exact file path and line number.
   - Rejects a teammate `skill_links` entry naming an unknown skill, omitting `body_source` for a non-activated skill, or missing `when` predicates, reporting the teammate file path and line number.
   - Detects a stale `content_digest` (when `SKILL.md` or a reference file changes), produces a warning and a `stale_graph` gap entry, and returns success (no hard error); verifies that modifying only `graph/logic.yaml` does NOT mark the graph stale.
   - Classifies 0-link skills vs weak-only skills vs strong-linked skills accurately, including `plan_activation` outputs, `skills_when`, `disabled_skills` drops, and `body_ref` links.
   - Ranks a fixed benchmark set of task queries (covering top-level descriptions, deep branches 3+ links deep, generic-word ambiguity, and prerequisite propagation) so the expected skill appears in the top 3 with a non-empty reason.
   - Caps trigger lists strictly at 12 lines and 1,600 bytes for a teammate with many skills and emits the elision notice with exact omitted count.
   - Repository completeness test: loads the real compiled-in `SkillCatalog::bundled` and `Roster::builtin`, and asserts every bundled skill has a valid, fresh `graph/logic.yaml` and every built-in teammate has valid `skill_links` with 0 validation errors.
2. **Roster and catalog validation (`horch-core::roster`, `horch-core::skills`, `horch teammates --check`):**
   - `skills_verbatim_lists_every_file` passes when a `verbatim: true` skill holds `graph/logic.yaml`, and still fails if any non-`graph/` file is unlisted.
   - `skills_bundled_size_budget` and `skills_budget_exempt_only_over_budget` ignore `graph/` bytes while continuing to enforce budgets on all other files.
   - `MaterializedSkills` copies `graph/logic.yaml` into the launch bundle.
   - A synthetic bundled catalog containing a skill with 0 teammate links fails `Roster::check`.
   - A skill linked only via `available_skills` (`may_use`) passes `Roster::check` and appears in the gap report under `weak_only_coverage`.
   - Real repository check (`horch teammates --check`) passes with `audio-review` and `complexity-sweep` covered, `skills_when` behavior preserved across all 23 existing teammates, teammate template parity intact for `skill_links`, and Codex execpolicy allow rules matching the `fleet-worker` briefing.
3. **Skills CLI (`horch skills`):**
   - `horch skills graph check` exits 1 with file and line on invalid fixtures, and exits 0 with a stderr warning on stale content-digest fixtures.
   - `horch skills search` returns expected skills in top 3 with reasons on a fixed corpus of task texts (text and `--json`).
   - `horch skills read <id>` prints `SKILL.md` plus the step map with step IDs, preserves byte-for-byte output for named files (`references/...`, `graph/logic.yaml`) and `--raw`, lists `graph/logic.yaml` under `--files`, and appends 1 `skills_read` load record under `HORCH_STATE_DIR`.
4. **Task ledger (`horch-core::taskledger` and `horch ledger`):**
   - Migrates a frozen v11 SQLite task ledger cleanly to v12 (`skill_steps` table).
   - `horch ledger claim` prints ticket-matched `LOAD FIRST` skills and a trigger list within the size cap; a teammate with many skills stays strictly under the cap.
   - `horch ledger step <skill> <step-id>` persists `(task_id, attempt, skill_id, step_id, status, note, recorded_at)`, rejects unknown step IDs for skills with a logic graph, and surfaces in `horch ledger show`.
   - `horch ledger finish` passes when a claimed task has loaded skills with unreported step IDs.
5. **Telemetry queries and HTTP server (`horch-core::telemetry`, telemetry server, `horch-e2e`):**
   - Collector ingests `skill-loads-*.jsonl` and joins with task-ledger `skill_steps` to compute exact link load rates and step report rates.
   - `GET /api/skill-graph/summary`, `/api/skill-graph/teammate/<name>`, `/api/skill-graph/skill/<id>`, and `/api/skill-graph/gaps` return valid JSON with expected links, steps, rates, and gaps, return 404 on unknown names, and enforce existing `Host` checks.
6. **Observatory Web UI (`ui-tests` and `ui-prop-tester`):**
   - `node --test` tests verify Teammate mode, Skill mode, Gaps mode, filter interactions, stale badges, empty-telemetry rendering, and URL query state serialization.
   - `ui_assets_serve_every_file` verifies every new JS/CSS file is registered and served.
   - A `ui-prop-tester` browser property spec runs seeded random actions against the live local telemetry server, asserting that switching views, picking teammates and skills, pivoting via node clicks, filtering gaps, and toggling themes never produce uncaught JS errors, broken SVGs, or empty/corrupted states.

### Prior Art in the Codebase

- Skill catalog, verbatim, budget, and CLI tests: `skills_catalog` (core), `godot_wave` (budget checks), `skills_read_cli` and `skills_cli` (CLI binary integration).
- Roster validation, `Teammate` field parity, and briefing tests: `context_roster`, `golden_prompts`, `teammatescmd` unit tests, and `routing::decision` merge tests.
- Task ledger and finish tests: `w3_taskledger_core_tasks`, `w3_finish_steps`, `w5_status_words_scan`, and `ledger_cli`.
- Architecture and dependency invariants: `arch_scan`, `architecture_doc`, and `nfr`.
- Telemetry queries, HTTP server, and Observatory UI tests: `telemetry_query_events`, `telemetry_query_invocations`, `telemetry_ui_api`, `telemetry_ui_security`, `teammates.test.mjs`, and `ui-prop-tester` browser driver tests.

## Out of Scope

- **A gate that fails on a stale logic graph.** Stale or missing logic graphs emit a warning and a marker in the gap report and Observatory UI, and exit 0.
- **Embedding search (semantic search with a model).** Deferred to the parallel run `fleet-memory`; horch has no embedding model, and repository rules forbid adding a crate dependency or using an API key.
- **A static export file (HTML, Mermaid, or DOT).** The Observatory Skill Graph view is the visual representation in this run.
- **A gate that requires a strong (`expects` or `in_phase`) link for every skill.** Requiring strong links would force rushed teammate edits; weak-only skills pass the coverage check and go to the gap report.
- **Edits to bundled skill prose (`SKILL.md` bodies).** Analysis workers write logic graphs in `graph/` and findings only; imported skills stay unchanged copies, and approved prose fixes belong to a follow-up run.
- **A `horch ledger finish` gate on skill steps.** Step maps are delivered and step reports are measured first; enforcement belongs to a follow-up run once telemetry shows real skip patterns.
- **The memory store with recall, consolidation, and forgetting.** Built in the parallel run `fleet-memory` in its own workspace and PR, with no coupling to the skill graph.

## Open Questions

1. **Do these test seams match your expectations?**
   - *Options:*
     - (A) Keep the 6 seams in `## Test Seams` (1 new pure domain seam `horch-core::skill_graph` plus 5 existing seams: roster/catalog check, skills CLI, task ledger, telemetry query/HTTP server, and Observatory `node --test` + `ui-prop-tester`).
     - (B) Skip `ui-prop-tester` browser coverage and rely only on `node --test` unit tests and HTTP API tests for the Skill Graph view.
     - (C) Add full multi-pane `horch-e2e` fake-harness workflows for claim trigger lists, step reporting, and skill search in addition to the 6 seams.
   - *Recommendation:* Option A. It puts logic, ranking, validation, and capping behind 1 fast, pure core seam, reuses every existing CLI/ledger/server/catalog seam, and satisfies the brief's `ui-prop-tester` expectation without adding slow or flaky e2e tests.

2. **How should `horch ledger claim` combine explicit ticket `**Skills:**` with graph-search matches in `LOAD FIRST`?**
   - *Options:*
     - (A) Always keep every explicit ticket `**Skills:**` entry first, then append high-confidence graph-search matches up to a combined cap of 3 `LOAD FIRST` skills (adding nothing when the ticket already names 3 or when no search match clears the confidence threshold).
     - (B) Only run graph search for `LOAD FIRST` when the ticket has no explicit `**Skills:**` line.
     - (C) Print explicit ticket skills under `LOAD FIRST` and search matches under a separate advisory line.
   - *Recommendation:* Option A. Research showed `LOAD FIRST` loads at 87 of 87 whereas advisory lists load at 4–26%. Option A honors explicit ticket skills while catching missed skills on sparse tickets, and the cap of 3 prevents prompt bloat.

3. **What exact size cap should govern the claim-time trigger list?**
   - *Options:*
     - (A) At most 12 lines and 1,600 bytes (about 400 tokens), plus 1 elision line naming the omitted count and the `horch skills search` command whenever entries are cut.
     - (B) Tighter cap of 6 lines and 800 bytes.
     - (C) Byte-only cap of 4,000 bytes with no line cap.
   - *Recommendation:* Option A. Twelve compact lines are large enough to surface the key deep-branch cues for a typical specialist persona (1–4 linked skills) while staying small enough to avoid instruction-density degradation, and the elision notice keeps overflow visible and searchable.

4. **Where should `horch skills read <id>` place the step map, and should `--raw` provide exact `SKILL.md` bytes?**
   - *Options:*
     - (A) Append a delimited `--- STEP MAP (<id>) ---` block after `SKILL.md` on default `horch skills read <id>`, leave named secondary files and `--files` clean, and add `--raw` for unmodified `SKILL.md` bytes (updating existing `skl_09_read_prints_skill_md` accordingly).
     - (B) Prepend the step map before `SKILL.md`, with `--raw` for exact bytes.
     - (C) Only print the step map when a `--map` flag is passed.
   - *Recommendation:* Option A. The brief requires the step map on skill load by default (ruling out C), appending places the actionable step checklist at the end of the read output where recency is highest, and `--raw` protects scripts that need exact `SKILL.md` bytes.

5. **Which built-in teammates should hold the front matter links for the 2 currently unlinked skills (`audio-review` and `complexity-sweep`)?**
   - *Options:*
     - (A) Add `audio-review` to `sound-engineer`'s `available_skills` (alongside recording `audio-reviewer`'s `body_ref` links in `skill_links`) and add `complexity-sweep` to `sonnet-sweep`'s `available_skills` (alongside recording `_base` `fleet-worker` references).
     - (B) Add `complexity-sweep` to the `implementation` phase list (putting it in ~70 teammates) and add `audio-review` to `sound-engineer`.
     - (C) Rely solely on `body_ref` links without editing any teammate front matter.
   - *Recommendation:* Option A. `audio-reviewer` runs on Antigravity (`SkillExposure::None`), so front matter `available_skills` on `sound-engineer` and `sonnet-sweep` satisfies both harness validation rules and the settled decision to give each orphan a teammate without pushing `complexity-sweep` into every implementation worker's bundle when it is only needed after a finish-step finding.

6. **Which 6 skills should serve as the Stage 1 worked examples for operator review before the Stage 2 fan-out?**
   - *Options:*
     - (A) Six skills spanning all structural classes and edge cases: 2 `procedure` (`tdd`, `check`), 2 `workflow` (`complexity-sweep`, `audio-review`), 1 `reference` (`godot-limboai`), and 1 imported `verbatim: true` skill listed in `skills/copied.json`.
     - (B) Six core fleet procedure skills only (`execute`, `tdd`, `debug`, `check`, `handoff`, `trace`).
   - *Recommendation:* Option A. Covering all 3 skill kinds (`procedure`, `workflow`, `reference`), both formerly orphaned skills, and a `verbatim: true` imported skill stress-tests every part of the schema, the `verbatim` exemption, the budget exclusion, and the `content_digest` contract before spawning ~383 Stage 2 analysis tasks.

## Further Notes

### Glossary Additions (for `GLOSSARY.md`)

A documentation ticket should add these terms to `GLOSSARY.md` (keeping the existing rule that **teammate** means the roster file and **persona** means the teammate a worker runs as):

- **Skill graph**: The complete compiled-in graph of teammate-to-skill links, skill-to-skill links, and the logic graph of each bundled skill.
- **Link**: One directed edge of the skill graph, carrying an edge type, a class (`gating` or `informational`), and a `when` condition. A **strong link** is `expects`, `in_phase`, or a matched `conditional` link; a **weak link** is `may_use` or `body_ref`.
- **Logic graph**: The scenes, steps (or topics), entry triggers, typed skill-to-skill links, and findings authored for 1 skill inside `skills/<skill-name>/graph/`.
- **Step map**: The compact rendering of 1 skill's logic graph (with step IDs and reporting command) printed to a worker on skill load.
- **Trigger list**: The size-capped "when this, load that" lines shown to a worker at `horch ledger claim`.
- **Step report**: One task-ledger record stating that a worker completed, skipped, or was blocked on 1 step ID of a skill.
- **Gap report**: The deterministically ranked list of coverage gaps, stale or missing logic graphs, analysis findings, and low-usage gaps.

### ADR Candidates (for `docs/adr/` and `docs/adr/README.md`)

A documentation ticket should write 2 new ADRs using the next free numbers:

1. **The logic graph of a skill lives in `skills/<skill-name>/graph/` and link conditions live in teammate front matter; `graph/` is outside the verbatim rule.** Co-locating graph metadata beside the skill and teammate keeps edits in view and ships `graph/` in materialized skill bundles. Treating `graph/` as horch's own metadata excludes it from the `verbatim: true` check, skill size budgets, and the content digest used for staleness detection, while visuals are generated directly from these source files.
2. **Step maps are delivered and measured before any finish-step gate exists.** Workers receive step maps on skill load and record step reports in the task ledger without `horch ledger finish` blocking on missing steps, so real skip rates can be observed and faulty step maps fixed before any future enforcement gate is introduced.

### Staged Rollout Plan (from Brief Decision 13)

The ticket writer should structure the work in 4 stages so independent features and the large analysis fan-out run concurrently (shipping as 1 PR for this run, separate from `fleet-memory`'s PR per Decision 16):

- **Stage 1 (Schema, validator, exemptions, and examples):** Core `skill_graph` schema and loader, `content_digest` excluding `graph/`, `verbatim` and size-budget exemptions for `graph/`, `Teammate.skill_links` front matter field (with template, `every_field`, round-trip, and routing `merge` updates), `horch skills graph check` validator, and 6 worked skill examples plus 2–3 teammate `skill_links` examples for operator review before fan-out.
- **Stage 2 (Parallel analysis fan-out):** 1 analysis task per bundled skill (~261, each owning only `skills/<skill-name>/graph/`) and 1 per built-in teammate (~122, each owning only the `skill_links` front matter property of its teammate file), with `horch skills graph check` as the check of each task. Spawns run as fast as `horch quota` and pool pace limits allow across all available pools (Claude, Codex, Google, and local where appropriate). No `SKILL.md` body is edited.
- **Stage 3 (Combined gap report):** 1 task generating and reviewing the combined, ranked gap report once Stage 2 completes (plus enabling the repository-wide completeness test).
- **Stage 4 (Product features):** Coverage check in `horch teammates --check` (plus teammate links for `audio-review` and `complexity-sweep`), `horch skills search`, claim-time `LOAD FIRST` and trigger-list delivery, load-time step map and `horch skills read` telemetry, `horch ledger step` migration and Codex execpolicy updates, telemetry aggregation, Observatory Skill Graph view + `ui-prop-tester` coverage, and docs/glossary/ADRs/changelog. Stage 4 tickets that depend only on the Stage 1 schema run in parallel with Stage 2.

### Related Runs (Outside This PR)

- **Parallel run `fleet-memory`:** Runs in its own workspace and ships its own PR (2 PRs total across the two parallel runs). Builds the opt-in per-session memory store (beads-style persistence, HippoRAG-style recall, forgetting, and optional embedding search over the stable node IDs exposed by this skill graph).
- **Follow-up run (skill and roster fixes):** Applies operator-approved prose fixes to `SKILL.md` files and teammate skill lists based on the ranked gap report produced in Stage 3.
- **Follow-up run (step enforcement gate):** Adds an optional or targeted `horch ledger finish` gate on required step IDs where telemetry step reports demonstrate recurring skips.
