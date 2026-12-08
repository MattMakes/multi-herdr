# A skill keeps its logic graph in graph/ and a teammate keeps its link conditions in front matter

The skill graph is data about teammates and skills, so it lives beside
them. The logic graph of a skill is the file `skills/<skill-name>/graph/logic.yaml`.
The link conditions of a teammate are the `skill_links` property of its own
front matter. A contributor who edits a skill or a teammate sees its graph
data in the same folder or file. `skills_when` stays as it is: it promotes
skills at spawn, and `skill_links` only describes when each link is used.

`graph/` is metadata that horch writes, not text of the skill. It is outside
the `verbatim: true` file check, so a verbatim skill needs no
`graph/logic.yaml` in `copied_files`. Its bytes do not count in the skill size
budget. The `content_digest` of a catalog entry skips every path under
`graph/`, and a logic graph is stale only when its `source_digest` differs
from that digest. The full `digest` still covers `graph/`, and the build
compiles the file into the binary and into every materialized skill bundle, so
a worker reads the step map from its bundle.

## Consequences

- **Editing `graph/logic.yaml` alone never makes it stale.** Editing
  `SKILL.md`, `references/` or `scripts/` does. A stale graph is a warning and
  a gap report entry, never a failure.
- **A skill has 2 digests.** `digest` refreshes the bundle cache.
  `content_digest` judges staleness. `horch skills show <id> --json` prints
  both.
- **The 66 verbatim skills stay verbatim.** `copied.json` lists no file under
  `graph/`.
- **A new teammate field needs the 3 tables.** `skill_links` has a row in
  `every_field`, in the JSON round trip and in the owner table of `merge`.
