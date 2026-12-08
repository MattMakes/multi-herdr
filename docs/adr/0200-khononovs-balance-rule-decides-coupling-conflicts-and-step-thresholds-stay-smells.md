# Khononov's balance rule decides coupling conflicts, and the step thresholds stay smells

The upstream DDD step skills give coupling rules that disagree with each
other and with the balance point. 4 of them conflict: the hop count above
which a synchronous call chain is a problem, a one-off query across another
context's schema, integration events that stay in process inside 1
deployable, and the order in which context-map decisions are made. Each
rule is a fixed threshold that ignores the other 2 dimensions of coupling.

The adapted step skills keep these rules, but as smells: a worker records
what it sees and does not reject a design on a threshold alone. Step 07
(`balance`) decides each case with 1 rule,
`BALANCE = (STRENGTH XOR DISTANCE) OR NOT VOLATILITY`, applied by
`ddd balance check` to the strength, distance and volatility that the
worker confirmed with evidence. The prose of `ddd-balance` is own text that
cites `coupling.dev`; it copies nothing from `vladikk/modularity`
(CC BY-NC-SA 4.0).

## Consequences

- A smell raised in steps 03 to 06 reaches step 07 as a cross-context
  concern, not as a failed step.
- An integration that is `unbalanced` needs a remedy with an owner step
  (`decompose`, `connect` or `organise`), a matching `notes_for_downstream`
  entry for that step and an open decision. DDD Gate 2 shows them to the
  operator.
- An integration with high strength, high distance and low volatility is
  `balanced` only when its evidence justifies the low volatility and rules
  out accidental involatility.
- `ddd balance draft` proposes defaults and leaves `strength_confirmed`
  false. It never proposes the distance `same-module`; the worker sets it.
