# Every skill change has an evaluation record

A bundled skill is text, so no unit test shows that an agent follows it. Before
this decision, a new wording was judged by reading it, and nobody could say
later if a skill got better or worse. Now each new skill, and each change of
the content of a skill, has 1 new record `eval-results/<skill>/ER-<nnn>.md`. The
record holds the digest of the content, the scores of real agent runs at 3
levels of prompt support (`supportive`, `neutral`, `competing`), the difference
from the previous record, a verdict and a decision. Its compliance spec,
`eval-results/<skill>/spec.yaml`, lists the expected steps. Later runs reuse the
spec, so that the scores compare.

`scripts/skill-evals/evals.py check` runs in the gate and in CI. It fails when a
skill differs from the base and no record has its new digest.
[eval-results/README.md](../../eval-results/README.md) holds the format.

Rejected options:

- **Land first, measure later.** Unproven text is then in the binary of every
  user, and the measurement is easy to forget.
- **1 file for each skill, replaced by each run.** It shows the last score and
  loses the trend.
- **Records outside the repository.** A reviewer does not see the score next to
  the change, and CI cannot check it.
- **A minimum score in the gate.** A score comes from a few model runs and has
  noise, so a correct change would fail at random. A minimum also invites an
  easier spec. The check asks for a record, and a person reads the score.
- **A record for every skill before the rule starts.** A skill that did not
  change is `pending` and passes. Only `--require-all` makes it fail.

## Consequences

- **A record is never edited or deleted**, also when its score is low or it is
  wrong. The next record corrects it. The check compares old records with the
  base.
- **A change of the content after the evaluation needs another record**, because
  the digest differs. Evaluate after the last edit. A change of `graph/` alone
  needs no record
  ([ADR 0205](0205-a-skill-keeps-its-logic-graph-in-graph-and-a-teammate-keeps-its-link-conditions-in-front-matter.md)).
- **A change of the expected steps changes the spec.** The `delta` of that
  record is `null` and its verdict is `baseline`, because the scores do not
  compare.
- **A compliance score is not a benefit.** It says that agents follow the steps,
  not that the steps help. A comparison with the old skill answers that, and
  the `## Decision` section names its result.
- **Each skill change costs model runs.** They use the claude.ai login of the
  operator, never an API key.
