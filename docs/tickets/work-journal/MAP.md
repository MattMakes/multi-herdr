# Map: daily work journal

Spec: `docs/specs/work-journal.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Add the local time zone seam, the hook skip flag and the hook capabilities](01-seams-tz-offset-hook-skip-capabilities.md) |  | 1 |
| 02 | [Store hook events in a private monthly log](02-hook-event-log.md) |  | 1 |
| 03 | [Add the fail-open horch hook command](03-horch-hook-command.md) | 01, 02 | 2 |
| 04 | [Build the pure journal query and its Markdown](04-journal-query.md) | 02 | 2 |
| 05 | [Add the horch journal command and the disk loader](05-horch-journal-command.md) | 01, 03, 04 | 3 |
| 06 | [Render and edit horch hook entries for each harness](06-harness-hook-entries.md) |  | 1 |
| 07 | [Add horch hooks install, remove and status](07-horch-hooks-command.md) | 05, 06 | 4 |
| 08 | [Wire horch hooks into spawned Claude, Codex and pi workers](08-wire-hooks-at-launch.md) | 01, 03, 06 | 3 |
| 09 | [Tail and prune hook events in the collector, and show the journal status line](09-collector-hook-tail.md) | 04 | 3 |
| 10 | [Summarize ended operator sessions in the background](10-operator-session-summarizer.md) | 07, 08, 09 | 5 |
| 11 | [Serve GET /api/journal from the telemetry server](11-api-journal-route.md) | 05, 10 | 6 |
| 12 | [Build the Journal view of the telemetry web page](12-ui-journal-view.md) | 11 | 7 |
| 13 | [Test hook wiring of spawned workers end to end](13-e2e-spawned-hooks.md) | 08, 10 | 6 |
| 14 | [Document the work journal in the user guide and the changelog](14-user-guide-and-changelog.md) | 12, 13 | 8 |

## Waves

- Wave 1: 01, 02, 06
- Wave 2: 03, 04
- Wave 3: 05, 08, 09
- Wave 4: 07
- Wave 5: 10
- Wave 6: 11, 13
- Wave 7: 12
- Wave 8: 14

## Critical path

02 -> 03 -> 05 -> 07 -> 10 -> 11 -> 12 -> 14

## Shared file owners

Each file below is in more than 1 ticket. Each pair of owners has a blocking
chain, so 1 ticket edits the file at a time.

| File | Owners in order |
|---|---|
| `docs/architecture.md` | 02, 03, 05, 07, 10 |
| `docs/adr/` (new ADRs and `README.md`) | 02, 03, 08, 10 |
| `GLOSSARY.md` | 02, 04, 07 |
| `crates/horch/src/main.rs`, `crates/horch/src/cmd/mod.rs`, `crates/horch/tests/all.rs` | 03, 05, 07 |
| `crates/horch-core/tests/all.rs` | 02, 04 |
| `crates/horch-core/src/telemetry/mod.rs` | 02, 04, 10 |
| `crates/horch-core/src/telemetry/AGENTS.md` | 02, 04, 09, 10 |
| `crates/horch-core/src/telemetry/hooks.rs`, `crates/horch-core/tests/telemetry_hooks.rs` | 02, 09 |
| `crates/horch-core/src/telemetry/journal.rs`, `crates/horch-core/src/telemetry/journal/` | 04, 05 |
| `crates/horch-core/src/telemetry/collect.rs`, `crates/horch-core/tests/telemetry_collect.rs` | 09, 10 |
| `crates/horch/src/cmd/telemetry/collector.rs` | 09, 10, 11 |
| `crates/horch-core/src/harness/AGENTS.md` | 06, 08 |
| `crates/horch-e2e/tests/all.rs`, `crates/horch-e2e/src/bin/fake-claude.rs` | 10, 13 |

## Open questions

None. Each question of the spec has a decision.

ADRs and glossary terms, by ticket:

- ADR "Hook logs and journal summaries are bounded local stores separate from the TEL-11 token and quota files": 02
- ADR "Live work detail comes from harness hooks, never from native OTel export": 03
- ADR that supersedes ADR 0038 for the pi journal extension: 08
- ADR "Ended operator sessions get a background model-written summary": 10
- **Hook event**: 02. **Journal** and **Journal entry**: 04. **Operator session**: 07
