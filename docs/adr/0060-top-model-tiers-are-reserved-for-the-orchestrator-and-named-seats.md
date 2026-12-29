# Top model tiers are reserved for the orchestrator and named seats

The top model tiers (`fable` and `astra`) are reserved for the orchestrator
and for a short list of named creative seats. `horch spawn` refuses an
ordinary worker on a reserved tier, whichever orchestrator runs the fleet,
and names the ordinary teammate to use instead (`opus`, `codex-sol`). The
orchestrator writes every other brief for a reader on those ordinary
models. The lists are constants in
`crates/horch-core/src/roster/teammate.rs`. A teammate file cannot add a
seat.

## Consequences

- A seat starts on a reserved tier only by name: never as a fallback, never
  picked by a router or planner, never in a competition. Each seat may use
  only its assigned tier.
- The 1 exception is the operator's own `horch spawn --model`. It may put
  any worker on a reserved tier, and the orchestrator passes it only when
  the operator asks.
- A seat may name fallbacks only when the operator listed it for that. A
  fallback may then share the seat's pool when it runs on another model
  family, because the families have separate usage windows, and the
  substituted launch runs on the fallback's ordinary model.
- A reserved tier is matched by the segments of a model's name, not by the
  whole slug, because Claude and Codex name their models differently and
  both keep changing them. A version bump stays reserved without a code
  edit.
- The rule is applied to the model a spawn is about to launch, as the last
  gate before launch and after the resume rules, not only to the teammate
  file. `horch spawn --resume` takes its model from the ledger record, so a
  check of the file alone would let a stale or hand-edited record start a
  second top-tier session behind an innocent tier name.
