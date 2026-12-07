# Specification: Fleet Memory (`fleet-memory`)

## Problem Statement

An operator running a horch fleet across multiple runs faces two opposing failures. Without cross-run memory, workers repeatedly hit the same project gotchas, retry approaches that already failed, and miss undocumented project decisions that the code alone does not state. At the same time, remembering everything unconditionally — or injecting a flat dump of unverified notes into every worker prompt — degrades worker performance: briefings bloat, stale notes override current ticket instructions, episode-specific lessons misapply to different tasks or repositories, and showing past solutions to creative tasks anchors ideation and suppresses novelty.

Today horch offers only flat project facts (`horch note --fact`), which carry no provenance, no applicability condition, no staleness check, and no measurement of whether they help or harm; every fact is injected verbatim into every worker brief. Because there is no evidence yet that a memory layer improves fleet outcomes, the operator needs memory to be strictly opt-in per fleet session, fully inspectable ("illuminated"), citation-backed, automatically hidden when stale or harmful, isolated from the persona-skill graph, and instrumented to prove whether it actually helps before it is ever considered as a default.

## Solution

Horch adds an optional, operator-governed **memory** layer stored locally on the operator's machine inside the horch state directory, completely separate in code and data from the skill graph.

At the start of a fleet session, the orchestrator asks the operator once: `"Should we use memory this fleet session?"` The default is off. When memory is off, horch behaves exactly as before: no claim includes memory text, and no worker or orchestrator memory command writes to the store.

When memory is on for a fleet session:

1. **Scoped, capped recall by index**: On `horch ledger claim`, horch filters active memories strictly by hard applicability conditions (`applies when`: project boundary, languages, path globs, task kind) and creative-task constraints, then ranks matches by phrase overlap and memory links (no embeddings and no external model service). The claim output prints at most 5 compact 1-line summaries — the **memory index** — each with its citation and a notice that the ticket and current instructions always outrank a memory. Full memory text is never injected automatically; a worker reads a full memory only by running `horch memory recall <id>`, and horch records that recall.
2. **Two abstraction levels and creative protection**: Specific memories (`lesson`, `tried-failed`, `not-tried`) stay strictly behind a project wall and never cross repositories. General **principles** apply across projects, carry links to supporting evidence (what worked, what failed, what has not been tried), and are framed as advisory input rather than rules. A starting seed of 20 to 40 book principles ships inactive until the operator reviews each one; thereafter, new principles come only from abstracting 2 or more approved project lessons. Creative tasks receive only principles, `tried-failed`, and `not-tried` entries under the framing `"These are constraints, not examples to copy."` — never a past solution or `lesson`.
3. **Human-gated creation and staleness control**: Workers and the orchestrator propose memories with causal form and required citations during a run; proposals are never recalled until the operator approves them in a single review batch at run close. Whenever a cited file changes, a newer decision contradicts a memory, or a memory accumulates more harmful than helpful marks across 3 or more recalls, horch hides it from recall immediately and marks it **needs re-check**. Memories that match no claim for 10 memory-enabled runs surface at run close for the operator to merge into a principle or retire. Horch never deletes memories on its own; retired memories keep an end date in history.
4. **Proof before default**: Horch records for every run whether memory was on, which memories were shown in claims, which were explicitly recalled, and the operator's run-close verdict (`helpful`, `harmless`, or `harmful`) for each recalled memory. A new Memory view in the Observatory telemetry web page illuminates every memory with its citations, age, staleness status, never-recalled list, and verdict totals so the operator can judge memory's real value from recorded data.

## User Stories

### Session opt-in and off-means-off guarantees

1. As an operator, I want the orchestrator to ask `"Should we use memory this fleet session?"` once when a fleet session starts, so that memory is always an explicit opt-in choice.
2. As an operator, I want memory to default to off if I decline or do not opt in, so that skeptical runs stay untouched by recalled context.
3. As an operator, I want my memory on/off answer at fleet startup to hold for the entire fleet session and every worker spawned in it, so that I do not have to repeat the decision per task or per worker.
4. As an operator, I want to be able to pass an explicit startup flag when launching a fleet non-interactively, so that scripted runs and tests can set memory on or off cleanly.
5. As a worker in a run with memory off, I want `horch ledger claim` to print zero memory text and zero memory headers, so that my prompt stays identical to a memory-free fleet.
6. As an operator, I want memory write commands to refuse and write nothing when memory is off for the active run, so that "off" guarantees zero side effects in the memory store.
7. As an operator, I want horch to record on every run whether memory was on or off, so that I can compare outcomes and review proof totals accurately.

### Memory store, boundaries, and kinds

