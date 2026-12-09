# The balanced-coupling model, as `ddd-balance` applies it

Source of the model: Vlad Khononov, https://coupling.dev. This file is this repository's own explanation. It adds the rating rules and thresholds that the `ddd balance` CLI enforces. Where a rule is a repository choice and not part of the published model, this file says so.

## 1. Why 3 dimensions

Coupling is not bad by itself. 2 parts of a system must share some knowledge to work together. The question is how much knowledge they share, how far apart they are, and how often the shared knowledge changes. A design is in trouble when much knowledge crosses a long distance and that knowledge changes often. Each change then needs coordinated work in places that are hard to change together.

## 2. Integration strength

Integration strength measures how much knowledge one side must have about the other. Rate the strongest form that you can find evidence for.

| Level | Score | What crosses the boundary | Typical evidence in the artifacts |
|---|---|---|---|
| `intrusive` | 4 | Private internals: private tables, internal state, non-public configuration, reflection on private members | a `via: "db"` step in `connect.json`, a shared table, a cross-schema query, a `shared-db` mechanism |
| `functional` | 3 | Business knowledge: a rule implemented on both sides, a transaction over several components, an order of calls that must hold | a `partnership` pattern, a `distributed-transaction` concern, a policy duplicated in 2 contexts, a saga with no compensation owner |
| `model` | 2 | The domain model of one side: its entities, aggregates or value objects are used by the other side | a `conformist` or `shared-kernel` pattern, a message whose payload is a foreign aggregate |
| `contract` | 1 | Only a model made for the integration: a versioned DTO, message or API that hides the internal model | an `anticorruption-layer`, `open-host-service` or `published-language` boundary with integration-specific types |

The draft maps context-map patterns to a default strength. Treat that default as a guess:

- A `customer-supplier` relationship drafts as `contract`. If the supplier sends its own entities, it is `model`.
- A `published-language` relationship drafts as `contract`. It is upstream/downstream: the upstream defines the language and the downstream follows it. The pattern lowers strength only when the language is a real integration model and not the upstream's domain model renamed.
- A `shared-kernel` drafts as `model`. If the kernel carries business rules that both sides execute, rate it `functional`.

