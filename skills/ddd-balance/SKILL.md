---
name: ddd-balance
description: Use when a DDD run reaches step 07 (Run 1, after organise) or the final pass after step 10 (Run 2), or when asked whether coupling between bounded contexts is balanced on strength, distance and volatility, or how to enforce context boundaries in code.
---

# ddd-balance: rate every cross-context integration for balance

Step 07 of the `ddd-*` chain (`understand → discover → decompose → strategize → connect → organise → balance → define → code → contracts`). It rates each integration between bounded contexts on 3 dimensions and gives a verdict. The model is Vlad Khononov's balanced coupling (https://coupling.dev). This text is this repository's own summary of it.

The step runs 2 times:

- Run 1 (design pass): after `organise`, before DDD Gate 2. It writes `07-balance/balance.json` and `balance.md`.
- Run 2 (final pass): after step 10 `contracts`, before hand-off. It writes `07-balance/balance-final.json` and `balance-final.md`, and adds the enforcement plan to Slice 0 of `09-code/implementation-plan.md`.

Read `references/balanced-coupling-model.md` before you rate anything. Read `references/enforcement-tools.md` in Run 2.

## Requirements

- Node.js 18 or newer. Resolve the CLI once: `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs`. In this file, `ddd <cmd>` means `node <that path> <cmd>`. In a Codex pane, run `horch skills path` as its own command first, then run `node <path> ...` as a separate command.
- Read the shared contract once per session: `horch skills read ddd-orchestrate references/artifact-contract.md` (§3 envelope, §4.6a balance).
- You run as a fleet worker in auto mode. Never ask the operator. Put questions in `open_questions[]` and unresolved choices in open `decisions[]`.
- Use absolute paths for `<ddd-dir>` in every command.

## The model in 1 screen

| Dimension | Values (score) | High when |
|---|---|---|
| Integration strength | `intrusive` (4), `functional` (3), `model` (2), `contract` (1) | anything above `contract` |
| Distance | `same-module` (1), `other-module` (2), `other-deployable` (3), `other-team` (4) | `deployable_count >= 2`: `other-deployable` or `other-team`. `deployable_count <= 1`: `other-module` and above |
| Volatility | `high` (3), `low` (2 or 1) | the most demanding subdomain of the context is core |

Volatility scores come from the subdomain type: core 3, supporting 2, generic 1. A context with several subdomains takes the most demanding one. Your judgment overrides the default in 2 cases:

- Generic-subdomain implementation volatility: a generic capability whose provider or vendor API changes often is volatile.
- Accidental involatility: a legacy part that nobody changes because change is risky is not low volatility. Rate it `high`.

