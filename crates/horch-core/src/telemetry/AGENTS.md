# telemetry

## Purpose

Live token telemetry for each pane: the collector that reads harness transcripts, the invocation log, and the pure queries that the telemetry web page reads.

## Ownership

- `collect.rs`, `readers.rs`, `cursor.rs`, `refresh.rs`, `start.rs`, `lock.rs`: the collector and its inputs
- `context.rs`: the current context of a pane
- `invocations.rs`, `store.rs`: the invocation log and the store
- `hooks.rs`: the hook event log `hooks-YYYY-MM.jsonl`. It parses each harness payload through an allowlist, derives the stable `event_id`, appends 1 line, reads month files with dedupe by `event_id`, and prunes after `HOOK_RETENTION_DAYS` (400). It opens no SQLite, takes no lock and starts no process. `HookTail` follows the month files by byte offset, reads only complete lines, dedupes by `event_id` and keeps `HOOK_MEMORY_DAYS` (35) in memory. The collector ticks it into `SharedState::hooks`, and the lock holder prunes the hook and summary months at its first tick and at its first tick of each UTC day
- `journal.rs`, `journal/`: the journal. `JournalInputs::day` is a pure query: it takes the runs, tasks, workers, progress notes, session records, hook events and operator-session summaries, 1 local date, the `FixedOffset` and `now`, and returns a `JournalDay` that serializes to JSON and renders to Markdown (`journal/markdown.rs`). It reads no disk. `JournalInputs::load` (`journal/load.rs`) reads the inputs from disk and the task ledger read-only; `load_with_hooks` does the same with hook events from the caller, so the collector can pass its in-memory tail. `journal/correlate.rs` links each hook event to a worker by `worker_id`, then `record_id`, then `session_id`; a session that links to nothing is 1 operator session. `journal/summaries.rs` is the summary store `journal-summaries-YYYY-MM.jsonl` (mode `0600`, latest line per `session_id` wins, pruned after `HOOK_RETENTION_DAYS`). The idle close of an operator session reads `journal_idle_after_turn_min` (30) and `journal_idle_without_turn_min` (60) from `policy.json`
- `summarize.rs`: the background summarizer of ended operator sessions ([ADR 0235](../../../../docs/adr/0235-ended-operator-sessions-get-a-background-model-written-summary.md)). `due` lists the operator sessions that ended in the last `RECENT_DAYS` (7) and have no line in the summary store, newest first. `Summarizer` owns 1 thread and a bounded channel; `Collector::start_summaries` starts it, and each tick offers due sessions with `try_send` at most once per `CHECK_EVERY_SECS` (60). The child is `claude -p --model haiku --setting-sources "" --tools ""` (plus `--no-session-persistence` when its `--help` names it), scrubbed by `scrub_child_env`, with `HORCH_HOOK_SKIP=1`, in an empty temp dir, killed after 30 s. Its stdin is a digest of at most 8 KiB from the transcript, or from the hook prompts and tool names. Every outcome appends 1 `ok` or `failed` line, and a session is never asked again
- `query.rs`, `query/`: the queries behind the HTTP API
- The server and the page live in `crates/horch/src/cmd/telemetry/` and `crates/horch/ui/`
- The specs are `docs/specs/telemetry.md` and `docs/specs/telemetry-ui.md`. State lives in `<state root>/telemetry/`

## Local Contracts

- Telemetry never routes. No file here names `routing::balance`, `routing::decision`, `routing::eligible`, `RoutingDecision` or `decide(` (`arc_23_telemetry_never_routes`)
- One collector runs behind a directory lock, and it holds the lock for its whole life ([ADR 0101](../../../../docs/adr/0101-one-collector-runs-behind-a-directory-lock.md), [ADR 0160](../../../../docs/adr/0160-the-telemetry-collector-holds-its-lock-for-its-whole-life.md))
- Events are synced before cursors are saved ([ADR 0104](../../../../docs/adr/0104-telemetry-events-are-synced-before-cursors-are-saved.md))
- An event carries an id that is stable across re-reads ([ADR 0105](../../../../docs/adr/0105-telemetry-events-carry-ids-stable-across-re-reads.md))
- The collector reads only inputs whose stamp changed, and reads a cold corpus in batches ([ADR 0106](../../../../docs/adr/0106-the-collector-reads-only-inputs-whose-stamp-changed.md), [ADR 0128](../../../../docs/adr/0128-the-telemetry-collector-reads-a-cold-corpus-in-batches.md))
- Snapshot costs match the store to the last bit ([ADR 0103](../../../../docs/adr/0103-snapshot-costs-match-the-store-to-the-last-bit.md))
- Token classes are priced without double counting or guessing ([ADR 0107](../../../../docs/adr/0107-token-classes-are-priced-without-double-counting-or-guessing.md))
- Current context is read from the transcript tail ([ADR 0098](../../../../docs/adr/0098-current-context-is-read-from-the-transcript-tail.md))
- A reader treats harness data as untrusted ([ADR 0125](../../../../docs/adr/0125-context-readers-treat-harness-data-as-untrusted.md))
- Only `hooks-YYYY-MM.jsonl` holds a prompt preview. No token or quota file (`events-*`, `invocations-*`, `quota*`, `snapshot.json`) receives one ([ADR 0232](../../../../docs/adr/0232-hook-logs-and-journal-summaries-are-bounded-local-stores-separate-from-the-tel-11-token-and-quota-files.md))
- The hook payload fields that `hooks.rs` reads are its contract with the hook entries and the pi extension. Claude and Codex: `hook_event_name`, `session_id`, `cwd`, `model`, `tool_name`, `tool_use_id`, `turn_id`, `prompt`. Antigravity: `hookEventName`, `conversationId`, `cwd`, `model`, `toolCall.name`, `toolCall.id`, `invocationNum`, `lastUserInput`, `error`. pi: `event` (the pi event name), `session_id`, `cwd`, `model`, `tool_name`, `tool_call_id`, `is_error`, `text`, `source`, `reason`. An explicit kind from the caller wins over the event name in the payload
- A requirement ID in a spec table, for example `TEL-05`, needs a test whose name starts with `tel_05_`. `scripts/check-req-coverage.sh` fails without one

## Work Guidance

- When you add a requirement row to a spec, add its test in the same commit
- `tests/fixtures/telemetry/EXPECTED.md` states what the telemetry fixtures must produce

## Verification

- `cargo test -p horch-core --test all -- telemetry_collect:: telemetry_readers:: telemetry_invocations:: telemetry_shared:: telemetry_hooks::`
- `cargo test -p horch-core --test all -- telemetry_query_events:: telemetry_query_invocations:: telemetry_query_sessions:: telemetry_journal::`
- `cargo test -p horch-core --lib -- telemetry::summarize::` and, after `cargo build --workspace --bins`, `cargo test -p horch-e2e --test all -- journal_summary::`
- `scripts/check-req-coverage.sh` and `scripts/verify-telemetry-e2e.sh`
- Slow, outside the gate: `just verify-perf` (the collector budgets over a 1 GB corpus)

## Child KEYS Index

- None
