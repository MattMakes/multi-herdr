# Map: rust-compile-times

Spec: `docs/research/rust-compile-times.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 02 | [Set dev codegen-units to 16](02-dev-codegen-units.md) |  | 1 |
| 03 | [One integration test binary for horch and horch-core](03-merge-tests-horch-core.md) |  | 1 |
| 04 | [One integration test binary for horch-e2e](04-merge-tests-horch-e2e.md) | 02, 03 | 2 |
| 05 | [Line-table debug info in the CI test job](05-ci-line-tables.md) |  | 1 |
| 06 | [Remove unused dependencies](06-unused-deps.md) | 04 | 3 |

## Waves

- Wave 1: 02, 03, 05
- Wave 2: 04
- Wave 3: 06

## Critical path

03 -> 04 -> 06

## Open questions

- Q1 (operator): add `cargo nextest` to CI as a trial after 04? Recommendation: yes. See `ai_docs/plans/rust-compile-times/decisions.md` D4.