8. As an operator, I want the memory store to live in the horch state directory on my machine rather than inside any git repository, so that machine-local run lessons never pollute commits or pull requests.
9. As an operator, I want project memories to be keyed by the repository's canonical common git directory, so that a main checkout and all of its task worktrees share one project memory wall.
10. As an operator, I want project-level memories (`lesson`, `tried-failed`, `not-tried`) from project A to never be recalled in project B, so that repo-specific details cannot leak across projects.
11. As an operator, I want cross-project `principle` memories to be shared across all projects on my machine, so that validated general engineering guidance transfers cleanly.
12. As an operator, I want memory to store only run lessons, failed approaches, unexplored options, project facts/decisions not stated in code, and abstracted principles, so that raw transcripts, cross-project operator preferences, and persona/skill outcome scores stay out of the store.
13. As a worker, I want a `lesson` to follow a causal template with placeholders (`"In <context>, <action> is necessary to / does not help <goal>, because <cause>"`) rather than bare run values, so that the lesson explains why it applies instead of naming a single ticket.
14. As a worker, I want a `lesson` to use `"may"` after 1 confirmed run and `"should"` after 2 or more confirmed runs, so that I can immediately tell how strongly a lesson has been corroborated.
15. As a worker, I want failed approaches stored as `tried-failed` with cause and citation, so that I avoid repeating known dead ends without copying a prior solution.
16. As a worker, I want deferred or unexplored options stored as `not-tried` with the named option, why it was set aside, and a citation, so that I can see open territory in the solution space.
17. As an operator, I want every memory to carry at least one citation (task, commit, file, or decision) and a date, so that every claim in memory is traceable to its source.

### Proposing memories during a run

18. As a worker, I want to propose a `lesson`, `tried-failed`, or `not-tried` memory during a memory-enabled run using a CLI command, so that useful discoveries are captured while context is fresh.
19. As an orchestrator, I want to propose project facts, decisions, failed approaches, or unexplored options during a memory-enabled run with citations, so that run-level decisions not written into code are preserved for review.
20. As an operator, I want horch to reject any proposal that lacks a causal explanation or names only a task ID, a worker role, or a single file with no cause, so that low-signal noise never enters the review queue.
21. As an operator, I want horch to reject any proposal that lacks a citation or lacks an `applies when` context line, so that ungrounded or unscoped memories cannot be submitted.
22. As an operator, I want proposals to remain invisible to every claim index and recall query until I approve them, so that unvetted worker observations never influence other workers mid-run.
23. As a worker running inside a sandboxed Codex pane, I want the worker-safe memory commands (`propose`, `recall`, `list`) to run cleanly under the pane's sandbox and execpolicy rules, so that memory works uniformly across harnesses.

### Claim-time memory index and explicit recall

24. As a worker claiming a task in a memory-enabled run, I want horch to filter candidate memories strictly by exact hard `applies when` fields (project, languages, path globs, task kind) before ranking, so that unrelated memories are excluded regardless of word overlap.
25. As a worker claiming a task, I want candidate memories that pass the hard filter to be ranked by phrase match on `applies when` context and memory links without embeddings or external services, so that recall is fast, deterministic, and local.
26. As a worker claiming a task, I want the memory index in `horch ledger claim` to be hard-capped at 5 lines even when 20 memories match, so that memory never bloats my prompt or crowds out the ticket.
27. As a worker claiming a task, I want each line of the memory index to show the memory ID, kind, confidence marker, 1-line summary, and compact citation, so that I can decide in seconds whether a memory is worth reading.
28. As a worker claiming a task, I want the memory index to state explicitly that the ticket and current instructions always outrank a memory, so that remembered context never overrides my current assignment.
29. As a worker claiming a task when more than 5 memories matched, I want a 1-line footer stating how many matches were omitted and the command to list them, so that the cap is visible rather than silent.
30. As a worker, I want to read a memory's full body, `applies when` scope, citations, and linked evidence via `horch memory recall <id>`, so that full bodies enter my context only when I deliberately ask for them.
31. As an operator, I want horch to record both every memory shown in a claim index and every explicit `horch memory recall <id>` with `(run, task, memory, timestamp)`, so that I have accurate usage data for proof and retirement decisions.

### Creative task protection

32. As an operator, I want tasks whose ticket kind or persona is creative (design, naming, UI direction, brainstorm, creative council) to never receive project `lesson` memories or past solutions in their claim index, so that examples do not cause design fixation.
33. As a creative worker claiming a task, I want my claim index to show only `principle`, `tried-failed`, and `not-tried` entries under the line `"These are constraints, not examples to copy."`, so that prior knowledge frames constraints and open options without anchoring my output.

### Book seed principles and abstraction

34. As an operator, I want horch to ship a starting seed of 20 to 40 principles written in our own words from *Design Patterns*, *The Pragmatic Programmer*, *A Philosophy of Software Design*, *Clean Code*, and *Clean Architecture*, so that I can evaluate a curated set of general principles without drafting them from scratch.
35. As an operator, I want every seeded book principle to start inactive and carry the label `"from a book, no evidence from us yet"`, so that none are recalled before I review them and their unverified status stays visible.
36. As an operator, I want to approve, edit, or reject each seeded book principle individually before it becomes eligible for recall, so that only principles I endorse can surface to workers.
37. As an operator, I want new principles after the seed to be created only by abstracting 2 or more cited, approved project `lesson` memories, so that cross-project rules are earned from real evidence.
38. As an operator, I want every principle to link to its evidence — what worked (`lesson`), what failed (`tried-failed`), and what has not been tried (`not-tried`) — and be framed as advisory input rather than a rule, so that workers can inspect the basis of a principle before applying it.

### Staleness, harm detection, and retirement

