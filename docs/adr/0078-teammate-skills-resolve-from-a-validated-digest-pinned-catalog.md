# Teammate skills resolve from a validated, digest-pinned catalog

The skills of a teammate come from 1 `SkillCatalog`
(`crates/horch-core/src/skills/catalog.rs`): the compiled-in skills, the
skills pinned in `marketplace.lock`, and the operator and plugin skills
that the teammate brings from the operator's machine. `SkillResolution`
reads that catalog once and plans which skills activate.
`skills/materialize.rs` copies them into the bundle of the launch and
checks each copy against the pinned digest. The briefing
(`skills/briefing.rs`) tells the worker which skills it is expected to use.

The spawn, `horch fleet`, the competition coordinator, the launch and
`--check` all read the catalog through the same call, so the ledger record
and the skill check of the launch see the same skills.

## Consequences

- The digest is checked on the copy, not on the source, so what the launch
  reads is exactly what the lock or the activation plan pinned.
- A skill id and a version read from `marketplace.lock` are checked as
  plain path segments before they are joined into a store path, because the
  lock is a file that the operator can write.
- The compiled-in catalog is built once per process. Digesting the files on
  every call made the roster check, which asks once per teammate, slow.
- An operator skill that this host does not have is skipped and recorded,
  not refused: the skills are exported per host, so 1 host may lack them.
  The name rules still apply on every host, so a name clash with a catalog
  skill fails even where the skill is missing.
- A name in `available_skills:` that the catalog lacks is dropped with 1
  `NOTE:` line on stderr. A teammate file can name a skill that this build
  does not bundle yet, and an offer must not refuse a spawn. An unknown
  name in `skills:` fails.
- `orchestrate` and `skill-creator` are attached by name, to the
  orchestrator teammates only, and belong to no phase catalog. In the plan
  phase catalog they would reach every plan-phase teammate.
- The briefing lists the teammate's own skills and plugin skills as
  expected, each with its description, so the worker knows when its step
  has come. A bare list of names read as optional, and workers skipped
  them. The rest of the phase catalog is listed by name only, which keeps
  the context cost of a broad phase small.
- A plugin whose description does not resolve does not fail the launch.
  `horch teammates --check` reports it, and the briefing must not fail a
  launch over a description.
