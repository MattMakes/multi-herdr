# A failed GATE 2 unit stops only itself and blocks its dependents

GATE 2, the check before export, judges each unit on its own. A failing unit
gets at most 3 fix iterations on the clean side. If it still fails, the tool
marks only that unit `failed`. It marks each transitive dependent `blocked`
and records the failed unit. All independent units continue. `skill-intake`
stops the whole run on 1 failed unit, and an application has many units, so
that rule would discard good work.

## Consequences

- Each unit has its own reports, verify log, fix list and verdict.
- Export takes only the units that passed. A run can export a part of the
  selected capabilities.
- The final report names each unit as `passed`, `failed`, `blocked`, `later`
  or `never`, with the reason.