39. As an operator, I want horch to detect automatically when a memory's cited file has been edited or deleted since approval/confirmation, hide that memory from recall at once, and list it under `needs re-check`, so that outdated lessons never mislead a worker.
40. As an operator, I want approving a newer memory or decision that supersedes or contradicts an older memory to immediately move the older memory to `needs re-check` and hide it from recall, so that superseded advice stops surfacing.
41. As an operator, I want any memory that has been recalled 3 or more times and has more `harmful` marks than `helpful` marks to move automatically to `needs re-check` and stop being recalled, so that harmful memories self-quarantine.
42. As an operator, I want to re-confirm (updating citation digests), rewrite, or retire any memory in `needs re-check`, so that I control whether a flagged memory returns to service or ends.
43. As an operator, I want horch to never delete a memory on its own; retiring a memory sets an end date and removes it from recall while preserving it in history, so that past decisions and lessons remain auditable.

### Run-close review batch and never-recalled triage

44. As an operator, I want run close to present one batch containing all proposals from the run, all memories recalled during the run to mark as `helpful`, `harmless`, or `harmful`, and all active memories that matched no claim for 10 memory-enabled runs, so that all memory stewardship happens in one predictable pass.
45. As an operator, I want to approve, edit-and-approve, or reject each proposal in the run-close review batch, so that I curate every memory before it enters active recall.
46. As an operator, I want to mark each recalled memory from the run as `helpful`, `harmless`, or `harmful` during run-close review, so that horch accumulates the proof data needed to judge whether memory helps and whether specific memories harm.
47. As an operator, I want to merge never-recalled memories into a principle, retire them with an end date, or explicitly keep them for another 10-run cycle during run-close review, so that unused memories do not linger unexamined.

### Visibility in Observatory and architectural separation

48. As an operator, I want a Memory view in the Observatory telemetry web page showing all memories with their citations, age, scope, recall counts, and verdict totals, so that the entire memory store is illuminated in one place.
49. As an operator, I want the Observatory Memory view to highlight the `needs re-check` list, the never-recalled list, pending proposals, retired history, and session-level proof totals (memory-on runs, shown counts, recall counts, and helpful/harmless/harmful totals), so that I can decide from evidence whether memory is paying off.
50. As a contributor maintaining the skill graph, I want the skill graph to have zero code or data dependency on the memory module and to pass all of its tests with the memory module absent, so that either subsystem can evolve or be removed independently.

## Test Seams

Every behavior in this feature can be verified through **three existing seams** in the repository, with **zero new test harnesses or artificial internal seams**:

1. **Primary behavioral seam — isolated `horch` CLI binary (existing)**:
   Running the real compiled `horch` binary against an isolated temporary `HORCH_STATE_DIR`, `HORCH_LEDGER_DB`, pinned `HORCH_NOW` clock, and real temporary git repositories (including linked worktrees). This single highest seam verifies end-to-end behavior across the CLI, task ledger, and memory store:
   - Session opt-in and off-means-off (`horch ledger claim` emits no memory text; `horch memory propose` and `horch memory recall` refuse and write nothing when memory is off).
   - Proposal validation (missing cause, bare task/worker/file stubs, missing citation, missing `applies when` context refused with clear reasons) and proposal isolation (proposals never appear in claims before approval).
   - Claim-time memory index: hard `applies when` filtering, project wall across two repos and shared key across linked worktrees, phrase/link ranking, hard 5-line cap with elided-count footer on 20 matches, hierarchy notice, and creative-task restriction (`principle`, `tried-failed`, `not-tried` only under `"These are constraints, not examples to copy."`).
   - Explicit recall (`horch memory recall <id>`) recording `(run, task, memory, time)` and returning full body + linked evidence.
   - Staleness hiding on real git file edits and contradicting decisions, preserving retired/flagged history.
   - Run-close review batch (`horch memory review` and `horch ledger run close`): approving, editing, rejecting proposals; marking recalled memories (`helpful`/`harmless`/`harmful`); triggering the harm rule at 3+ recalls with `harmful > helpful`; surfacing memories unmatched for 10 memory-enabled runs for merge or retirement; reviewing book seed principles.

2. **Domain and architecture-invariant seam — `horch-core` integration tests and source scans (existing)**:
   Direct tests against the public API of the new `horch-core` memory module and existing architecture scans:
   - Exhaustive, fast edge-case coverage of causal validation, `"may"`/`"should"` rendering, glob matching, deterministic phrase/link ranking, project-wall isolation, staleness hash checks, harm-rule boundaries, 10-run never-recalled calculation, and seed-pack parsing/inactivity.
   - Architectural separation enforcement: a source scan verifying that the skill module (and any skill-graph code) never imports or references the memory module, plus a build/test check verifying skill-graph tests pass with memory disabled/absent, and existing architecture doc/env/error-matching/status-word scans.

3. **Observatory HTTP and UI seam — existing telemetry server e2e + Node UI test suites (existing)**:
   - End-to-end HTTP tests against the live local `tiny_http` telemetry server verifying `GET /api/memory` payloads (active memories, citations, age, `needs re-check`, never-recalled, pending proposals, retired history, proof totals) and Host/security invariants.
   - Existing `node --test` UI module tests verifying the Memory view renders tables, empty states, citations, age, `needs re-check` badges, never-recalled items, and verdict totals, plus the existing asset-completeness test (`ui_assets_serve_every_file`).

