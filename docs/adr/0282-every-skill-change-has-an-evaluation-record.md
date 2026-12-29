# Every skill change has an evaluation record

A bundled skill is text, so no unit test shows that an agent follows it. A new
wording was judged by reading it, and nobody could say later if a skill got
better or worse. So each new skill, and each change of the content of a skill,
has 1 new record in `eval-results/<skill>/`, with the scores of real agent runs
and the difference from the record before it. `scripts/skill-evals/evals.py
check` fails in the gate and in CI when a changed skill has no record of its new
digest. [eval-results/README.md](../../eval-results/README.md) holds the format.

Rejected:

- Land first and measure later: unproven text is then in the binary of every
  user, and the measurement is easy to forget.
- 1 file for each skill that each run replaces: it loses the trend.
- Records outside the repository: a reviewer does not see the score next to the
  change, and CI cannot check it.
- A minimum score in the gate: a score comes from a few model runs and has
  noise, so a correct change would fail at random, and a minimum invites an
  easier spec. The check asks for a record, and a person reads the score.
- A record for every skill before the rule starts: a skill that did not change
  is `pending` and passes.

## Consequences

- A record is never edited or deleted, also when it is wrong. The next record
  corrects it.
- A change of the content after the evaluation needs another record. A change
  of `graph/` alone needs none
  ([ADR 0205](0205-a-skill-keeps-its-logic-graph-in-graph-and-a-teammate-keeps-its-link-conditions-in-front-matter.md)).
- Later runs reuse the compliance spec, so that the scores compare. A change of
  the expected steps starts a new baseline.
- A compliance score says that agents follow the steps, not that the steps
  help. Only a comparison with the old skill answers that.
- Each skill change costs model runs. They use the claude.ai login of the
  operator, never an API key.
