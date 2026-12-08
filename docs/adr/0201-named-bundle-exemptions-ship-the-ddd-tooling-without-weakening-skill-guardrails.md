# Named bundle exemptions ship the DDD tooling without weakening skill guardrails

The DDD workflow needs its `ddd` CLI: about 2.5 MB of Node.js modules, JSON
schemas, review-page assets and a vendored `elkjs` for diagram layout. The
skills catalog check (`crates/horch-core/tests/skills_catalog.rs`) refuses
that by default: a skill stays under 12 KiB of `SKILL.md` and 160 KiB in
all, holds only `.md` and `.txt` files, and ships no licence or notice
file.

Each exemption names the skill or the file it allows, and no rule changes
for other skills. All executable files live in `ddd-orchestrate`, so every
import is a relative path inside 1 skill directory and workers call the CLI
through `horch skills path ddd-orchestrate --script ...`.

- Size: `ddd-orchestrate` and each adapted step skill over the budget carry
  a `budget_exempt` reason in `skills/copied.json`. `ddd-balance` is own
  text and stays within the budget.
- Text only: `ddd-orchestrate` is the only DDD skill in
  `EXEMPT_FROM_TEXT_ONLY`. The 10 step skills stay text only.
- Licence file: `ALLOWED_LICENCE_FILES` holds 1 exact path,
  `ddd-orchestrate/scripts/vendor/elkjs/LICENSE`.

## Consequences

- A new file type or a licence file in any other skill still fails the
  check.
- A `budget_exempt` reason on a DDD skill that falls under the budget fails,
  so each reason stays current.
- The comment lint and the dead-code check skip the files that
  `skills/copied.json` lists as copied. The own-text files (`ddd-balance`
  and the `balance` and `plan` modules) follow ADR 0004 and ADR 0198.
- The copied `.mjs` files have a complexity ratchet in
  `skills/ddd-orchestrate/scripts/.static-analysisrc.json`.
  `tests/skills/ddd/complexity_ratchet.test.mjs` fails when a threshold
  rises, so a limit can only go down.