No new seam is proposed because these three existing seams already sit at the highest boundaries of the CLI, core domain, and web UI, and every test expectation from the brief maps cleanly to them.

## Implementation Decisions

### 1. New `memory` module in `horch-core` (strictly separated from skills)

- Add a dedicated top-level `memory` module in `horch-core` with its own SQLite store under `<state root>/memory/` (using the existing bundled `rusqlite` dependency; no new crate dependencies).
- All read-then-write operations run inside `BEGIN IMMEDIATE` transactions with forward-only versioned schema migrations starting from version 1, matching the task ledger's durability rules.
- All timestamps come exclusively from the `horch-core` pinnable clock (`HORCH_NOW` in tests); no direct system-clock reads and no ambient `std::env` reads outside `runtime`.
- Project identity uses the same canonical common-git-directory resolution as `project_notes` so a main checkout and all linked worktrees of a repository share one project key, while distinct repositories have disjoint keys.
- **Hard separation from the skill graph**: `memory` owns its own phrase tokenization, specificity weighting, and link-ranking logic with zero dependency on the skill graph or `skills` module. Neither `skills` nor any future skill-graph code imports or reads `memory`. Each subsystem can be deleted or disabled without changing the other. No embeddings, no vector store, no Ollama client, and no API key are used.

### 2. Memory schema, kinds, citations, and lifecycle

- **Kinds**: `lesson`, `principle`, `tried-failed`, `not-tried`.
  - `lesson`: project-scoped. Captures run lessons and undocumented project facts/decisions in a structured causal form (`context`, `action`, `polarity` = `necessary_to` | `does_not_help`, `goal`, `cause`) following the causal template `"In <context>, <action> is necessary to / does not help <goal>, because <cause>"`, rendered with confidence phrasing `"may"` after 1 confirmed run and `"should"` after 2 or more confirmed runs. Proposals lacking a non-empty cause, or whose content names only a task ID, a worker role, or a single file path without a causal explanation, are rejected with a typed validation error explaining why.
  - `principle`: machine-wide (cross-project). Advisory statement only (never a rule). Origin is either `book_seed` (carrying the marker `"from a book, no evidence from us yet"` until real project evidence is linked) or `abstracted` (must link to at least 2 approved cited `lesson` memories via `abstracted_from` links).
  - `tried-failed`: project-scoped. Records a named failed approach, required `cause`, and citation.
  - `not-tried`: project-scoped. Records a named option, required `reason` why it was set aside, and citation.
  - Evidence links on a `principle` (`evidence_worked` -> `lesson`, `evidence_failed` -> `tried-failed`, `evidence_not_tried` -> `not-tried`) record technical and design approaches only, never persona or skill effectiveness scores.
- **Required `applies_when` scope**:
  - Hard fields: `project_key` (required for `lesson`, `tried-failed`, `not-tried`; `NULL` for `principle`), optional `languages` list, optional `path_globs` list (evaluated by a small self-contained glob matcher supporting `*`, `**`, and `?`), optional `task_kinds` list.
  - Soft field: required non-empty 1-line `context` phrase.
- **Required citations**: Every memory and proposal has at least 1 citation row with `kind` (`task`, `commit`, `file`, `decision`), `reference`, `cited_at` date, and for `file` citations a SHA-256 content digest captured at proposal/approval/re-confirmation time (using existing `digest` module).
- **States and history**:
  - `proposed` (submitted during a run, linked to `run_id` and optional `task_id`) and `seed_pending` (shipped book seed awaiting first review): never returned by claim recall.
  - `rejected`: operator rejected a proposal; kept with `ended_at` and optional reason.
  - `active`: approved by operator; eligible for recall.
  - `needs_recheck`: hidden from recall immediately by horch, storing `recheck_reason` (`cited_file_changed`, `cited_file_missing`, `superseded`, or `harm_threshold`) and `recheck_at`. Operator (or operator-directed worker) transitions it back to `active` via re-confirm (re-hashing file citations) or rewrite (incrementing a revision record while preserving prior text in a revision history table), or transitions it to `retired`.
  - `retired`: ended by operator with `ended_at` and `retire_reason`. Never recalled and never deleted.
- **Usage, impressions, and proof tables**:
  - `memory_runs`: mirrors each run's `run_id`, `project_key`, `memory_enabled` boolean, `started_at`, `closed_at`, and `reviewed_at` so proof queries and the 10-run never-recalled calculation work purely inside the memory store.
  - `memory_impressions`: records `(run_id, task_id, attempt, memory_id, shown_at)` for every line printed in a claim's memory index.
  - `memory_recalls`: records `(recall_id, run_id, task_id, worker_id, memory_id, recalled_at, verdict, verdict_note, marked_at)` where `verdict` is `NULL` until marked `helpful`, `harmless`, or `harmful` at run close.

### 3. Recall filter, ranking, cap, and staleness check