Inside 1 level, connascence gives a finer comparison (https://coupling.dev/posts/dimensions-of-coupling/integration-strength/). Static connascence (name, type, meaning, algorithm, position) compares degrees within contract and model coupling. Dynamic connascence (execution order, timing, value, identity) compares degrees of functional coupling. Use connascence in the evidence text when 2 integrations have the same level and you must say which is worse. The CLI does not score it.

## 3. Distance

Distance measures how much effort a change that crosses the boundary costs. It grows with the physical and the organisational gap.

| Level | Score | Meaning |
|---|---|---|
| `same-module` | 1 | the same module or package |
| `other-module` | 2 | different modules of 1 deployable, the same owner |
| `other-deployable` | 3 | different deployables, the same owner |
| `other-team` | 4 | different owners, or one side is an external system |

The draft computes distance from `06-organise/organise.json`: `deployables[].contexts` and `teams[].owns_contexts`. A context without a deployable, and every external system, rates `other-team`. The draft never computes `same-module`. Set it yourself only when the evidence shows 2 contexts in 1 module or package.

### The relative threshold

High distance is relative to the size of the system. This threshold is a repository rule:

- `deployable_count >= 2`: `distance_threshold` is `other-deployable`. `other-deployable` and `other-team` are high.
- `deployable_count <= 1`: `distance_threshold` is `other-module`. `other-module`, `other-deployable` and `other-team` are high.

In a modular monolith the module boundary is the longest internal distance, so it counts as high. Without this rule, a single deployable could never produce an unbalanced finding, and the step would miss coupling that later blocks a split.

## 4. Volatility

Volatility measures how often the shared knowledge is expected to change. The default comes from `04-strategize/strategize.json`:

| Subdomain type | Score | Default volatility |
|---|---|---|
| core | 3 | `high` |
| supporting | 2 | `low` |
| generic | 1 | `low` |

A context that holds several subdomains takes the most demanding one. A context with no classified subdomain drafts as `high`. The rated side is the upstream when it is a bounded context; otherwise the downstream.

Override the default when evidence shows otherwise:

- Generic-subdomain implementation volatility. The business capability is generic, but its implementation changes: the team plans to switch payment or email providers, or the vendor API has a history of breaking changes. Rate the integration `high` and cite the plan or the history.
- Accidental involatility. A legacy system looks stable because nobody changes it, and nobody changes it because change is risky or expensive. That is suppressed volatility, not low volatility. Rate it `high` when the business wants changes there.
- A supporting context that `strategize.json` marks for heavy investment or near-term redesign can also rate `high`.

When an integration has high strength and high distance and you rate it `low`, the evidence must say why neither override applies. `balanced` then rests entirely on that sentence.

## 5. The rules

Write strength and distance as booleans (high or not) for the rules below.

- `MODULARITY = STRENGTH XOR DISTANCE`. Strong coupling belongs close together. Weak coupling may span a long distance.
- `COMPLEXITY = STRENGTH AND DISTANCE`. Strong coupling across a long distance gives global complexity: a change ripples across hard boundaries. Weak coupling at a short distance gives low cohesion: parts that do not need each other sit together.
- `BALANCE = (STRENGTH XOR DISTANCE) OR NOT VOLATILITY`. An imbalance does no harm when the shared knowledge does not change.

Formulas: https://coupling.dev/posts/core-concepts/balance/.

The ranking `score = strength_score * distance_score * volatility_score` (range 1 to 48) is a repository heuristic to order findings. It is not part of the published model. Never use it to decide a verdict.

## 6. Verdicts

| Strength high | Distance high | Volatility | Verdict | Follow-up |
|---|---|---|---|---|
| yes | yes | `high` | `unbalanced` | remedy + owner note + open decision |
| yes | yes | `low` | `balanced` | evidence rules out both volatility overrides |
| yes | no | any | `balanced` | none |
| no | yes | any | `balanced` | none |
| no | no | `high` | `low-cohesion` | remedy (`decompose` or `organise`) + owner note + open decision |
| no | no | `low` | `low-cohesion` | `note_id` of a `risk` note for `decompose` or `organise`; a warning, not an error |

Remedies:

| Action | Owner step | Decision kind | When it fits |
|---|---|---|---|
| `lower-strength` | `connect` | `integration` | the parts must stay apart: introduce an integration model, an ACL, events instead of shared rules |
| `lower-distance` | `organise` | `topology` | the parts change together: place them in 1 deployable or give them 1 owner |
| `merge-or-split` | `decompose` | `boundary` | the boundary is in the wrong place: merge 2 contexts, or move the shared knowledge to 1 side |

For a low-cohesion finding, `lower-distance` is wrong (the distance is already short). Use `merge-or-split` when the 2 parts belong in different contexts, or `organise` when they sit in 1 module only by accident of placement.

Each remedy names `note_id` and `decision_id`. The note's `for` holds the owner step. The decision has at least 2 options, 1 of them "keep the integration and record why it is safe", and no `chosen`. At DDD Gate 2 the operator picks. A remedy owned by an earlier step makes that step stale, and the chain runs again from it.

## 7. The 4 conflict rules

The upstream steps keep their own thresholds as smells. The balance rule decides in the end.

1. Synchronous chains. `connect` flags a chain of 3 or more hops, or 3 or more contexts, as a smell. `ddd-balance` looks at every synchronous call that crosses a context boundary. When the integration is unbalanced, a call depth above 1 is a finding: each extra synchronous hop adds runtime coupling (availability, latency, order) to knowledge coupling. Cite the flow and step ids.
2. One-off cross-schema query. Upstream accepts a documented temporary exception with an expiry date. `ddd-balance` rates such a query `intrusive`, whatever its documentation. It fails whenever the integration is unbalanced. The expiry date does not change the rating; it only goes into the remedy text.
3. In-process integration events inside 1 deployable. Upstream allows in-memory events with 1 ACID transaction as a smell. `ddd-balance` still rates the integration: strength from what the event carries, distance under the 1-deployable threshold (where `other-module` is high), and volatility. An in-memory event that carries a foreign aggregate between 2 core contexts is unbalanced.
4. Context-map decision order. The upstream method checks for a big ball of mud and an ACL first and considers Separate Ways last. `ddd-balance` asks first whether the integration is needed at all. If both sides can work with duplicated data or no exchange, Separate Ways removes the coupling, and no other pattern can do better. Only then accept a cross-boundary pattern.

## 8. Facts that are often stated wrong

- Published Language is upstream/downstream. The upstream owns and defines it. It lowers strength only when it is an integration model.
- Microsoft's .NET microservices architecture guide separates domain events and integration events. Domain events stay inside 1 process and can be handled synchronously or asynchronously. Integration events cross service boundaries, are always asynchronous, and are published only after the local transaction commits. Use a transactional outbox on the sender and an idempotent consumer (an inbox) on the receiver. The guide advises against 1 shared library of integration-event types for all microservices: each service keeps its own definitions.
- Database per Service (microservices.io) does not need 1 server per service. 1 physical database with 1 schema per context is acceptable when each context has its own credentials and grants, and no context can read the schema of another. A table that 2 contexts read or write is intrusive coupling, whatever the deployment.

## 9. Worked examples

These examples use made-up contexts.

Example A. `ordering` (core) sends `OrderPlaced` to `invoicing` (supporting) in another deployable, same team. The payload holds the full `Order` aggregate. Strength `model` (high), distance `other-deployable` (high with 2 deployables). Volatility comes from the upstream `ordering`: `high`. Verdict `unbalanced`, score 2 × 3 × 3 = 18. Remedy `lower-strength` → `connect`: replace the aggregate with an integration event that carries ids and the invoice-relevant values.

Example B. The same integration, but `ordering` and `invoicing` run in 1 deployable (`deployable_count` 1). Distance `other-module`, which is high under the 1-deployable threshold. The verdict stays `unbalanced`, score 2 × 2 × 3 = 12. A modular monolith does not hide the coupling.

Example C. `shipping` (supporting) reads the `customer_address` table of `customers` (generic). Strength `intrusive`, distance `other-team`, volatility `low` by default. The team plans to replace the CRM vendor that backs `customers` next quarter: generic-provider volatility. Override volatility to `high`. Verdict `unbalanced`, score 4 × 4 × 3 = 48, first in the list.

Example D. The system has 2 deployables. `catalog` and `reviews` both run in deployable `web` and exchange only a product id. Strength `contract`, distance `other-module`, which is not high with 2 deployables. Verdict `low-cohesion`. `catalog` is supporting, so volatility is `low`: add a `risk` note for `decompose`, no decision.