Rules (https://coupling.dev/posts/core-concepts/balance/):

- `MODULARITY = STRENGTH XOR DISTANCE`
- `BALANCE = (STRENGTH XOR DISTANCE) OR NOT VOLATILITY`
- `COMPLEXITY = STRENGTH AND DISTANCE` (global complexity). Weak strength at short distance is low cohesion: unrelated parts sit together and drift toward a big ball of mud.
- `score = strength_score * distance_score * volatility_score`. This is a ranking heuristic of this repository, not a published formula. Use it only to order findings.

Verdicts, as `ddd balance check` computes them:

- `unbalanced`: strength high, distance high, volatility `high`. It needs 1 `remedy`, 1 note in `notes_for_downstream` for the owner step, and 1 open `decisions[]` entry for DDD Gate 2.
- `low-cohesion`: strength not high and distance not high. With volatility `high` it needs a remedy, an owner note and an open decision. With volatility `low` it needs only a `note_id` that names a note of kind `risk` for `decompose` or `organise`.
- `balanced`: every other case. When strength and distance are both high and volatility is `low`, `volatility_evidence` must rule out accidental involatility and generic-provider volatility in words.

Remedies and owners: `lower-strength` → `connect` (decision kind `integration`), `lower-distance` → `organise` (`topology`), `merge-or-split` → `decompose` (`boundary`). A low-cohesion remedy must target `decompose` or `organise`. Decisions stay open: never set `chosen`.

## Conflict rules

The balance rule is the final arbiter. The thresholds of earlier steps stay in place as smells. Details and reasons are in `references/balanced-coupling-model.md`.

1. Sync chains: `connect` flags chains of 3 or more hops or contexts. You flag any cross-context synchronous call depth above 1 when the integration is unbalanced.
2. A one-off cross-schema query is a tolerated exception upstream. You rate it `intrusive` and fail it whenever it is unbalanced.
3. In-process integration events in 1 deployable are allowed upstream. You still rate strength, distance under the 1-deployable threshold, and volatility.
4. Context-map order: before you accept any cross-boundary coupling, ask first if the integration is needed at all (Separate Ways).

## Run 1: design pass

1. Draft: `mkdir -p <ddd-dir>/07-balance`, then `ddd balance draft <ddd-dir> --out <ddd-dir>/07-balance/balance.json`. The draft holds 1 integration per `decompose` relationship, per open `connect` coupling concern and per context-to-external-system message pair. It fills distance, `distance_threshold`, default volatility and default strength, with `strength_confirmed: false`.
2. Confirm each integration. Read `03-decompose/decompose.json`, `04-strategize/strategize.json`, `05-connect/connect.json` and `06-organise/organise.json`. For every entry, confirm or override `strength` and `volatility` with concrete evidence that names the artifact and the id. Look for:
   - hidden model coupling: a foreign aggregate or entity in a message;
   - functional coupling: a shared rule, a multi-context transaction, a required call order;
   - intrusive coupling: a shared table, a `via: "db"` step, a cross-schema read;
   - generic-provider volatility and accidental involatility.
   Set `strength_confirmed: true` on each entry.
3. Recompute every changed entry: the scores, `distance_high`, `verdict` and `score`. Take `verdict` from the rules under "Verdicts", never from `score`. `score` only orders the table. Then fix the follow-ups so each one matches the new verdict. Add a remedy, a note `N<n>` and a decision `D<n>` where one is now needed. Remove those that no longer apply. Choose the remedy action that fits the evidence. The draft always proposes `lower-strength` for `unbalanced` and `merge-or-split` for volatile `low-cohesion`.
4. Fill `plain_words` (`what`, `decided`, `assumed`, `riskiest`). Replace each `TODO`.
5. Write `07-balance/balance.md`: a table of every integration with its 3 ratings, verdict and score, highest score first. Then 1 section per finding with its evidence, remedy and owner step, the conflict rules that applied, and the open decisions. `ddd review` shows the same findings in the Coupling Balance table of `review.html`.
6. Check and mark:
   - `ddd balance check <ddd-dir>` must report 0 errors. Warnings list the low-volatility low-cohesion entries.
   - `ddd mark --dir <ddd-dir> balance done`
   - `ddd validate <ddd-dir> --step balance`

## Run 2: final pass

1. Draft: `ddd balance final <ddd-dir> --draft --out <ddd-dir>/07-balance/balance-final.json`. It copies the Run 1 integrations with `strength_confirmed: false`, adds 1 integration per collaboration that `08-define/define.json` added, and lists `sources[]`: gateways (ACL and conformist ports) from `09-code/code.json`, shared packages (shared kernels, `hosts_runtime_of`), and contract response shapes from `10-contracts/contracts.json`.
2. Confirm each integration again with the evidence from `define`, `code` and `contracts`, as in Run 1 step 2. Set `strength_confirmed: true`. Run 2 accepts no `unbalanced` entry.
3. Check every payload schema in `10-contracts/contracts.json` for a leaked foreign domain type: an entity, aggregate, value object or internal domain event of another context, or an own entity or aggregate published as a contract type. A shared kernel pair is allowed. `ddd balance final` runs the same scan on `$ref`, `title`, `x-type` and `x-domain-type`. If you find a leak, do not hide it and do not edit the contracts. Record it in `balance-final.md`. The check then exits 1, and the orchestrator stops the run and escalates to the operator.
4. Edit Slice 0 of `09-code/implementation-plan.md`. Add 1 architecture fitness test line per boundary: each `decompose` relationship, with the boundaries of `06-organise` deployables. Each line holds the word "test" and the relationship id, or both context ids. Name the tool for the target stack from `references/enforcement-tools.md`. State the frozen baseline rule in these words: record a frozen baseline of existing violations, commit it, fail CI only on new violations, and keep the baseline shrink-only.
5. Write `07-balance/balance-final.json` and `07-balance/balance-final.md`. The Markdown shows the Run 1 to Run 2 change per integration, the leak scan result and the Slice 0 tests.
6. Never edit `07-balance/balance.json`. Never run `ddd mark ... balance done` in Run 2. Never change step 07's `produced_at`. Steps 08 to 10 then stay `done`.
7. `ddd balance final <ddd-dir>` must exit 0.

## Facts to state correctly

- Published Language is an upstream/downstream relationship: the upstream defines the language. It is not free of coupling.
- Microsoft's .NET microservices guide: domain events can be synchronous or asynchronous inside 1 process. Integration events are always asynchronous and are published only after the transaction commits (transactional outbox, idempotent consumer inbox). The guide advises against a shared integration-events library across microservices.
- 1 physical database with 1 schema per context, each with its own credentials and grants, is acceptable (microservices.io, Database per Service). A table that 2 contexts share is intrusive coupling.

## References

- `references/balanced-coupling-model.md`: the 3 dimensions in depth, the rules, the verdict policy, the conflict rules, worked examples.
- `references/enforcement-tools.md`: the frozen baseline workflow and the boundary tools per stack, for Run 2 step 4.