- Recall runs as a single deterministic query function taking the project identity, repository root (for live file-hash staleness checks), task metadata (title, ticket snapshot text, `Own` paths, inferred/declared languages, work kind, creative flag, skills), and current clock timestamp.
- **Step 1 — Staleness sweep on candidate file citations**: Before ranking, for every `active` candidate in scope that holds a `file` citation, compute the current file digest in the project root. If the file is missing or its digest differs from the recorded citation digest, transition the memory in-store to `needs_recheck` with reason `cited_file_changed` or `cited_file_missing` and exclude it immediately.
- **Step 2 — Exact hard filter**:
  - Enforce project wall (`project_key == current_project` for project-level kinds; `principle` allowed everywhere).
  - Enforce creative-task rule: if the task is creative, allow only `principle`, `tried-failed`, and `not-tried`; exclude `lesson`.
  - Enforce `languages`, `path_globs`, and `task_kinds` exact match whenever those fields are non-empty on the memory.
- **Step 3 — Phrase and link ranking (no embeddings)**:
  - Tokenize and normalize (lowercase, split on non-alphanumeric boundaries, drop trivial stop words) the task context and each candidate's `applies_when.context` and summary.
  - Compute phrase-bigram and token overlap weighted by inverse document frequency across active memories in scope (specificity weighting so generic terms do not dominate).
  - Exclude candidates with zero direct phrase/token match unless they receive a bounded 1-hop boost over a typed link (`related`, `abstracted_from`, `evidence_*`) from a directly matched active memory.
  - Break ties deterministically by `confirmed_runs` descending, `updated_at` descending, then `memory_id` ascending.
- **Step 4 — Hard cap of 5 lines**:
  - Truncate the returned list to at most 5 items (`MAX_CLAIM_INDEX = 5`), recording the total match count so the claim renderer can report how many additional matches were omitted.
  - Record an impression row for each returned item.

### 4. Fleet startup, session flag propagation, and task ledger integration

- **Startup question and session flag**:
  - Add an optional `--memory` / `--no-memory` flag to `horch fleet` (and corresponding `HORCH_MEMORY` value read only in `bootstrap` into `RuntimeContext`, passed into the orchestrator pane explicitly per ADR 0014).
  - Update the base fleet orchestrator briefing so that on turn 1 of a fresh fleet session (when memory was not already chosen via CLI flag or an active resumed run), the orchestrator asks the operator once: `"Should we use memory this fleet session?"` with default off.
  - When the operator answers, the orchestrator records the choice via `horch memory session on` or `horch memory session off`, which stores the workspace session choice and sets `memory_enabled` on the active run (and on any subsequent `horch ledger run new` or solo run created in that workspace during the session).
  - Add a `memory_enabled` column (default `0`, off) to the task ledger's `runs` table via a new forward schema migration. Also record the run in `memory_runs` when runs start and close.
- **Task ledger claim integration**:
  - During `horch ledger claim`:
    - If `run.memory_enabled` is false: skip the memory store completely; emit zero memory lines and write nothing.
    - If `run.memory_enabled` is true: invoke the memory recall query for the claimed task and append the **Memory index** block to the claim output (and include it in `--json` claim output as a structured field).
    - The block begins with the hierarchy line (`"The ticket and current instructions always outrank a memory. Read a full memory only with: horch memory recall <id>."`) and, for creative tasks, the framing line (`"These are constraints, not examples to copy."`).
    - When zero memories match a task in a memory-enabled run, omit the memory list and print a single compact status line (`"Memory: on (0 matching memories for this task). Propose a lesson with: horch memory propose ..."`) so the worker knows memory is active without adding prompt noise; when memory is off, print nothing.
  - Leave `horch note --fact` (`project_notes`) untouched in this run so off-mode and existing workflows remain backwards-compatible.
- **Creative task identification**:
  - Add `creative` as a `WorkKind` variant in the task ledger and ticket format (default `Review: none`) and an optional `creative: bool` (default `false`) field on `Teammate` in the roster module, enabled on creative council and design/ideation teammates. A claimed task is creative if its `work_kind` is `creative` or its claiming persona has `creative == true`.
- **Briefing and Codex sandbox updates**:
  - Update base worker and orchestrator briefings with additive named blocks (preserving frozen goldens per ADR 0123) describing `horch memory recall` and `horch memory propose` only when memory is enabled.
  - Add exact execpolicy allow rules for worker-safe memory subcommands (`horch memory propose`, `horch memory recall`, `horch memory list`) in the Codex worker execpolicy, and forbid operator-only subcommands (`review`, `approve`, `reject`, `retire`, `reconfirm`, `seed`, `session`) from worker panes.

### 5. CLI commands (`horch memory`) and run-close review batch

