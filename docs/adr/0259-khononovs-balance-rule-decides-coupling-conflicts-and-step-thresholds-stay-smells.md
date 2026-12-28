# Khononov's balance rule decides coupling conflicts, and the step thresholds stay smells

The bundled DDD workflow is adapted from the 9-step `ddd` plugin of
`MattMakes/skill-marketplace`. The upstream step skills give coupling rules
that disagree with each other: the hop count above which a synchronous call
chain is a problem, a one-off query across another context's schema,
integration events that stay in process inside 1 deployable, and the order
of the context-map decisions. Each rule is a fixed threshold that ignores
the other 2 dimensions of coupling.

horch adds 1 step, `balance`, that rates each cross-context integration on
integration strength, distance and volatility and decides each case with 1
rule, `BALANCE = (STRENGTH XOR DISTANCE) OR NOT VOLATILITY`. The adapted
step skills keep the upstream rules, but as smells: a worker records what
it sees and does not reject a design on a threshold alone. The prose of
`ddd-balance` is own text that cites `coupling.dev`. It copies nothing from
`vladikk/modularity` (CC BY-NC-SA 4.0).

`balance` is step 07. It runs after `organise`, because it needs the
deployable count and the team topology to rate distance, and before
`define`, because a remedy that it proposes changes `decompose`, `connect`
or `organise`. It is a numbered step and not a check inside step 06 or a
side report, because a numbered step has a state in `manifest.json`, a
`ddd validate` gate, a place in the staleness cascade and a table in the
review page. The upstream steps `define`, `code` and `contracts` move from
07, 08 and 09 to 08, 09 and 10 in every bundled copy.

## Consequences

- A refresh from upstream is a manual merge. Each upstream path that names
  `07-define`, `08-code` or `09-contracts` must be renumbered again, and
  `skills/copied.json` lists the copied files that need this.
- An upstream example or workspace with 9 steps does not validate against
  the bundled CLI. The renumbered example lives in the test fixtures under
  `tests/skills/ddd/`, not in a bundled skill.
- A smell raised in steps 03 to 06 reaches step 07 as a cross-context
  concern, not as a failed step.
- An integration that is `unbalanced` needs a remedy with an owner step
  and an open decision. DDD Gate 2 shows them to the operator.
- An integration with high strength, high distance and low volatility is
  `balanced` only when its evidence justifies the low volatility and rules
  out accidental involatility.
- The draft of `balance` proposes defaults and leaves the strength
  unconfirmed. The worker confirms each rating with evidence.
- The second run of `balance`, after step 10, writes its own file and does
  not change the produced time of step 07, so steps 08 to 10 stay `done`.
