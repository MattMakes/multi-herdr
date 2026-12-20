# Map: recreate

Spec: `docs/specs/recreate.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Thin end-to-end path: `app-recreate` skill scaffold, separate state base, repo acquisition, and capability list](01-tracer-acquire-to-capabilities.md) |  | 1 |
| 02 | [Document application recreation terms in `GLOSSARY.md`, write the 6 ADRs, and update `docs/specs/external-imports.md`](02-glossary-adrs-and-external-imports.md) |  | 1 |
| 03 | [Multi-language coarse tokenizer, import graph, cycle detection, and dependency waves](03-coarse-tokenizer-and-import-graph.md) | 01 | 2 |
| 04 | [Application-code security triage profile and GATE 1 operator selection gate](04-app-security-triage-and-gate1.md) | 01 | 2 |
| 05 | [Sandboxed outside-app runner, nested macOS sandbox check, and deterministic secret redaction](05-sandboxed-runner-and-redaction.md) | 01 | 2 |
| 06 | [Own Chrome DevTools Protocol client with 1-tab-per-worker isolation](06-own-chrome-cdp-client.md) | 01 | 2 |
| 07 | [Multi-layer copied-text check with source-blind fix entries](07-multi-layer-copied-text-check.md) | 01 | 2 |
| 08 | [Capability comparison command (`recreate compare`) and incremental GATE 1 packet](08-capability-comparison.md) | 01 | 2 |
| 09 | [Web observation capture, bounded VLQ source-map decoder, HAR/bundle import, and scenario runner](09-web-observation-and-sourcemaps.md) | 05, 06 | 3 |
| 10 | [Per-unit behavior-spec schema, typed-payload leakage scanner, one-way handoff, and clean-side shared contract](10-unit-spec-leakage-and-contract.md) | 03, 04 | 3 |
| 11 | [Add `app-recreator` and `intake-observer` personas, confine `skill-importer`, and extend Rust roster security tests](11-personas-and-roster-confinement.md) | 01, 05 | 3 |
| 12 | [Parallel per-unit role orchestration, scoped domain snapshots, and `recreate status` / `recreate next`](12-parallel-roles-and-resume-status.md) | 05, 10 | 4 |
| 13 | [Stand-in backend API/state inference and offline loopback replay server](13-standin-backend-offline-replay.md) | 05, 09, 10 | 4 |
| 14 | [Per-unit GATE 2 verification, bounded fix loop, failure isolation, and final report](14-per-unit-gate2-and-isolation.md) | 04, 05, 07, 12, 13 | 5 |
| 15 | [Export GATE-2-passed units to a standalone internal git repository and full end-to-end pipeline verification](15-export-internal-repo-and-e2e.md) | 08, 14 | 6 |
| 16 | [Complete `app-recreate` skill playbooks, references, repo-rules tests, `CHANGELOG.md`, and whole-feature verification](16-skill-playbooks-changelog-and-gate.md) | 02, 11, 15 | 7 |

## Waves

- Wave 1: 01, 02
- Wave 2: 03, 04, 05, 06, 07, 08
- Wave 3: 09, 10, 11
- Wave 4: 12, 13
- Wave 5: 14
- Wave 6: 15
- Wave 7: 16

## Critical path

01 -> 03 -> 10 -> 12 -> 14 -> 15 -> 16

## Open questions

None.