- Add a new `memory` command module in the `horch` CLI crate (registered in the CLI architecture table) with thin handlers delegating all logic to `horch_core::memory`:
  - `horch memory session on|off|status` — set or show the fleet session / active run memory flag (orchestrator / operator).
  - `horch memory propose` — propose a `lesson`, `tried-failed`, or `not-tried` with required causal fields, `applies_when` scope, and citations. Refuses and writes nothing when memory is off for the active run.
  - `horch memory recall <id>` — read the full memory body, citations, and linked evidence; records `(run, task, memory, time)`. Refuses and writes nothing when memory is off for the active run.
  - `horch memory list` — inspect memories filtered by status (`active`, `proposed`, `needs-recheck`, `retired`, `seed-pending`, `never-recalled`), kind, or project, with `--json` support.
  - `horch memory review [--run <slug>] [--seed]` — operator batch review interface (supporting interactive TTY prompts plus explicit non-interactive flags/subcommands for scripted operator workflows and tests) covering:
    1. Marking each memory recalled in the run as `helpful`, `harmless`, or `harmful` (and automatically moving any memory with `>= 3` recalls and `harmful > helpful` to `needs_recheck`).
    2. Approving, editing-and-approving, or rejecting each proposal from the run (and moving any superseded/contradicted memory to `needs_recheck`).
    3. Triaging active memories that matched no claim across 10 consecutive memory-enabled runs: merging 2+ into a `principle`, retiring with an end date, or keeping for another 10-run cycle.
    4. Reviewing `needs_recheck` items (re-confirm, rewrite, or retire) and `seed_pending` book principles (approve, edit, or reject).
  - `horch memory recheck` — run staleness verification across active memories of the current project, listing every memory moved to `needs_recheck`, and allow operator `reconfirm`, `rewrite`, or `retire` actions.
  - `horch memory retire <id> --reason "<why>"` — retire an active or flagged memory with an end date (keeps full history).
  - `horch memory abstract --from <id1>,<id2>,...` — create a new `principle` (as a proposal or operator-approved entry) abstracted from 2 or more cited approved `lesson` memories, refusing fewer than 2 approved lessons.
  - `horch memory stats [--json]` — print proof totals: memory-on vs memory-off runs, shown counts, recall counts, verdict totals (`helpful`, `harmless`, `harmful`), never-recalled count, and `needs_recheck` count.
- **Run-close hook**:
  - `horch ledger run close` inspects the run's `memory_enabled` flag. When memory was off, run close behaves identically to today. When memory was on, run close collects the pending review batch (proposals, unmarked recalls, 10-run never-recalled items) and surfaces it to the operator (see Open Question 2 on blocking vs warning behavior).

### 6. Bundled seed principles dataset

- Ship a structured static dataset of 20 to 40 principles compiled into `horch-core` (no checkout required at runtime), written in our own words from *Design Patterns*, *The Pragmatic Programmer*, *A Philosophy of Software Design*, *Clean Code*, and *Clean Architecture*.
- On first store initialization (or when new seed IDs are added in an upgrade), seed entries are loaded with status `seed_pending` and provenance tag `"from a book, no evidence from us yet"`. They are never active and never recalled until the operator explicitly approves each one through `horch memory review --seed`.

### 7. Observatory telemetry web server and Memory view

- Add read endpoints under `/api/memory` on the local `tiny_http` telemetry server (behind the existing `Host` header check), returning:
  - Proof summary totals (memory-on runs, memory-off runs, total shown, total recalled, `helpful`/`harmless`/`harmful` verdict totals, counts by status).
  - Active memories (with citations, age, scope, confidence, recall count, verdict breakdown, book-seed marker).
  - `needs re-check` list (with reason and flagged date).
  - Never-recalled list (with runs since last match).
  - Pending proposals and retired history (with end dates and reasons).
  - Detail endpoint `/api/memory/detail?id=<id>` for full body, citations, evidence links, and revision history.
- Add a plain ES-module Memory view (and detail drawer) to the Observatory web page with no build step, registered in the embedded asset table and navigation bar, displaying all of the above with filtering by project, kind, and status.

## Testing Decisions

### What makes a good test

- Tests verify **external behavior and observable state transitions only**: CLI stdout/stderr and exit codes, persisted SQLite rows observed through public query APIs, HTTP JSON responses, and rendered DOM output in UI tests.
- Tests never assert internal helper shapes, private SQL formatting, or ranking implementation internals beyond documented ordering contracts (such as exact hard-filter exclusion, cap of 5, deterministic tie-breaking, and higher rank for matching phrases over non-matches).
- Tests use real `rusqlite` stores, real temporary git repositories (including linked worktrees for repository-identity tests), pinned `HORCH_NOW` timestamps, and isolated `HORCH_STATE_DIR` / `HORCH_LEDGER_DB` directories. No network, no real agent CLI, no Ollama, and no external API keys.
- Every test sets fields to non-default values so default fallbacks cannot mask broken reads, and any exhaustive struct/enum test avoids wildcard patterns so new variants force updates.

### Modules tested

