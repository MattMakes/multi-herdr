# The ten steps — inputs, outputs, and what "good" looks like

> **CLI:** every `ddd <cmd>` below is the one bundled Node CLI. Resolve its path once with
> `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs`, then run
> `node <that path> <cmd>`. Read the other references with
> `horch skills read ddd-orchestrate references/<file>.md`.

All paths are relative to the project root; the workspace is `ddd/` unless the manifest says otherwise.
Full field-level contract: `references/artifact-contract.md`.

| # | Persona | Reads | Writes | Good looks like |
|---|---|---|---|---|
| 1 | `ddd-understand` | repo docs, the brief | `manifest.json`, `01-understand/understand.{md,json}` | Goals with metrics; actors whose behaviour must change; capabilities (not features) with an evolution stage; constraints, non-goals, existing systems; a stated `scale_target`. |
| 2 | `ddd-discover` | `understand.json`, docs | `02-discover/event-storm.{md,json}`, seeds `glossary.md` | Past-tense business events on a timeline by phase; commands with actors; policies "whenever X then Y"; hotspots recorded not resolved; pivotal events marked; 2–4 scenarios. |
| 3 | `ddd-decompose` | `discover.json`, `understand.json` | `03-decompose/subdomains.md`, `decompose.json` | Every event/command owned by exactly one context; boundaries justified by language/pivotal events/actors, not tables; Independent Service Heuristics verdicts; a context map with named relationship patterns. |
| 4 | `ddd-strategize` | `decompose.json`, `understand.json` | `04-strategize/core-domain-chart.{md,json}` | Core is the minority; each classification tied to a goal; build/buy per subdomain; implementation pattern per subdomain (transaction script … event-sourced). |
| — | DDD Gate 1 | `review.html` | — | The orchestrator stops for the operator before step 5. |
| 5 | `ddd-connect` | `decompose`, `strategize`, `discover` | `05-connect/message-flows.{md,json}` | 3–7 scenarios as numbered message flows; message catalogue reusing discover ids; one integration decision per relationship; coupling concerns named. |
| 6 | `ddd-organise` | `decompose`, `connect`, `strategize`, manifest | `06-organise/team-topology.{md,json}` | Every context owned by one team and in one deployable; modular monolith unless a stated reason; deployable count checked against `scale_target` with "why not fewer / more". |
| 7 | `ddd-balance` | `decompose`, `strategize`, `connect`, `organise` | `07-balance/balance.{md,json}` | Every cross-context integration rated on strength, distance and volatility; a verdict per integration (`balanced`, `unbalanced`, `low-cohesion`); one remedy and owner step per unbalanced finding, with a note for that step and an open decision. |
| — | DDD Gate 2 | `review.html` | — | The orchestrator stops for the operator before step 8. |
| 8 | `ddd-define` | everything above, `glossary.md` | `08-define/<ctx>/bounded-context-canvas.md`, `system-context.md`, `define.json`, refines `glossary.md` | One faithful canvas per context assembled from upstream data; business decisions as decisions; verification metrics; C4 context; quality attributes for the core. |
| 9 | `ddd-code` | `define`, `strategize`, `connect`, `organise`, `discover` | `09-code/<ctx>/design.md`, aggregate canvases, `implementation-plan.md`, `code.json` | Aggregates only where the pattern is a domain model; true invariants only; ports/adapters per context; module paths aligned to deployables; core-first vertical-slice plan; no source scaffolding unless asked. |
| 10 | `ddd-contracts` | `connect`, `define` (+ organise, decompose, discover, glossary) | `10-contracts/contracts.{json,md}`, `schemas/*.schema.json`, `examples/*.json` | One entry per cross-party message: payload schema, an example that validates against it, owners/consumers, delivery + idempotency, and the producer's business rules as `semantics`; external-system messages marked `inherited`. |
| 7 (Run 2) | `ddd-balance` | `07-balance/balance.json`, `define`, `code`, `contracts` | `07-balance/balance-final.{md,json}`, Slice 0 of `09-code/implementation-plan.md` | No contract payload carries another context's domain type; one architecture fitness test per boundary with a frozen-baseline, shrink-only rule. Run 2 leaves step 7's `produced_at` as it is, so steps 8–10 stay `done`. |

## Context fan-out (steps 8, 9, 10)

Steps 8, 9 and 10 run one task per bounded context, then one merge task. A context task writes only
`<NN-step>/contexts/<ctx>.json` (and optionally `<ctx>.md`) and passes
`ddd <step> check-context <ddd-dir> --context <ctx>`. The merge task, blocked by every context task of
that step, runs `ddd <step> merge <ddd-dir>`, finishes the step Markdown, runs
`ddd mark --dir <ddd-dir> <step> done` and passes `ddd validate <ddd-dir> --step <step>`.
`ddd validate` accepts the `contexts/` folder inside `08-define/`, `09-code/` and `10-contracts/`.

## What travels between steps

Only JSON travels. Each step reads its predecessor's `<step>.json`, the glossary, and every `notes_for_downstream[]` entry in earlier artifacts whose `for` names it (language conflicts, fixed process order, ownerless records, decisions already taken). Step 7 is the one exception to "earlier": a balance finding addresses its note to the owner step (`decompose`, `connect` or `organise`), and that note shows once the owner step is stale. `ddd validate --status` prints the notes addressed to every step still to run, so the orchestrator puts them into the step's ticket verbatim. Prose in the Markdown artifacts is for humans and does not reach the next step.

## Gate commands

```bash
ddd validate ddd --status          # table + next step (+ upstream notes; --no-notes to skip)
ddd validate ddd --step <step>     # gate one hop
ddd validate ddd --strict          # warnings fail too
ddd mark --dir ddd <step> skipped --note "…"
ddd review ddd                     # rebuild ddd/review.html and ddd/diagrams/ on demand
```

Node 18 or newer runs all of them; there is nothing to install.

## Re-running

Re-run a step → its `produced_at` moves forward → `ddd validate` marks every later step `stale` (it compares each step against the newest of all earlier steps) → run them again in order. Ids are stable across re-runs (contract §7), so downstream artifacts usually need only small edits. A hand edit must be followed by `ddd stamp <file>` or nothing goes stale. Every `ddd mark` rebuilds the review page and the diagrams, so the page always shows the run as it is.
