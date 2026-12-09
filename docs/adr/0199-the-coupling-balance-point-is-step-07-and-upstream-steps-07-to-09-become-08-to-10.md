# The coupling balance point is step 07, and upstream steps 07 to 09 become 08 to 10

The bundled DDD workflow is adapted from the 9-step `ddd` plugin of
`MattMakes/skill-marketplace`. horch adds 1 step, `balance`, that rates each
cross-context integration on integration strength, distance and volatility
before the tactical steps start. It runs after `organise`, because it needs
the deployable count and the team topology to rate distance, and before
`define`, because a remedy it proposes changes `decompose`, `connect` or
`organise`.

`balance` is a numbered step (`07-balance/`), not a check inside step 06 or
a side report. A numbered step has a state in `manifest.json`, a
`ddd validate --step balance` gate, a place in the staleness cascade (a
change to steps 03 to 06 makes it stale, and a stale step 07 makes steps 08
to 10 stale), and a Coupling Balance table in `ddd/review.html`. The upstream
steps `define`, `code` and `contracts` move from 07, 08 and 09 to 08, 09 and
10 in every bundled copy: the skills, the shared library, the schemas, the
references and both step lists of the `ddd` CLI.

## Consequences

- A refresh from upstream is a manual merge. Each upstream path that names
  `07-define`, `08-code` or `09-contracts` must be renumbered again, and
  `skills/copied.json` lists the copied files that need this.
- Run 2 of `balance` (`ddd balance final`) runs after step 10 and writes
  `07-balance/balance-final.json` without changing the `produced_at` of step
  07, so steps 08 to 10 stay `done`.
- An upstream example or workspace with 9 steps does not validate against
  the bundled CLI. The renumbered `mealkit` example lives in the test
  fixtures under `tests/skills/ddd/`, not in a bundled skill.