1. **`horch-core` memory module**:
   - Proposal validation (causal template enforcement, refusal of cause-less or bare task/worker/file stubs, required citation and `applies_when` context).
   - Proposal isolation (never recalled before approval).
   - Project wall (project A `lesson`/`tried-failed`/`not-tried` never recalled in project B; linked worktrees of project A share project A's key; `principle` crosses projects).
   - Hard `applies_when` filtering (languages, path globs, task kinds) and deterministic phrase + link ranking without embeddings.
   - Confidence phrasing (`"may"` after 1 confirmed run, `"should"` after 2+).
   - Staleness detection (real file edit or deletion hides memory immediately and moves it to `needs_recheck`; newer contradicting/superseding memory moves older memory to `needs_recheck`; re-confirm and rewrite restore `active`; retire sets end date and preserves history).
   - Harm rule (2 recalls with harmful marks stay active; 3 recalls with `harmful == helpful` stay active; 3+ recalls with `harmful > helpful` move to `needs_recheck`).
   - Never-recalled detection (memories matching no claim for 10 memory-enabled runs surface; memory-off runs do not increment the counter; keeping resets the counter).
   - Seed principles (20–40 entries load cleanly as `seed_pending` with `"from a book, no evidence from us yet"`, never recalled until approved; post-seed principles require >= 2 approved cited lessons).
2. **`horch-core` task ledger & roster integration**:
   - Schema forward migration adding `memory_enabled` (default off) and `WorkKind::Creative`.
   - Off-means-off guarantee on claim and memory commands.
   - 5-line cap on claim with 20 matching memories plus elided-count footer.
   - Creative task restriction (`principle`, `tried-failed`, `not-tried` only; no `lesson`; `"These are constraints, not examples to copy."` header).
   - Run-close batch assembly and review state transitions.
3. **`horch` CLI integration tests**:
   - Isolated binary runs covering the full lifecycle: fleet/session flag, propose, claim, recall (recording `(task, memory, time)`), review batch (approve, edit, reject, mark, merge, retire), recheck, stats, and Codex execpolicy generation.
4. **Architecture and separation scans**:
   - Source scan asserting the skills/skill-graph modules never import or reference `memory`, plus a build/test check confirming skill-graph tests pass with memory absent/disabled.
   - Existing scans: `architecture_doc`, `arch_scan` (no ambient env, no env mutation, no error-string matching), `w5_status_words_scan`, `golden_prompts`, `check-deps.sh`, `ui_assets_serve_every_file`.
5. **Observatory HTTP server and UI tests**:
   - End-to-end API tests against the local telemetry server for `/api/memory` and `/api/memory/detail`, plus Host/security checks.
   - Node UI tests for the Memory view rendering (active list, citations, age, `needs re-check`, never-recalled, retired history, proof totals, empty states).

### Prior art in the codebase

- Task ledger core tests (`w3_taskledger_core_runs`, `w3_taskledger_core_tasks`, `w3_taskledger_core_status`, `taskledger_queue`) for SQLite migration, `BEGIN IMMEDIATE` state transitions, and claim behavior.
- Isolated CLI tests (`ledger_cli`, `quota_override_cli`, `trf_11_add_map_cli`) for running the real `horch` binary against isolated `HORCH_STATE_DIR`, `HORCH_LEDGER_DB`, and `HORCH_NOW`.
- Architecture and golden scans (`arch_scan`, `architecture_doc`, `w5_status_words_scan`, `golden_prompts`) for enforcing structural invariants by test.
- Telemetry web server and UI tests (`telemetry_ui_api`, `telemetry_ui_security`, `ui_assets_serve_every_file`, and the Observatory `node --test` suites) for local HTTP API contracts and plain ES-module view tests.

## Out of Scope

- Operator preferences across projects, skill and persona outcome records, and raw transcripts — not kinds of memory in this run.
- Any change to the skill graph or its data — the two designs are fully separate.
- Automatic deletion of a memory — horch hides stale or harmful memories and lists unused ones; only the operator retires memories, and retired memories stay in history.
- Embedding search, vector stores, and any Ollama or external API dependency — deferred until recorded proof data shows that phrase-and-link recall is the weak point.
- Making memory enabled by default — memory stays strictly opt-in until proof data from real runs justifies proposing a default.
- Removing or migrating `horch note --fact` (`project_notes`) — kept unchanged in this run so existing workflows and memory-off runs are unaffected.
- Automatic LLM-driven memory rewriting, consolidation, or summarization.

## Open Questions

1. **Do these seams match your expectations?**
   - **Options**:
     1. Use the 3 existing seams only: isolated `horch` CLI binary as the primary end-to-end seam, `horch-core` domain + architecture-scan seam for fast exhaustive and separation tests, and the existing Observatory HTTP + Node UI seam for the web view.
     2. Introduce a new abstraction trait for git/filesystem staleness checking in `horch-core` so staleness tests run with in-memory fakes instead of temp directories/git repos.
     3. Drive all feature tests exclusively through `horch-e2e` with fake herdr panes.
   - **Recommendation**: Option 1. All three seams already exist, match ADR 0158 and the rest of the repository, avoid adding mock traits solely for tests, and verify real SQLite, git worktree, CLI, and HTTP behavior with minimal maintenance overhead.

2. **Should pending memory review items block `horch ledger run close`?**
   - **Options**:
     1. Block `horch ledger run close` on a memory-enabled run while unreviewed proposals or unmarked recalls remain, printing the batch summary and `horch memory review --run <slug>` for the operator (bypassed by `--abandon` or an explicit `--defer-memory-review`).
     2. Let `horch ledger run close` close the run immediately, printing the batch summary and `horch memory review --run <slug>` as a follow-up reminder while leaving items queued for later review.
   - **Recommendation**: Option 1. It matches how parked worktrees already guard `run close` and ensures proposals and helpful/harmless/harmful verdicts are actually collected at run close rather than silently piling up, while `--defer-memory-review` and `--abandon` prevent deadlocks when the operator is away.

3. **Should the Observatory Memory web view be read-only in this run, or also support operator write actions?**
   - **Options**:
     1. Read-only Memory view in Observatory for this run (illuminate memories, citations, age, `needs re-check`, never-recalled, pending proposals, retired history, and proof totals); all state changes go through `horch memory` CLI commands.
     2. Add CSRF-protected `POST /api/memory/action` endpoints and interactive controls in Observatory to approve/edit/reject proposals, mark recalls, re-confirm, and retire memories directly from the browser.
   - **Recommendation**: Option 1 for this first run. It matches the brief's exact description of the web view, keeps UI and security surface small while memory is still experimental and opt-in, and lets the CLI review flow stabilize first before mirroring write controls in the browser.

4. **How should the 10-run threshold for "never recalled" count runs?**
   - **Options**:
     1. Count only **memory-enabled closed runs**: per project for project-level memories (`lesson`, `tried-failed`, `not-tried`), and across all projects on the machine for cross-project `principle` memories.
     2. Count every closed run on the machine/project, including runs where memory was off.
     3. Count individual task claims rather than runs.
   - **Recommendation**: Option 1. Memory-off runs never evaluate or recall memories and should not age them out; scoping the 10-run counter per project for project memories and machine-wide for principles matches each level's actual recall scope.

5. **How should horch identify a "creative" task at claim time?**
   - **Options**:
     1. Explicit metadata: add `creative` as a `WorkKind` in the ticket format (`**Kind:** creative`, default `Review: none`) AND add a `creative: bool` field (default `false`) in teammate front matter, set on creative council and design/ideation teammates.
     2. Heuristic matching by keywords in ticket titles and teammate names without changing the ticket format or teammate schema.
   - **Recommendation**: Option 1. Explicit metadata is deterministic, validated by `add-map --dry-run` and `horch teammates --check`, and prevents accidental leakage of `lesson` memories into creative tasks due to phrasing variations.

6. **How should `horch note --fact` coexist with `fleet-memory` during this run?**
   - **Options**:
     1. Leave `horch note --fact` completely unchanged and independent; when memory is on, both project facts and the memory index appear in claim output, and when memory is off, only existing project facts appear.
     2. Suppress `horch note --fact` in claim output when memory is on and offer a one-time import into memory proposals.
   - **Recommendation**: Option 1. Leaving `project_notes` untouched minimizes blast radius, avoids forcing an unrequested migration while memory is still opt-in and unproven, and keeps existing golden tests stable.

## Further Notes

### New terms to add to `GLOSSARY.md` (for a ticket)

- **Memory**: 1 approved, cited item in the machine-local memory store. Kinds: `lesson`, `principle`, `tried-failed`, `not-tried`.
- **Proposal**: A memory suggested by a worker or orchestrator during a memory-enabled run; never recalled until the operator approves it.
- **Applies when**: The required scope condition on a memory — exact hard filters (project, languages, path globs, task kind) plus a 1-line natural-language context — that decides where the memory may be recalled.
- **Memory index**: The capped (at most 5 lines) list of 1-line memory summaries with citations printed by `horch ledger claim` when memory is on.
- **Recall**: An explicit read of 1 full memory by command (`horch memory recall <id>`), recorded for proof and harm tracking.
- **Needs re-check**: The state of a memory that horch automatically hid from recall because its cited source changed, a newer decision contradicted it, or it triggered the harm rule.
- **Retire**: To end a memory with an end date; it stops being recalled and stays in history rather than being deleted.

### ADR candidates (for a ticket to write in `docs/adr/` and index in `docs/adr/README.md`)

1. **Memory is opt-in per fleet session and fully separate from the skill graph** — records why memory defaults to off, lives in its own store under `<state root>/memory/` and its own `horch-core` module, shares no nodes or data with the skill graph, and uses phrase-and-link matching without embeddings until proof data warrants otherwise.
2. **A memory is never recalled without operator approval, and never deleted, only retired** — records the proposal-to-approval gate, automatic hiding to `needs re-check` on citation drift or harm threshold, and append-only retirement with end dates.

### Research caveat carried from the brief

- Research (`generalization.md`) found no controlled study showing that book principles (*Design Patterns*, *The Pragmatic Programmer*, *A Philosophy of Software Design*, *Clean Code*, *Clean Architecture*) improve the code quality of an LLM coding agent. The operator chose to ship a reviewed starting seed of 20 to 40 principles anyway. Keeping the `"from a book, no evidence from us yet"` label on seeded principles and tracking their `helpful` / `harmless` / `harmful` marks across runs is the mechanism that measures whether the seed helps in practice.

### Repository contract reminders for ticket writers

- Adding the `memory` module in `horch-core` and the `memory` command module in `horch` requires matching rows in the architecture documentation (`architecture_doc` tests enforce this).
- Adding a field to `Teammate` (if Open Question 5 chooses Option 1) requires updating the three exhaustive teammate tables in `horch-core`.
- Any edit to base teammate briefings must add a named incident/feature block in `golden_prompts` rather than overwriting frozen goldens (ADR 0123).
- Any new file under the Observatory UI directory must be registered in the embedded asset table (`ui_assets_serve_every_file`).
- No new crate dependencies may be added (`check-deps.sh`); `rusqlite`, `serde`, `serde_json`, `sha2`, `chrono`, and `uuid` are already in `horch-core`.
- No code comments (ADR 0004) and no dead code (ADR 0198).
- Do not add requirement-ID tables whose second column header is `Requirement` or `Check` until tests with matching lowercase prefixes exist, and never leave unresolved spec markers.
