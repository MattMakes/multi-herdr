# Named bundle exemptions ship the DDD tooling without weakening skill guardrails

The DDD workflow needs its `ddd` CLI: about 2.5 MB of Node.js modules, JSON
schemas, review-page assets and a vendored `elkjs` for diagram layout. The
skills catalog check (`crates/horch-core/tests/skills_catalog.rs`) refuses
that by default: a skill stays under a size budget, holds only text files,
and ships no licence or notice file.

Each exemption names the skill or the file that it allows, and no rule
changes for other skills. All executable files live in `ddd-orchestrate`,
so every import is a relative path inside 1 skill directory, and workers
call the CLI through `horch skills path ddd-orchestrate --script ...`. The
step skills stay text only.

## Consequences

- A skill over the size budget carries a `budget_exempt` reason in
  `skills/copied.json`. A reason on a skill that falls under the budget
  fails, so each reason stays current.
- The text-only exemption and the licence-file exemption are lists in the
  catalog check. The licence list holds 1 exact path, for `elkjs`. A new
  file type or a licence file in any other skill still fails.
- The comment lint and the dead-code check skip the files that
  `skills/copied.json` lists as copied. The own-text files follow ADR 0004
  and ADR 0198.
- The copied `.mjs` files have a complexity ratchet, and a test fails when
  a threshold rises, so a limit can only go down.
