# telemetry

## Purpose

Live token telemetry for each pane: the collector that reads harness transcripts, the invocation log, and the pure queries that the telemetry web page reads.

## Ownership

- `collect.rs`, `readers.rs`, `cursor.rs`, `refresh.rs`, `start.rs`, `lock.rs`: the collector and its inputs
- `checks.rs`: when each record is checked again. `transcripts.rs`: the index of the Claude project folders
- `context.rs`: the current context of a pane
- `invocations.rs`, `store.rs`: the invocation log and the store
- `hook_runs.rs`: 1 line for each hook that the runner judged. It never holds a command, a path, a reason or an output
- `query.rs`, `query/`: the queries behind the HTTP API
- `query/run_board/`: the Run Board query engine. It reads the task ledger, the landed commits and the plan folder read-only, with a fixed clock. The Plan rules, the serial chains, the god files and the git history come from `taskledger::contention`, the same engine as `add-map --dry-run`: add no second rule here. It reads the run-facts records only through `taskledger::facts` and `taskledger::run_state`. `GET /api/runs` and `horch ledger facts` call the same query. `Index.end` is the 1 end of a run: the time of the board for an active run. False waiting has 1 source, the Plan rules, and Triage reads it from there. A past run is loaded with its `claimed` events only
- The server and the page live in `crates/horch/src/cmd/telemetry/` and `crates/horch/ui/`
- The specs are `docs/specs/telemetry.md` and `docs/specs/telemetry-ui.md`. State lives in `<state root>/telemetry/`

## Local Contracts

- Telemetry never routes. No file here names `routing::balance`, `routing::decision`, `routing::eligible`, `RoutingDecision` or `decide(` (`arc_23_telemetry_never_routes`)
- One collector runs behind a directory lock, and it holds the lock for its whole life ([ADR 0101](../../../../docs/adr/0101-one-collector-runs-behind-a-directory-lock.md), [ADR 0160](../../../../docs/adr/0160-the-telemetry-collector-holds-its-lock-for-its-whole-life.md))
- Events are synced before cursors are saved ([ADR 0105](../../../../docs/adr/0105-the-collector-reads-only-changed-inputs-and-a-re-read-is-always-safe.md))
- An event carries an id that is stable across re-reads ([ADR 0105](../../../../docs/adr/0105-the-collector-reads-only-changed-inputs-and-a-re-read-is-always-safe.md))
- The collector reads only inputs whose stamp changed, and reads a cold corpus in batches ([ADR 0105](../../../../docs/adr/0105-the-collector-reads-only-changed-inputs-and-a-re-read-is-always-safe.md), [ADR 0128](../../../../docs/adr/0128-the-telemetry-collector-reads-a-cold-corpus-in-batches.md))
- A tick with no new input reads no session row, no transcript and no settled record. A tick after a ledger write reads only the rows that can still change, and it reads all rows again after 30 s at most. The connection of `LedgerWatch` never writes ([ADR 0105](../../../../docs/adr/0105-the-collector-reads-only-changed-inputs-and-a-re-read-is-always-safe.md))
- The skill loads of a transcript come from a cursor of their own in `query/skill_graph.rs` (`TranscriptLoads`): a transcript that grows gives only its new lines, and a known transcript is not searched for again. The cursor lives in memory only, so a start reads each transcript 1 time. The collector loop joins them to the sessions at each tick while a page holds a stream open, and else each 30 s
- Snapshot costs match the store to the last bit ([ADR 0103](../../../../docs/adr/0103-snapshot-costs-match-the-store-to-the-last-bit.md))
- Token classes are priced without double counting or guessing ([ADR 0107](../../../../docs/adr/0107-token-classes-are-priced-without-double-counting-or-guessing.md))
- Current context is read from the transcript tail ([ADR 0098](../../../../docs/adr/0098-current-context-is-read-from-the-transcript-tail.md))
- A reader treats harness data as untrusted ([ADR 0125](../../../../docs/adr/0125-context-readers-treat-harness-data-as-untrusted.md))
- A requirement ID in a spec table, for example `TEL-05`, needs a test whose name starts with `tel_05_`. `scripts/check-req-coverage.sh` fails without one

## Work Guidance

- When you add a requirement row to a spec, add its test in the same commit
- `tests/fixtures/telemetry/EXPECTED.md` states what the telemetry fixtures must produce

## Verification

- `cargo test -p horch-core --test all -- telemetry_collect:: telemetry_readers:: telemetry_invocations:: telemetry_shared:: telemetry_idle_cost::`
- `cargo test -p horch-core --test all -- telemetry_query_events:: telemetry_query_invocations:: telemetry_query_sessions::`
- `cargo test -p horch-core --test all run_board::` after you change `query/run_board/`
- `scripts/check-req-coverage.sh` and `scripts/verify-telemetry-e2e.sh`
- Slow, outside the gate: `just verify-perf` (the collector budgets over a 1 GB corpus)

## Child KEYS Index

- None
