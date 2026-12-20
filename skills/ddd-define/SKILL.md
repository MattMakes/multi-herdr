---
name: ddd-define
description: Use when asked for a Bounded Context Canvas, to "define the contexts", a context's purpose, ubiquitous language per context, business rules and decisions, inbound/outbound messages per collaborator, a C4 system context diagram, quality attributes or Quality Storming, or when continuing the DDD process after ddd-balance and DDD Gate 2. Step 8 of the 10-step ddd-* chain (understand, discover, decompose, strategize, connect, organise, balance, define, code, contracts). Reads the upstream JSON including balance.json and writes ddd/08-define/define.json, one bounded-context-canvas.md per context, system-context.md and a refined ddd/glossary.md, the contract ddd-code builds from. Runs in auto mode as a fleet worker task in 1 of 3 modes - context (1 bounded context, writes ddd/08-define/contexts/<ctx>.json), merge (assembles the partials) or single. The orchestrator runs the whole chain with ddd-orchestrate.
---

# ddd-define — Bounded Context Canvases, system context, quality attributes

DEFINE is where the design becomes a contract. The Starter Modelling Process says: "Define the roles and responsibilities of each bounded context … before committing to a design, make explicit decisions about the choices which can have a significant impact." For every bounded context in `decompose.json` this step writes one **Bounded Context Canvas (v5)** — purpose, classification, domain roles, inbound/outbound messages per collaborator, ubiquitous language, business decisions, assumptions, verification metrics, open questions — plus the **C4 level-1 system context** and the **quality attributes** that matter per context (light Quality Storming). Nearly everything on a canvas already exists upstream; the work here is to *assemble it faithfully*, add the judgement only this step can add, and make the gaps explicit so that `ddd-code` (step 09) or any human/coding agent can build or integrate with a context without re-deriving the design.

Chain position: reads steps 01–07, writes `ddd/08-define/`, refines `ddd/glossary.md`, consumed by `ddd-code` and `ddd-contracts`. Contract: `artifact-contract.md` §4.7 (inputs §4.2–4.6, glossary §5). Protocol: `modes.md`.

## Requirements

- Node.js 18 or newer, nothing to install. Every command is the one bundled CLI. Resolve it once: run `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs`. `ddd <cmd>` in this file means `node <that path> <cmd>` (`--help` on any command lists its flags). In a Codex pane, run `horch skills path` as its own standalone command first, then run `node <resolved path> <cmd>` as a separate command.
  Shared: `ddd init`, `ddd validate`, `ddd mark`, `ddd stamp`, `ddd review`, `ddd decision render`. This step's:
  - `ddd define prefill` — writes the per-context briefs (`08-define/.prefill/`) and, with `--write`, a draft `define.json` from the upstream JSON (deterministic; never invents). `--json` prints the facts and the draft to stdout instead.
  - `ddd define render` — lints `define.json` and renders the canvases, `system-context.md` and the glossary's per-context sections from it (one source of truth).
  - `ddd define check-context` and `ddd define merge` — the context fan-out (see Fleet execution modes).
- The shared contract (read-only):
  - `horch skills read ddd-orchestrate references/artifact-contract.md` — §1 layout, §3 envelope and `notes_for_downstream`, §4.2–4.6 the inputs, **§4.7 this step**, §5 glossary, §7 re-runs
  - `horch skills read ddd-orchestrate references/modes.md` — the facilitation protocol (§0–§4)
  - `horch skills read ddd-orchestrate references/pipeline.md` — the 10 steps, the 2 operator gates and the context fan-out
- Upstream artifacts: `decompose.json` and `connect.json` are required; `strategize.json`, `organise.json`, `balance.json`, `discover.json`, `understand.json`, `glossary.md` are used when present.
- References (read the one you need, when you need it): `references/canvas-guide.md` (section-by-section rules, good/bad examples, context-mapping labels, C4/Mermaid, canvas-as-agent-spec guidance), `references/domain-roles.md` (role table + quick heuristic), `references/quality-storming.md` (light quality storming, attribute vocabulary), `references/bounded-context-canvas.template.md`, `references/system-context.template.md`.
- You run as a fleet worker in auto mode. Never ask the operator directly: record questions in `open_questions[]` and unresolved architectural choices in `decisions[]`.

## Fleet execution modes

The task ticket names the mode. Other bounded-context workers can run at the same time as you, so keep to the files of your mode.

### `context` — 1 bounded context (`--context <ctx>`)

- Author only `<ddd-dir>/08-define/contexts/<ctx>.json` and, optionally, `<ddd-dir>/08-define/contexts/<ctx>.md` (your working notes for the merge task).
- Never edit `08-define/define.json`, `08-define/system-context.md`, a canvas Markdown, `ddd/glossary.md` or `manifest.json`. Never run `ddd define prefill --write`, `ddd define render`, `ddd stamp` or `ddd mark`: the merge task does.
- Start from the deterministic draft: `ddd define prefill <ddd-dir> --context <ctx> --json --mode auto --depth <depth>` prints `define.canvases[]`: take the canvas whose `context` is `<ctx>` (on a re-run the other canvases are listed too). It also writes the scaffolding briefs under `08-define/.prefill/` (deterministic, the same for every worker, removed by the merge task's render). Read your brief with `--print --context <ctx>`.
- The partial (schema `contexts/define-context`): `schema_version: 1`, `context: "<ctx>"`, `produced_at` (ISO UTC, now), `canvas` (the canvas object of Output rules, with `canvas.context` = `<ctx>` and `canvas_path` = `<ddd_dir>/08-define/<ctx>/bounded-context-canvas.md`), `quality_attributes[]` whose `context` is `<ctx>` or `system`, and the envelope lists `assumptions[]`, `open_questions[]`, `decisions[]`, `notes_for_downstream[]` (empty lists are allowed; optional `deprecated[]`).
- Envelope ids are merged across contexts by id: an id two contexts use with different content fails the merge. Prefix every id you create with the context, for example `A-<ctx>-1`, `Q-<ctx>-1`, `N-<ctx>-1`. A `decisions[]` id must match `D<n>`: use the decision id the ticket gives, or leave the call as an open question and a note for the merge task.
- Gate: `ddd define check-context <ddd-dir> --context <ctx>` prints `ok:` before `horch ledger finish`. It checks the schema, that `canvas.context` is `<ctx>`, every collaborator and message id against connect/discover/decompose, and the `quality_attributes[].context` values.

### `merge` — after every context task of step 08

1. `ddd define merge <ddd-dir>` assembles `08-define/contexts/*.json` deterministically into `08-define/define.json`. It fails on a missing or extra partial, a partial that fails `check-context`, two contexts that claim the same canvas, or an envelope id with 2 different contents. Fix the partial that causes it (a merge fix may edit any partial), then run it again.
2. Reconcile across contexts: every outbound message row of one canvas has the matching inbound row on the collaborator's canvas (same message id, same kind, same relationship pattern); one meaning per term per context, and a term two contexts define differently stays separate (a boundary); the `system` quality attributes are not duplicated.
3. Write `system_context_c4_mermaid` in `define.json` (the prefill draft has the block), then `ddd define render <ddd-dir>` renders the canvases, `08-define/system-context.md` and the glossary sections, and removes `.prefill/`. Fix `define.json` and re-run until the lint passes.
4. `ddd stamp <ddd-dir>/08-define/define.json`, then `ddd validate <ddd-dir> --step define` must show 0 errors, then `ddd mark --dir <ddd-dir> define done --mode auto` (`draft` when a blocking question remains). This is the order of single mode.

### `single` — 1 bounded context, or a sequential run

Run the whole Workflow below. Write `define.json` and the Markdown directly and pass `ddd validate <ddd-dir> --step define`.

## Inputs & outputs

Inputs (paths relative to the project root; `<ddd-dir>` defaults to `./ddd`): `ddd/03-decompose/decompose.json`, `ddd/05-connect/connect.json`, `ddd/04-strategize/strategize.json`, `ddd/06-organise/organise.json`, `ddd/07-balance/balance.json` (coupling verdicts and the remedies decided at DDD Gate 2), `ddd/02-discover/discover.json`, `ddd/glossary.md`, `ddd/01-understand/understand.json` (constraints → quality attributes), `ddd/manifest.json`.

Outputs (exact):
- `ddd/08-define/<context-id>/bounded-context-canvas.md` — one per bounded context in `decompose.json`, v5 layout.
- `ddd/08-define/system-context.md` — Mermaid `C4Context` diagram + parties, contexts/deployables, quality attributes table.
- `ddd/08-define/define.json` — contract §4.7 + envelope §3; `canvas_path` per canvas.
- `ddd/glossary.md` — refined: `## Shared` kept, one `## <Context> context` section per context.
- In `context` mode only: `ddd/08-define/contexts/<ctx>.json` (and optional `<ctx>.md`); the merge task produces the rest.
Then `ddd validate <ddd-dir> --step define` must pass and `ddd mark … define done` records it.

## Workflow

Announce at the start: "Using ddd-define (8/10) — auto mode, <mode> task, depth <depth>, workspace <absolute path>."

### 0. Resolve workspace, depth, predecessors (modes.md §0)

1. `<ddd-dir>` = the ticket's path > `ddd_dir` in `./ddd/manifest.json` > `./ddd`. Print the absolute path. No manifest → this step cannot start; record a blocking open question for the orchestrator and stop.
2. Mode: always `auto`; pass `--mode auto` wherever a command takes `--mode`. Depth from the ticket, else the manifest (`light|standard|deep`).
3. `ddd validate <ddd-dir> --status`. Read its `notes addressed to ddd-define from upstream:` block (contract §3) and apply those notes; never re-emit one you merely pass through — only a sharpened or overruled note, citing its id.
   - `decompose.json` or `connect.json` missing → do not run the predecessor yourself: bootstrap from the project docs, record a `low`-confidence assumption that the predecessor was skipped and a blocking open question asking the orchestrator to run it.
   - A predecessor is `stale` → proceed and log an assumption.
   - `08-define/define.json` already exists → this is a re-run: the pre-fill merges (see Method).
4. Read `07-balance/balance.json` when present. Each remedy decided at DDD Gate 2 is settled: apply it, never re-decide it. An `unbalanced` integration that the operator accepted becomes an assumption on both canvases and a verification metric or quality attribute that watches it.

### 1. Gather

1. Pre-fill (`single` mode; in `context` mode use the `--json` call of Fleet execution modes instead):
   ```bash
   ddd define prefill <ddd-dir> --write --mode auto --depth <depth>
   ```
   It writes `08-define/define.json` as a draft — deterministic fields filled (classification, team/deployable, inbound/outbound grouped by collaborator with the relationship pattern, `via` from the flow step or else from the relationship's integration decision, responses folded into their request row, terms, policy drafts, the upstream assumptions/questions that *name* the context, a `C4Context` block), judgement fields marked `TODO`/`[draft …]` — and the **briefs** to `08-define/.prefill/`: `system.md` (system facts, C4 block, the pre-fill's own envelope entries) plus one `<context>.md` per context. That folder is scaffolding (the full render removes it); nothing is written outside `<ddd-dir>`; stdout is a one-screen index. Read `system.md`, then one context brief at a time — core first — while you draft that canvas (`--print --context <id>` echoes one to stdout). The pre-fill's own guesses are already envelope assumptions cited on the canvases they apply to (`[define A1] …`); its findings for step 09 are `notes_for_downstream` addressed to `code`, not questions.
   Then (`single` and `merge` mode) `ddd mark --dir <ddd-dir> define draft --mode auto`:
   it draws `<ddd-dir>/diagrams/c4-context.png` from the pre-filled draft (and rebuilds the review page). Read it before you settle a context's collaborators — a collaborator the C4 block lacks, or an arrow the wrong way round, shows at a glance. `ddd review <ddd-dir>` redraws it on demand after later edits.
2. Project knowledge (modes.md §1): `manifest.sources`, `README*`, `CONTEXT.md`, `docs/`, ADRs, schemas, and for brownfield the code's module names — evidence for vocabulary and rules.
3. **Checkpoint 1 — inputs check** (a status line, never a question): what you read, N contexts (which are core), deployables/teams, prefill warnings (missing relationships, guessed labels), anything contradictory. A contradiction becomes an `open_questions[]` entry. A prefill note that a query's "message direction is the other way" means decompose lists the asker upstream of the answerer; the answering context is the supplier (contract §4.5, "Query direction") — record the question for `ddd-decompose`, never flip the message.

### 2. Draft the judgement fields — core contexts first

Edit the canvas in place (`define.json` in `single` mode, `contexts/<ctx>.json` in `context` mode; keep every pre-filled field unless it is wrong; keep ids). For more than a handful of edits, a short `node -e` snippet that loads the file, sets the fields and writes it back with `JSON.stringify(doc, null, 2) + "\n"` is less error-prone than hand-editing JSON. Per canvas, with `references/canvas-guide.md` open:

1. **purpose** — 2–4 sentences, business language: what it decides/provides → for whom → so that (goal id) → what it does *not* own (which neighbour does). No technology.
2. **strategic_classification.business_model** — confirm or change the suggestion (revenue-generator / engagement-creator / compliance-enforcer / cost-reducer). `domain` and `evolution` come from strategize — do not re-decide; disagree via an open question.
3. **domain_roles** (1–2 from `references/domain-roles.md`) + **domain_roles_rationale** from the facts (aggregates, who commands it, external systems, policies).
4. **business_decisions** — rewrite every `[draft from policy …]` as a decision; add the invariants hiding in hotspots, aggregate candidates, read models and regulatory constraints. Condition → outcome, testable, numbers where a threshold exists (assumption if guessed).
5. **ubiquitous_language** — define every `TODO` term; add the nouns of its events/commands if missing; keep `avoid` lists; conflicting meanings across contexts stay separate (a boundary).
6. **verification_metrics** — 2–4: at least one business metric tied to a goal and one structural metric ("does the boundary hold?").
7. **assumptions** / **open_questions** — carried ones stay (they are prefixed `[step id]`). Each new one gets an envelope entry (`assumptions[] {id, text, confidence}` / `open_questions[] {id, text, blocking, owner}`; ids continue `A<n>`/`Q<n>` in `single` mode and carry the context prefix in `context` mode) and a canvas-level string that cites it: `"[define A3] one system-wide weekly cut-off"`. A finding step 09 must act on that nobody has to answer (an integration style to pick, a provisional relationship) is a `notes_for_downstream[]` entry `{id, text, for: ["code"], kind}` instead of a question.
8. **quality_attributes** (top-level) — `references/quality-storming.md`: core contexts get 2–4 rows with a concrete scenario; others per depth. Priority tied to goals/constraints.
9. Missing collaboration? (an event whose actor is an external system, an `existing_systems` entry with `will: integrate` and no message, a query a flow obviously needs) → add it to inbound/outbound using an **existing** message id, add an assumption, add an open question for `ddd-connect`, and (in `single` or `merge` mode) add the party + `Rel` line to `system_context_c4_mermaid`; in `context` mode, add a note for the merge task instead.
10. A read model a decision or command relies on that discover lacks → canvas `read_models: [{name, informs, note}]` (additive; the renderer lists it next to discover's).

Lint as you go: `ddd define render <ddd-dir> --check-only` (`single` and `merge`), `ddd define check-context <ddd-dir> --context <ctx>` (`context`).

### 3. Log every guess (modes.md §3) — no questions

Print the checkpoints as short status lines and proceed: per context the four judgement parts (purpose, roles, decisions, metrics); then the quality attributes; then the final list of assumptions, open questions and files you will write. Every heuristic goes into `assumptions[]` with a confidence (business model, roles, external-system relationship label, guessed thresholds, any collaboration you added); every question you would have asked goes into `open_questions[]` with `blocking: true|false` (blocking = you could not pick a defensible default: the answer would move a boundary, change a message contract, or set a legal/financial rule that has no safe fallback). Typical candidates: the rule hiding in a hotspot ("if the charge fails: retry 3 days / skip the week / block the subscription?"), the business model, the relationship label for an external system (conform vs anticorruption layer), a metric target. Conservative defaults: keep the strategize classification; `conformist` toward external systems unless the context is core (then `anticorruption-layer`); one role per context unless two are obvious; a manual policy stays a decision made by a person; a hotspot becomes a decision **and** an open question.

### 4. Write, validate, mark (`single` and `merge`; modes.md §4)

```bash
ddd define render <ddd-dir>          # lint + canvases + system-context.md + glossary sections; removes .prefill/
ddd stamp <ddd-dir>/08-define/define.json   # produced_at = now (render never touches define.json)
ddd validate <ddd-dir> --step define        # gate = its `validated define: N error(s), M warning(s)` line
ddd mark --dir <ddd-dir> define done --mode auto   # artifacts + open-question count derived
```

- `ddd define render` refuses to render while a judgement field is still `TODO`/`[draft …]`, a core context has no quality attribute, a role is outside the enum, a message id is unknown, a message row has kind `response` (fold it into its request), two terms are the same word, a term is only "aggregate candidate …", or the C4 block does not round-trip — fix `define.json` and re-run. It skips a Markdown file whose generated marker was removed (hand edits) unless `--force`.
- `ddd validate`: the gate is its `validated define:` line; the status table and the `notes addressed to ddd-code` block after it are for step 09. Errors → fix; warnings go into the summary. On a re-run, the `code` step showing `stale` is expected (it must be re-run after this).
- Read the rendered glossary once: `## Shared` is kept (a term two contexts define differently gets "_(meaning differs by context — see below)_" appended, the definition stays); per-context sections are regenerated from `canvases[].ubiquitous_language`, with terms that differ from Shared marked as boundaries. Never delete a Shared term here — narrow it in its context section.
- `ddd mark … define draft` instead of `done` when a blocking question remains.
- **Closing summary** (a reader who sees only this message can act): absolute paths written; contexts with their roles and business model; the 3–6 most important findings (e.g. "billing is a gateway with two guessed rules — H1 is blocking"; "Box means two things — kept separate"); quality attributes recorded per context; open questions (blocking first); validator result; next: `ddd-code` (step 09), which the orchestrator queues. In `context` mode the summary names the partial, the `check-context` result and the notes for the merge task.

## Method

Fill each canvas **from upstream data, not from imagination** — the brief tells you where each fact comes from; `references/canvas-guide.md` has the full rules and examples. The essentials:

| Canvas section | Source | Rule |
|---|---|---|
| Purpose | subdomain descriptions + rationale, capabilities, goals via actors | decides/provides → for whom → goal → not-owned |
| Strategic classification | strategize type/evolution; business model = judgement | never re-classify here; open question instead |
| Domain roles | aggregates, commanding actors, external systems, policies | 1–2 roles, justified; ≥3 = boundary smell |
| Inbound / outbound | connect messages + flows, decompose relationships, discover commands/policies | grouped by collaborator; ids must exist; persons = `user-interaction`; a response is `response:` on its request row, never a row |
| Ubiquitous language | glossary Shared + decompose `terms[]` + discover glossary + aggregate nouns | one meaning per term per context; keep `avoid`; conflicts stay separate |
| Business decisions | policies (then-commands owned here), hotspots, aggregates, read models, constraints | decision with condition → outcome; testable; top 3 first |
| Assumptions / open questions | upstream items that name the context (id, terms, aggregates) + this step's own | auto mode: never empty |
| Verification metrics | goals' metrics + structural boundary metrics + accepted balance findings | one business + one structural, with thresholds |
| Quality attributes | constraints, at-least-once messages, external calls, core invariants | 2–4 per core context, each with a scenario |
| Owning team / deployable | organise teams + deployables | header of the canvas; shared deployable ⇒ in-process is available |

Good vs bad, the two that matter most:

- Purpose — bad: "Handles subscription CRUD, menu selection and pause/cancel endpoints; publishes to Kafka." Good: "Subscriptions owns a household's standing weekly order — active, paused or cancelled — and which recipes are locked in for a week, so a subscriber can choose meals in under two minutes and keep subscribing (G1). It does not charge (Billing) or pack (Fulfilment); it only tells them a week's choice is final."
- Business decision — bad: "Handle payment failures." / "Whenever meals chosen → charge week."
  Good: "If the weekly charge fails, the box is not released for packing and the subscriber is notified; retry daily for 3 days, then skip the week (assumption A3, open question Q2)."

Depth scaling: **light** — all canvases with short sections (purpose 2 sentences, top-3 decisions, 2 metrics), C4, quality attributes for the core context(s) only. **standard** — full canvases, 2–4 quality attributes per core context, 1–2 for supporting contexts with an external partner or a regulatory constraint, and one row for a *generic* context whose external partner is on the critical path of a core flow (the payment provider: availability/idempotency/timeout — the lint reminds you). **deep** — quality attributes for every context plus `model_traits` notes on each canvas (draft vs executed semantics, consistency needs, data ownership).

Re-runs (contract §7): `ddd define prefill --write` merges — judgement fields you wrote are kept, deterministic fields refreshed, contexts that disappeared move to `deprecated`. Use `--context <id> …` to re-do a subset (e.g. one team's contexts); `ddd define render --context` renders only those. Ids never change. In a fan-out re-run, the merge starts from the existing `define.json` and replaces only the canvases of the partials.

Where to spend judgement: the pre-filled facts are reliable; purpose, decisions and quality attributes are where a wrong guess costs the most — and where a human reviewer should look first.

## Output rules

`define.json` — envelope (§3): `schema_version: 1`, `step: "define"`, `produced_by: "ddd-define"`, `produced_at` (now, ISO UTC — it must be newer than `organise.json`), `mode`, `depth`, `inputs` (the files actually read), `assumptions[] {id, text, confidence}`, `open_questions[] {id, text, blocking, owner}`, optional `notes_for_downstream[] {id, text, for, kind}` (findings for `code`; pass-through upstream notes are never re-emitted). Step keys (§4.7):
- `canvases[]` — one per bounded context id in `decompose.json`, required keys `context, purpose, strategic_classification {domain, business_model, evolution}, domain_roles[], inbound[], outbound[], ubiquitous_language[] {term, definition}, business_decisions[], assumptions[], verification_metrics[], open_questions[], canvas_path`.
  - `canvas_path` is exactly `<ddd_dir>/08-define/<context-id>/bounded-context-canvas.md`.
  - `inbound[]/outbound[]` = `{collaborator, relationship, messages[] {id, kind}}`; every `id` exists in `connect.messages[]` or `discover.events[]/commands[]`; `collaborator` is a bounded context, actor or external-system id; `relationship` is a context-mapping pattern, `user-interaction` for persons.
  - Enums: `domain` core|supporting|generic (must match strategize); `business_model` revenue-generator|engagement-creator|compliance-enforcer|cost-reducer; `evolution` genesis|custom|product|commodity; `domain_roles` from the contract list (see `references/domain-roles.md`); message `kind` command|event|query (a response is folded into its request message as `response {id, name, payload}`, never a row of its own).
  - Extra keys the renderer uses (allowed by the contract): `name`, `domain_roles_rationale` (required by the lint), `owning_team`, `deployable`, `subdomains`, `implementation_pattern`, `model_traits[]`, `read_models[] {name, informs, note}` (additive to discover's), and per message `name`, `via`, `sync`, `delivery`, `payload[]`, `response`.
- `system_context_c4_mermaid` — a Mermaid `C4Context` block: one `System` (alias = the manifest project slug), `Person`s/`System_Ext`s with aliases derived from ids, one `Rel` per party and direction (producer → consumer) listing message names; responses are not drawn; labels keep digits and punctuation, dashes become `-`, no `"` inside; the lint checks the block round-trips.
- `quality_attributes[]` — `{context, attribute, requirement, priority high|medium|low, scenario}`; at least one for every core context; `context` is a bounded context id (or `system`).

Markdown — canvases and `system-context.md` are rendered by `ddd define render` from `define.json` (v5 layout, template in `references/`), each with a generated-marker comment; hand-write them only if the renderer is unavailable, then keep the JSON identical. `glossary.md`: `## Shared` untouched, one `## <Name> context` section per context, `**Term** — definition. _Avoid_: …` lines.

Never: invent message ids or collaborators; re-classify a subdomain; re-decide a DDD Gate 2 remedy; unify two meanings of a word; leave a `TODO` in a shipped canvas; hand-edit manifest statuses; write outside `<ddd-dir>`; in `context` mode, write any file of another context or of the merge task.

## Pictures and hard decisions

**Read the diagram before you decide.** Every `ddd mark` rebuilds `<ddd-dir>/review.html` and `<ddd-dir>/diagrams/` (SVG always, PNG when a local Chrome is found); `ddd review <ddd-dir>` rebuilds them on demand and `--relayout` drops the remembered layout. The draft mark in Workflow §1 draws `<ddd-dir>/diagrams/c4-context.png` as soon as the pre-filled JSON exists (`aggregates-<context>.png` arrives with step 09); Read it before you settle a context's purpose, collaborators and rules: the Read tool renders PNG, not SVG, and it is the same picture the human reviewer sees. No PNG means no Chrome was found; the SVG is still on the page and the JSON is still the truth. In `context` mode, Read the PNG when it already exists; do not run `ddd mark` to draw it.

**Record hard calls as `decisions[]`** (contract §3; full mechanics in modes.md §3b). Whenever you reach a call two competent people could dispute, or an architectural choice you cannot settle from the inputs, do not ask the operator. Record an open entry in `decisions[]` (of `define.json`, or of your partial in `context` mode): every option weighed (`summary`, `pros`, `cons`, `risks`), and no `chosen`. The orchestrator then puts a decision analysis into the ticket of the next dependent task. Add a conservative assumption or a non-blocking open question so the step can continue. Open decisions lead the review page's worklist. When you settle a call yourself, add `chosen`, `confidence`, `rationale`, `would_flip_if`, `made_by: "step"` and `records` pointing at the assumption or blocking open question it produced. For an ownership or boundary decision (which context owns a rule, a term or a message), draw the options first: write one diagram spec per option at `<ddd-dir>/08-define/decisions/<Did>-<opt>.json` (format `ddd-diagram-spec`), point `options[].diagram` at it, run `ddd decision render <ddd-dir> <Did>` (`<step>:<Did>` when another step reuses the id) and Read `<ddd-dir>/diagrams/decisions/<Did>.png` before choosing. In `context` mode, write no option spec and run no `ddd decision render`: describe each option in words in the entry, and the merge task draws them.

## Self-review checklist

Before `ddd mark` (or, in `context` mode, before `horch ledger finish`):
- [ ] `plain_words` written last, from the finished artifact: `what` / `decided` / `assumed` / `riskiest`, in words someone outside the domain can check and argue with (modes.md §4). If a reader cannot follow it, they cannot catch what this step got wrong
- [ ] One canvas per bounded context in `decompose.json`; `canvas_path` exact and the file exists (`context` mode: one canvas, for `<ctx>`, path exact).
- [ ] Every purpose names what the context decides, for whom, the goal, and what it does not own.
- [ ] `domain` matches strategize; business model chosen and justified in an assumption if guessed.
- [ ] 1–2 domain roles per context with a rationale grounded in the facts.
- [ ] Inbound/outbound: every message id from connect/discover; grouped by collaborator; relationship pattern named; responses on their request row; nothing invented; `merge`: inbound and outbound rows agree across canvases.
- [ ] Every business decision is a decision (condition → outcome), not a process step or a vague rule; hotspots turned into a decision + question.
- [ ] Every DDD Gate 2 remedy from `balance.json` is applied, and accepted findings are watched by a metric or quality attribute.
- [ ] Language: every term has one definition here; conflicting meanings recorded per context, not unified; `avoid` lists kept.
- [ ] 2–4 verification metrics per context, at least one business and one structural, with thresholds.
- [ ] Quality attributes per depth, each with a concrete scenario; competing criteria surfaced as questions.
- [ ] Assumptions/open questions: upstream ones carried; every heuristic logged; blocking ones flagged.
- [ ] `system-context.md`: one system box, every person/external system on a canvas appears in the diagram, C4 lint clean.
- [ ] `single`/`merge`: `ddd define render` lint OK, `ddd stamp` run, `ddd validate --step define` gate line read (warnings noted), `ddd mark` run, summary names `ddd-code`. `context`: `ddd define check-context` prints `ok:`.
- [ ] The step's diagram PNG (when it existed) was Read before the deciding call; every hard call is a `decisions[]` entry with all its options, and the ones whose options differ in shape have option specs rendered with `ddd decision render`.

## Next step hand-off

`ddd-code` (step 09) reads each `bounded-context-canvas.md` and `define.json` to design aggregates (from business decisions and aggregate candidates, domain-model contexts only), ports and adapters (from inbound/outbound per collaborator), modules per deployable, tests from the decisions and quality attributes, and the implementation plan. The orchestrator queues it as the next fan-out. Say in the summary: "Next: ddd-code (step 09); review the canvases' business decisions and quality attributes first — that is where a wrong guess costs the most." Do not start designing aggregates yourself.
