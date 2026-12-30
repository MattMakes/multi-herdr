# Specification: horch telemetry web UI (`telemetry-ui`)

| | |
|---|---|
| Status | Ready for ticket breakdown |
| Date | 2026-12-01 |
| Slug | `telemetry-ui` |
| Reference mockup | `ai_docs/designs/telemetry-ui/mock-d.html` (Observatory D) |
| Companion spec | `docs/specs/telemetry.md` (this spec extends and supersedes only the sections it names) |
| Run check command | `cargo test --workspace --locked && cargo clippy --workspace --bins --release --locked -- -D warnings` (plus `scripts/check-deps.sh` and `scripts/check-req-coverage.sh`) |

---

## 1. Goals, settled decisions, and scope

### 1.1 Goals

1. Replace the `ratatui` terminal screen of `horch telemetry` with a rich, local browser UI matching `ai_docs/designs/telemetry-ui/mock-d.html`.
2. Preserve 100% of the data and actions shown by the current TUI (verified by the field-by-field parity matrix in Section 8) before removing the TUI in the final unit of work.
3. Add deterministic teammate invocation tracking recorded directly by `horch spawn` and `horch fleet`, including refusals, substitutions, and launch failures, with no AI call in the recording path.
4. Add quota history logging and manual quota overrides (both per-window usage overrides and forced pool state) shared by the UI, CLI, and spawn/routing gate.
5. Auto-start the HTTP server inside the singleton telemetry collector on a free `127.0.0.1` port and print its URL on `horch fleet` startup and `horch telemetry ensure`.
6. Provide an analyst-grade interactive UI with global time brushing, cross-filtering, URL-encoded query state, live in-place updates via Server-Sent Events (SSE), drill-in fly-outs for sessions and teammates, and an ad-hoc pivot explorer with CSV export.

### 1.2 Settled decisions

All architectural and product decisions below are final:

- **UI design**: Mockup D (`ai_docs/designs/telemetry-ui/mock-d.html`) is the visual and interaction reference: 6 views (`Overview`, `Pools`, `Teammates`, `Sessions`, `Explore`, `System`), 2 right-edge fly-out drawers (`Session detail`, `Teammate detail`), 1 modal dialog (`Set usage`), global 35-day time brush, global filter bar with removable chips, dark default theme with light theme toggle. The page also has the `Agents` and `Runs` views (Section 7.3), which the mockup does not show.
- **Server host & concurrency**: The HTTP server runs inside the singleton telemetry collector process. An own HTTP/1.1 server on `std::net::TcpListener` (1 thread per connection, SSE for live updates, [ADR 0207](../adr/0207-the-telemetry-server-serves-each-connection-on-its-own-thread.md)). No HTTP server crate. No async runtime (`tokio`, `async-std`, `smol`, `futures` remain forbidden by `crates/horch-core/tests/nfr.rs` `nfr_09_no_async_runtime_deps`).
- **Front-end stack**: Plain ES modules and CSS under `crates/horch/ui/`, embedded into the `horch` binary via `include_bytes!`. No Node/npm/Vite build step. All charts are rendered with own SVG (zero vendored JS libraries), matching `mock-d.html` directly so the binary ships zero third-party JS and all charts inherit CSS custom property themes.
- **Teammate invocations**: `horch spawn` and `horch fleet` append 1 JSON line per launch attempt to `<state_root>/telemetry/invocations-YYYY-MM.jsonl`. Outcomes: `spawned`, `substituted`, `refused`, `launch_failed`. Retention: 400 days.
- **Quota history**: Append-only `<state_root>/telemetry/quota-history-YYYY-MM.jsonl`. Retention: 400 days.
- **Manual overrides**: Stored in `<state_root>/telemetry/quota-overrides.json` and merged by a single pure function in `horch-core::routing::quota` so `horch quota`, `horch route`, the spawn gate, `snapshot.json`, and the web UI all see the exact same effective pool state. Hold modes: `until_probe` (default) and `pinned`. Forced pool state (`ok`, `tight`, `exhausted`, including the UI "Mark exhausted" button) uses the same file and merge path. CLI: `horch quota set`, `horch quota clear`.
- **Network & write security**: Listener binds `127.0.0.1` only. Port preference: previous port in `telemetry/server.json`, then `4690..=4699`, then port `0`. The address lives in `telemetry/server.json`, and the write token only in the process of the collector (section 3.4). No page and no `GET` route sends the token. Every request validates `Host`; every `POST` validates `X-Horch-Token` and `Origin`.
- **Discovery & CLI**: `horch fleet` prints `telemetry: http://127.0.0.1:<port>/`. New subcommands: `horch telemetry url`, `horch telemetry open`. Existing commands `horch usage`, `horch quota`, `horch cost`, and `horch route` remain supported.
- **TUI removal**: `ratatui`, `crossterm`, `crates/horch/src/cmd/telemetry/view.rs`, `screen.rs`, and `horch telemetry render` are removed in the final implementation ticket, after the web UI passes end-to-end tests and covers every field in Section 8.
- **Project invariants**: Never read, set, or depend on `ANTHROPIC_API_KEY`. Never persist prompt text, message content, account IDs, emails, or credentials (`TEL-11`). Maintain collector memory budget `<= 320 B/event` (`nfr_02_the_store_keeps_little_per_event`). Update `crates/horch-core/tests/nfr.rs` and `scripts/check-deps.sh` whenever runtime crates are added or removed (`ratatui`, `crossterm`).

### 1.3 Out of scope

- Non-loopback binding (`0.0.0.0`, LAN access), user authentication/sign-in, or TLS.
- Alerting, webhooks, or push notifications.
- Editing `policy.json` from the UI (System view shows effective policy read-only).
- Storing or displaying per-turn prompt text, tool inputs, or tool outputs. This includes the text on a pane's screen.
- Replying to an agent or answering an approval from the page. The Agents view only moves focus to the pane.
- Raising the terminal window after a jump. herdr has no call for it.

---

## 2. System architecture and module map

```text
  horch spawn / horch fleet ──O_APPEND──> telemetry/invocations-YYYY-MM.jsonl
  UI (POST) or horch quota  ──atomic────> telemetry/quota-overrides.json
                            ──O_APPEND──> telemetry/quota-history-YYYY-MM.jsonl

  Singleton collector process (`horch telemetry`)
  ├─ Tick thread (every policy.tick_ms, default 2000 ms)
  │   ├─ Read changed ledgers + task ledger + transcripts -> events-YYYY-MM-DD.jsonl
  │   ├─ Tail invocations-YYYY-MM.jsonl into in-memory invocation store
  │   ├─ Run quota signals + scheduled/forced probes -> merge quota-overrides.json
  │   │   ├─ On quota change: write quota.json + append quota-history-YYYY-MM.jsonl
  │   ├─ Build Snapshot (with merged pools) -> write snapshot.json if changed
  │   ├─ Record TickSample into ring buffer (last 180 ticks)
  │   └─ Swap/update Arc<RwLock<SharedState>> & notify SSE broadcast hub
  └─ HTTP server (`server/http.rs` on 127.0.0.1:<port>, writes telemetry/server.json)
      ├─ GET  /                      index.html (injects the server URL)
      ├─ GET  /assets/*              embedded ES modules & CSS (include_bytes!)
      ├─ GET  /api/snapshot          snapshot + overrides + server/system metadata
      ├─ GET  /api/stream            SSE stream (snapshot events + 15s keepalive)
      ├─ GET  /api/series            bucketed token/cost/event time series
      ├─ GET  /api/breakdown         1-key or 2-key rollup breakdown
      ├─ GET  /api/invocations       series | breakdown | flows | rhythm | rows
      ├─ GET  /api/sessions          filtered, searchable, sortable, paged sessions
      ├─ GET  /api/session/<id>      single session turns, context, task, invocation
      ├─ GET  /api/quota/history     quota window/override history time series
      ├─ POST /api/quota/override    set window override(s), force state, or clear
      ├─ POST /api/refresh           trigger immediate tick + quota probe
      ├─ GET  /api/runs*             Run Board reads (list, board, deep dives, file); reads the task ledger per request
      ├─ GET  /api/workflows*        built-in and named workflows as graphs, and the file of each
      ├─ GET  /api/workflow-search   the workflows that fit some words
      ├─ GET  /api/workflow-parts*   the skills and teammates of a graph, and the search in them
      └─ POST /api/workflows/*       copy, import, save or delete a named workflow
```

### 2.1 File and module inventory

| Path | Status | Responsibility |
|---|---|---|
| `crates/horch-core/src/telemetry/invocations.rs` | New | `Invocation`, `InvocationOutcome`, `InvocationMode`, `InvokedBy`, `BackfillMeta`, atomic `O_APPEND` writer, month-file reader/tailer, 400-day retention pruning, one-time backfill |
| `crates/horch-core/src/telemetry/query.rs` | New | Pure query engine: `Filter`, `Bucket`, `SeriesQuery`, `BreakdownQuery`, `InvocationQuery`, `SessionsQuery`, `SessionDetail`, `QuotaHistoryQuery`, and their response types |
| `crates/horch-core/src/telemetry/store.rs` | Modified | Expand `Row` interned dimensions so all 13 event query keys resolve from memory without increasing `Kept` size (`<= 320 B/event`); add date-range disk scan for single-session turns and data coverage dates |
| `crates/horch-core/src/telemetry/collect.rs` | Modified | Integrate override merge in `merged_quota`, append quota history on change, tail invocations, run backfill once at startup, maintain tick-timing ring buffer (`TickSample`), expose `Collector::tick_with_probe(now, force_probe)` |
| `crates/horch-core/src/telemetry/mod.rs` | Modified | Export `invocations`, `query`; add `run: Option<String>` to `Event` (`#[serde(default)]`) |
| `crates/horch-core/src/execution/legacy.rs` | Modified | Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub run: Option<String>` to `LedgerRecordV1` (`Record`) |
| `crates/horch-core/src/execution/store.rs` | Modified | Populate `Record.run` from `runs.slug` in `ledger_workers` -> `record_from_worker` |
| `crates/horch-core/src/routing/quota_override.rs` | New | `QuotaOverrides`, `WindowOverride`, `StateOverride`, `OverrideHold`, `QuotaHistoryEntry`, `merge_overrides()` pure function, load/save `quota-overrides.json`, append/read `quota-history-YYYY-MM.jsonl`, 400-day pruning |
| `crates/horch-core/src/routing/quota.rs` | Modified | Additive override metadata fields on `Window` (`probe_used`, `manual`, `override_hold`, `override_set_at`, `override_note`) and `PoolReading` (`manual_state`, `manual_state_hold`, `manual_state_note`, `manual_state_set_at`); forced-state precedence in `assess_reading` |
| `crates/horch-core/src/routing/snapshot.rs` | Modified | Call `merge_overrides` inside `snapshot::obtain` so all callers (`horch quota`, `horch route`, spawn gate) share one merge path |
| `crates/horch-core/src/routing/decision.rs` | Modified | Include `(manual)` marker in `summary()` when worst window or pool state is manually overridden |
| `crates/horch/src/cmd/spawn.rs` | Modified | Append 1 `Invocation` row for every spawn attempt (`spawned`, `substituted`, `refused`, `launch_failed`), measure `launch_ms`, populate `Record.run` |
| `crates/horch/src/cmd/recipes.rs` | Modified | Append 1 `Invocation` row for orchestrator launch and respawn; print `telemetry: http://127.0.0.1:<port>/` on fleet start; set `HORCH_INVOKED_BY=horch` for worktree steward |
| `crates/horch/src/cmd/taskledger_spawn.rs` | Modified | Pass `HORCH_INVOKED_BY=horch` in `CliSpawn::spawn` for reviewer and comment-remover spawns |
| `crates/horch/src/cmd/quotacmd.rs` | Modified | Implement `horch quota set` and `horch quota clear`; print `(manual)` in `horch quota` |
| `crates/horch/src/cmd/telemetry/server.rs` | New | HTTP server (`server/http.rs`), port selection, `server.json` read/write/cleanup, `Host`/`Origin`/`X-Horch-Token` validation, all `/api/*` handlers, SSE hub, embedded static asset router |
| `crates/horch/src/cmd/telemetry/mod.rs` | Modified | Wire HTTP server into collector loop, headless collector status pane, `ensure` handshake printing `telemetry: http://127.0.0.1:<port>/`, `telemetry url`, `telemetry open`, `(manual)` in `pool_table` |
| `crates/horch/src/main.rs` | Modified | Add `Quota` subcommands (`set`, `clear`) and `TelemetrySub` variants (`Url`, `Open`); remove `Render` in final TUI removal unit |
| `crates/horch-core/src/telemetry/query/agents.rs` | New | `agent_rows` and `agent_workspaces`: the pure rows of the Agents view from the live rows, their records and the panes the pane host listed |
| `crates/horch/src/cmd/telemetry/server/agents.rs` | New | `GET /api/agents` and `POST /api/focus`: the only server code that calls a pane host |
| `crates/horch/ui/**` | New | Embedded web application: `index.html`, `styles.css`, `runs.css`, `app.js`, `api.js`, `state.js`, `charts.js`, `format.js`, `views/*.js`, `views/runs/*.js`, `drawers/*.js` |
| `crates/horch-core/src/telemetry/query/run_board/` | New | Pure Run Board query engine, its `Fact<T>` extractors (`facts.rs`) and the read-only task-ledger loader |
| `crates/horch/src/cmd/telemetry/server/runs.rs`, `runs_file.rs` | New | The `GET /api/runs*` routes and the read-only file route |
| `crates/horch/src/cmd/telemetry/server/workflows.rs` | New | The `/api/workflows*` and `/api/workflow-parts*` routes |
| `crates/horch/Cargo.toml` | Modified | Remove `ratatui` and `crossterm` in final TUI removal unit |
| `crates/horch-core/tests/nfr.rs` & `scripts/check-deps.sh` | Modified | Remove `ratatui` and `crossterm` in final TUI removal unit |
| `teammates/_base/fleet-orchestrator.md` & `crates/horch/tests/golden_prompts.rs` | Modified | Add telemetry URL note & sanctioned golden block; note in worker base that workers do not run `horch quota set` |
| `crates/horch/src/cmd/telemetry/view.rs`, `screen.rs` | Removed (final ticket) | Removed after parity & e2e checks pass |
| `crates/horch-e2e/tests/telemetry_ui*.rs` | New | Hermetic API, SSE, security, override, invocation, and start-wiring tests |

---

## 3. Storage and file formats

All new files live under `<state_root>/telemetry/` and are created with mode `0600` on Unix via the existing `store::private_options()` / `store::replace_private()` helpers.

### 3.1 Invocation log (`invocations-YYYY-MM.jsonl`)

**Path**: `<state_root>/telemetry/invocations-YYYY-MM.jsonl` (UTC month of `ts`).

**Write atomicity**: Each invocation is serialized as a single compact JSON line terminated by `\n` (guaranteed `< 4096` bytes; truncate `reason` to 240 chars and `flags` list to 16 entries if needed) and written in a single `write_all()` call to a file opened with `create(true).append(true)` (`O_APPEND` on Unix, `FILE_APPEND_DATA` on Windows). Concurrent spawns never interleave bytes.

**Error policy**: A failed append logs 1 warning line to stderr (`horch: warning: could not record invocation: <err>`) and never fails `horch spawn` or `horch fleet`.

**Schema**:

```json
{
  "ts": "2026-12-01T19:40:02Z",
  "invocation_id": "7d1a4b2c-9a8f-4e3a-b1c2-0f9e8d7c6b5a",
  "project": "/Users/x/multi-herdr",
  "workspace": "w3R",
  "requested": "frontend-developer",
  "ran_as": "codex-sol",
  "outcome": "substituted",
  "reason": "claude 7d 79%",
  "agent": "codex",
  "model": "gpt-6.2-sol",
  "effort": "medium",
  "phase": "implementation",
  "pool": "claude",
  "pool_state": "tight",
  "ran_pool": "codex",
  "mode": "fresh",
  "replaces": null,
  "run": "telemetry-ui",
  "task": "T-4",
  "record_id": "2c8b1f0a-...",
  "role": "frontend-developer-1",
  "by": "orchestrator",
  "flags": ["exact"],
  "launch_ms": 8400
}
```

| Field | Type | Required | Values / semantics |
|---|---|---|---|
| `ts` | `String` | Yes | RFC 3339 UTC timestamp (`clock::now_stamp()`) at attempt completion |
| `invocation_id` | `String` | Yes | Minted UUID v4 (`horch_core::mint_uuid()`) |
| `project` | `Option<String>` | Yes | Absolute project path (`null` only if unresolvable before error) |
| `workspace` | `Option<String>` | Yes | Workspace id (e.g. `w3R`) when known |
| `requested` | `String` | Yes | Requested teammate name; for `--resume` without teammate name, the resumed record's `tier`; for `horch fleet`, the resolved flavor teammate (`orchestrator`, `orchestrator-codex`, etc.) |
| `ran_as` | `Option<String>` | Yes | Resolved teammate name on `spawned` (equals `requested`) or `substituted` (the fallback name); `null` on `refused` or `launch_failed` before planning |
| `outcome` | `String` | Yes | One of: `"spawned"`, `"substituted"`, `"refused"`, `"launch_failed"` |
| `reason` | `Option<String>` | Yes | Gate note/substitution reason/refusal line or short launch error summary (max 240 chars, single line, no prompt text or secrets) |
| `agent` | `Option<String>` | Yes | Resolved harness (`claude`, `codex`, `opencode`, `pi`, `prime`, `antigravity`) when known |
| `model` | `Option<String>` | Yes | Resolved model identifier when known |
| `effort` | `Option<String>` | Yes | Resolved effort level when known |
| `phase` | `Option<String>` | Yes | Teammate/override phase (`research`, `plan`, `implementation`, `validation`) |
| `pool` | `Option<String>` | Yes | Requested teammate's pool (`claude`, `codex`, `opencode-zen`, `google`, `local`, `unknown`) |
| `pool_state` | `Option<String>` | Yes | Requested pool's assessed state at gate time (`ok`, `tight`, `exhausted`, `cooling`, `broken`, `unknown`) |
| `ran_pool` | `Option<String>` | Yes | Resolved teammate's pool (`null` if not launched; differs from `pool` on `substituted`) |
| `mode` | `String` | Yes | One of: `"fresh"`, `"resume"`, `"replace"` (`--replaces` -> `"replace"`, `--resume` -> `"resume"`, else `"fresh"`) |
| `replaces` | `Option<String>` | Yes | Replaced worker/record id when `mode == "replace"`, else `null` |
| `run` | `Option<String>` | Yes | Task-ledger run slug when known |
| `task` | `Option<String>` | Yes | Task short id (e.g. `"T-4"`) when known at spawn (e.g. via `HORCH_CLAIM_TARGET` or `--replaces`) |
| `record_id` | `Option<String>` | Yes | Session ledger `record_id` once created; `null` if refused before record creation |
| `role` | `Option<String>` | Yes | Assigned role (e.g. `"frontend-developer-1"`, `"orchestrator"`) when created |
| `by` | `String` | Yes | One of: `"orchestrator"`, `"operator"`, `"horch"`, `"respawn"` |
| `flags` | `Vec<String>` | Yes | Sorted active spawn modifiers: subset of `["exact", "force", "model_override", "effort_override", "phase_override", "auto_flavor"]` |
| `launch_ms` | `Option<u64>` | Yes | Elapsed wall-clock milliseconds from entry of `spawn()` / `fleet_with()` launch phase to return |
| `backfilled` | `bool` | Optional | Default `false`, omitted when `false`; `true` only on rows synthesized by one-time backfill |

**Invocation call sites and `by` determination**:

1. `crates/horch/src/cmd/spawn.rs` (`spawn()`):
   - Measure `started = Instant::now()` at entry.
   - Determine `by`:
     - If env `HORCH_INVOKED_BY` equals `"horch"` -> `"horch"` (set by `taskledger_spawn.rs` `CliSpawn::spawn` for reviewers/comment-removers and by `recipes.rs` `start_worktree_steward`).
     - Else if env `HORCH_INVOKED_BY` equals `"respawn"` -> `"respawn"`.
     - Else if `caller(ctx)` resolves to a registered role (`"orchestrator"` or a controller role) -> `"orchestrator"`.
     - Else -> `"operator"`.
   - Record exactly 1 invocation row before returning on EVERY path after argument validation:
     - `refused`: `SpawnError::Refused`, `spawn_only_check` refusal, `refuse_over_plan`, `refusal_on_hc`, competition resume refusal, orchestrator resume refusal.
     - `launch_failed`: `service.spawn` error, `wait_for_start` error, pane/harness launch error, or planning error other than refusal.
     - `substituted`: launch succeeded and `plan.execution.routing` has `resolved != requested`.
     - `spawned`: launch succeeded without substitution.
2. `crates/horch/src/cmd/recipes.rs` (`fleet_with()`):
   - Normal orchestrator start: `requested = flavor.teammate()`, `mode = "fresh"`, `by = "operator"` (add `"auto_flavor"` to `flags` when `horch fleet auto` was requested). On success -> `outcome = "spawned"`; on `start_orchestrator` or immediate pane-exit error -> `outcome = "launch_failed"`.
   - Orchestrator respawn (`options.respawn.is_some()`): `mode = "replace"`, `by = "respawn"`, `run = Some(respawn.slug)`, `replaces = respawn.old_pane` (or prior record id).

**Retention**: 400 days (`INVOCATION_RETENTION_DAYS = 400`). At collector startup, delete any `invocations-YYYY-MM.jsonl` whose last day of that month is strictly older than `(now - 400 days)`.

**Backfill (`invocations-backfill.json`)**:
At collector startup, if `<state_root>/telemetry/invocations-backfill.json` does not exist:
1. Read all existing `invocations-*.jsonl` rows and collect their `record_id`s into a `HashSet` plus find `earliest_live_ts` (the minimum `ts` of rows with `!backfilled`, if any).
2. Read all merged ledger records whose `created_at >= now - policy.retention_days`.
3. For each record whose `record_id` is not already in the set, synthesize 1 invocation row:
   - `ts = record.created_at`
   - `invocation_id = format!("backfill-{}", record.record_id)`
   - `requested = record.tier` (if empty, `record.role`)
   - `ran_as = Some(record.via.unwrap_or_else(|| requested.clone()))`
   - `outcome = if record.via.is_some() { "substituted" } else { "spawned" }`
   - `reason = record.substitution_reason`
   - `pool = Some(quota::pool_for(&record.agent, &record.model))` (or requested teammate's pool if resolvable; `ran_pool = Some(quota::pool_for(&record.agent, &record.model))`)
   - `mode = "fresh"`, `by = if record.is_orchestrator() { "operator" } else { "orchestrator" }`, `backfilled = true`
   - Append to the `invocations-YYYY-MM.jsonl` matching `ts`.
4. Atomically write `<state_root>/telemetry/invocations-backfill.json`:
   ```json
   {
     "schema": 1,
     "completed_at": "2026-12-01T18:00:00Z",
     "complete_since": "2026-12-01T18:00:00Z",
     "rows": 412
   }
   ```
   where `complete_since` is `earliest_live_ts.unwrap_or(completed_at)`. The UI shows `complete_since` on the Teammates and System views so the user knows the exact date from which refusals and launch failures are complete.

**In-memory tailing**: The collector keeps the last 35 days of invocation rows in memory (tailed incrementally by byte offset per month file on each tick; if a file shrinks or inode changes, re-read that file and deduplicate by `invocation_id`). Queries extending beyond 35 days read the older `invocations-YYYY-MM.jsonl` month files on demand from disk without adding them to collector RSS.

### 3.2 Quota history (`quota-history-YYYY-MM.jsonl`)

**Path**: `<state_root>/telemetry/quota-history-YYYY-MM.jsonl` (UTC month of `ts`).

**Schema**:

```json
{
  "ts": "2026-12-01T19:45:00Z",
  "pool": "claude",
  "window": "7d",
  "minutes": 10080,
  "scope_model": null,
  "used": 0.79,
  "resets_at": "2026-12-04T14:00:00Z",
  "state": "tight",
  "source": "get_usage",
  "action": null,
  "note": null
}
```

| Field | Type | Semantics |
|---|---|---|
| `ts` | `String` | RFC 3339 UTC timestamp of observation or manual action |
| `pool` | `String` | Pool name (`claude`, `codex`, `opencode-zen`, `google`, `local`) |
| `window` | `Option<String>` | Window name (`"5h"`, `"7d"`, `"<n>m"`); `null` for pool-level state events (e.g. `force_state`, `clear` all, `local` broken, `opencode-zen` cooling) |
| `minutes` | `Option<u64>` | Window duration in minutes when `window` is `Some` |
| `scope_model` | `Option<String>` | Lowercase model family scope when scoped, else `null` |
| `used` | `Option<f64>` | Normalized fraction `0.0..=1.0` when `window` is `Some`; `null` for pool-level events |
| `resets_at` | `Option<String>` | RFC 3339 UTC reset time when known |
| `state` | `String` | Assessed pool state (`ok`, `tight`, `exhausted`, `cooling`, `broken`, `unknown`) |
| `source` | `String` | Probe source (`get_usage`, `app-server`, `rollout`, `local`, `refusal`) or `"manual"` |
| `action` | `Option<String>` | `null` for probe readings; `"set"`, `"force_state"`, or `"clear"` for `"manual"` entries |
| `note` | `Option<String>` | Operator note (max 240 chars) for `"manual"` entries, else `null` |

**Append triggers**:
1. Collector tick (`Collector::merged_quota`): whenever `quota.json` content changes (ignoring `written_at`), diff each pool's windows and pool-level state against the prior `QuotaFile` and append 1 line per changed window (or 1 windowless line when a windowless pool's state changed).
2. Manual override set, force state, or clear (from CLI `horch quota set|clear` or HTTP `POST /api/quota/override`): immediately append 1 `source: "manual"` line per affected window (or 1 windowless line for `force_state` / full pool `clear`) so burn-down charts and the Override & refusal history table immediately reflect the step.

**Retention**: 400 days (`QUOTA_HISTORY_RETENTION_DAYS = 400`), pruned by month file at collector startup. Read on demand by `GET /api/quota/history` (not held permanently in memory, keeping collector RSS flat).

### 3.3 Manual overrides (`quota-overrides.json`)

**Path**: `<state_root>/telemetry/quota-overrides.json` (mode `0600`, written atomically via `replace_private`).

**Schema**:

```json
{
  "schema": 1,
  "overrides": [
    {
      "pool": "claude",
      "window": "7d",
      "minutes": 10080,
      "scope_model": null,
      "used": 0.85,
      "resets_at": "2026-12-04T14:00:00Z",
      "set_at": "2026-12-01T19:50:00Z",
      "hold": "until_probe",
      "note": "claude.ai settings page shows 85%"
    }
  ],
  "state_overrides": [
    {
      "pool": "claude",
      "force_state": "exhausted",
      "resets_at": null,
      "set_at": "2026-12-01T19:55:00Z",
      "hold": "pinned",
      "note": "Marked exhausted"
    }
  ]
}
```

**Window key**: `(pool, window, scope_model)` (case-insensitive on `pool` and `scope_model`, stored lowercase). Setting an override for an existing key replaces that entry.

**Duration resolution**: When creating a window not present in `quota.json`, `minutes` is derived from `window` if not supplied: `"5h"` -> `300`, `"7d"` -> `10080`, `"<n>m"` -> `n`, `"<n>h"` -> `n * 60`, `"<n>d"` -> `n * 1440`. Invalid window syntax is rejected with an error.

**Pure merge function**:

```rust
pub fn merge_overrides(
    base: &QuotaFile,
    overrides: &QuotaOverrides,
    now: DateTime<Utc>,
) -> QuotaFile
```

Rules (evaluated deterministically against `now`):
1. **Window override expiry**:
   - If `override.resets_at` is `Some(r)` and `r <= now`: expired (ignored).
   - Else if `override.hold == OverrideHold::UntilProbe`: expired if `base.pools.get(pool)` has `observed_at` strictly later than `override.set_at` (`observed_at > set_at`).
   - Else (`OverrideHold::Pinned`): active until cleared or `resets_at <= now`.
2. **Applying an active window override**:
   - Look up (or insert default) `PoolReading` for `override.pool` in the cloned `QuotaFile`.
   - If a window matching `(window, scope_model)` exists:
     - Store original measured `used` in `window.probe_used = Some(orig.used)`.
     - Set `window.used = override.used`.
     - If `override.resets_at.is_some()`, set `window.resets_at = override.resets_at.clone()`.
     - Set `window.manual = true`, `window.override_hold = Some(hold)`, `window.override_set_at = Some(set_at)`, `window.override_note = note`.
   - If no matching window exists (for example, `opencode-zen` which has no probe):
     - Create a new `Window` with `name = override.window`, `minutes = override.minutes`, `scope_model = override.scope_model`, `used = override.used`, `resets_at = override.resets_at`, `probe_used = None`, `manual = true`, `override_hold`, `override_set_at`, `override_note`.
     - Set `reading.no_signal = false` so `assess_reading` evaluates the created window instead of treating the pool as keyless/no-signal.
3. **State override expiry**:
   - Same hold rules as window overrides: expires when `resets_at <= now`, or (when `hold == UntilProbe`) when `base.pools.get(pool)` has `observed_at > set_at`.
4. **Applying an active state override**:
   - Look up (or insert default) `PoolReading` for `override.pool`.
   - Set `reading.manual_state = Some(force_state)`, `reading.manual_state_hold = Some(hold)`, `reading.manual_state_set_at = Some(set_at)`, `reading.manual_state_note = note`.
   - In `QuotaView::assess_reading`, check `r.manual_state` FIRST (before `full_window`, `refused`, `keyless_pool`, `soft_limit`):
     - `"exhausted"` -> `State::Exhausted`, `headroom_per_h = Some(0.0)`, `reason = format!("manual override (exhausted){note_suffix}")`.
     - `"tight"` -> `State::Tight`, `headroom_per_h = computed_headroom`, `reason = format!("manual override (tight){note_suffix}")`.
     - `"ok"` -> `State::Ok`, `headroom_per_h = computed_headroom`, `reason = format!("manual override (ok){note_suffix}")`.
5. **Single caller path**:
   - Both `snapshot::obtain()` and `Collector::merged_quota()` load `quota-overrides.json` (if present; missing file = empty overrides) and call `merge_overrides(&file, &overrides, now)` before constructing `QuotaView`.
   - When `HORCH_QUOTA_FILE` is set, `snapshot::obtain()` still merges `<state_root>/telemetry/quota-overrides.json` if that file exists, so hermetic gate/route tests can test manual overrides against a fixed quota fixture without running probes.
   - `quota.json` on disk stores ONLY the raw probe/rollout readings (never mutated by overrides), keeping measured and manual values cleanly separated.

**CLI commands**:

```text
horch quota set <pool> --window <5h|7d|Nm> --used <value> [--scope <model>] [--resets <rfc3339>] [--pin] [--note <text>]
horch quota set <pool> --state <ok|tight|exhausted> [--resets <rfc3339>] [--pin] [--note <text>]
horch quota clear <pool> [--window <name>] [--scope <model>] [--state]
```

- `--used` accepts a percentage with `%` (`0%` to `100%`, e.g. `85%` -> `0.85`, `12.5%` -> `0.125`) or a decimal fraction in `0.0..=1.0` (e.g. `0.85`). Bare numbers `> 1.0` without `%` are rejected with an error naming the accepted formats.
- `--window` and `--state` are mutually exclusive unless both are explicitly supplied in one command (if both are supplied, both are written atomically). At least one of `--window` (with `--used`) or `--state` is required.
- `--pin` sets `hold: "pinned"`; omitted defaults to `hold: "until_probe"`.
- `horch quota clear <pool>` with no flags clears all window overrides and any state override for `<pool>`. With `--window <name>` (and optional `--scope`), clears only that window override. With `--state`, clears only the state override.
- Both `horch quota` and `horch route` display `(manual)` next to any overridden window percentage or forced state (e.g. `85%(manual)` in `pool_table` and `7d 85% (manual)` or `manual override (exhausted)` in `PoolLine.detail`).

### 3.4 Server discovery file (`server.json`)

**Path**: `<state_root>/telemetry/server.json` (mode `0600`, written atomically via `replace_private` immediately after the TCP listener binds; removed on clean collector exit).

**Schema**:

```json
{
  "schema": 1,
  "url": "http://127.0.0.1:4690/",
  "host": "127.0.0.1",
  "port": 4690,
  "pid": 46901,
  "pid_start": 1733076000,
  "started_at": "2026-12-01T18:00:00Z"
}
```

- **Write token**: a random UUID as 32 lowercase hex characters, new at each collector start. Only the process of the collector holds it. It is not in `server.json` and not in any other file (ADR 0280).
- **Link key**: a new 32 hex character nonce, then the SHA-256 hex digest of `horch page key:<nonce>:<token>`. The collector listens on `<state root>-broker/page-key.sock` (mode `0600`, folder mode `0700`), binds it before it writes `server.json` and removes it on clean exit. Each connection gets 1 line, `<url>#key=<key>`. `horch telemetry open` uses the key only when that `url` is the `url` in `server.json`. The server accepts each key 1 time (`POST /api/unlock`, section 6.3). On Windows, and when the socket path is over 103 bytes, there is no socket: the collector prints a warning and the page only reads.
- **Port selection**:
  1. If `HORCH_TELEMETRY_PORT` env var is set (test seam): bind `127.0.0.1:<val>` only (supports `0` for OS-assigned ephemeral port).
  2. Otherwise, if an existing `server.json` parses a valid `port` in `1024..=65535`: try `127.0.0.1:<port>` first.
  3. Try `127.0.0.1:4690` through `127.0.0.1:4699` in ascending order.
  4. Fallback to `127.0.0.1:0` (OS ephemeral port).
- **Bind failure**: Log `horch: warning: telemetry HTTP server did not start: <err>` to stderr, remove any stale `server.json`, and continue collecting ticks normally.

### 3.5 Additive `run` field on `Record` and `Event`

To support the `run` dimension shown across Overview, Sessions, Session drawer, and Explore in `mock-d.html` alongside `plan`:
- Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub run: Option<String>` to `LedgerRecordV1` (`crates/horch-core/src/execution/legacy.rs`) and `Event` (`crates/horch-core/src/telemetry/mod.rs`).
- Populate `Record.run` in `execution/store.rs` (`ledger_workers` already joins `runs r ON r.run_id = w.run_id`; select `r.slug` and set `run: Some(slug)`) and in `spawn.rs` when joining a run.
- Populate `Event.run` from `r.run` in `collect::event_for`. Older events on disk deserialize with `run: None` and fall back to `"-"`.

---

## 4. Collector lifecycle, start handshake, and CLI surface

### 4.1 Collector concurrency model

Inside `horch telemetry` when holding `collector.lock/`:
- Shared state is held in `Arc<RwLock<SharedState>>`:
  - `snapshot: Arc<Snapshot>` (with overrides merged)
  - `overrides: QuotaOverrides`
  - `store_view`: access to `Store.table` (or cloned/locked handle), `records: Vec<Record>`, `invocations: Vec<Invocation>`, `invocations_complete_since: Option<String>`
  - `tick_count: u64`, `tick_samples: VecDeque<TickSample>` (bounded to last 180 ticks, each `{ts, total_ms, phases: BTreeMap<String, f64>}`)
  - `last_error: Option<String>`
  - `policy: Policy`, `server_info: ServerInfo`, `state_root: PathBuf`, `loc: Locations`
- **Lock discipline**:
  - The tick thread does all disk I/O (ledger reading, transcript polling, event appending, probing) WITHOUT holding the write lock on `SharedState`.
  - It acquires the write lock only for the brief swap/append of new in-memory events, invocations, merged snapshot, and tick sample.
  - HTTP query threads take a read lock, so multiple browser requests execute concurrently and never stall a tick.
  - A `refresh_tx: Sender<RefreshCmd>` channel lets `POST /api/refresh` and `POST /api/quota/override` wake the tick thread immediately (instead of waiting for `tick_ms`).
  - An `SseHub` broadcasts a monotonically increasing sequence number + compact snapshot JSON to all connected `/api/stream` clients whenever snapshot content or overrides change.

### 4.2 Start handshake and `horch fleet` output

Preserves `SPC-03` (`docs/specs/telemetry.md` §12.1.1) while guaranteeing the startup URL prints reliably:

1. `horch telemetry` acquires `collector.lock/`, binds the HTTP listener, writes `telemetry/server.json`, runs its first tick (or initializes `SharedState`), and clears `start.json` / `starting.json`.
2. `horch telemetry ensure`:
   - If a live collector on the current binary holds the lock: reads `telemetry/server.json` (confirming `pid == info.pid`). If valid, prints `telemetry: http://127.0.0.1:<port>/` (even when `quiet == true` when called from `horch fleet`, OR returns `Option<String>` URL for `fleet_with()` to print). If `server.json` is absent, prints `telemetry: http server unavailable (collector pid <n>)`.
   - If `ensure` starts a fresh collector (or a start is already pending): polls for `telemetry/server.json` belonging to a live collector for up to **2000 ms** (every 50 ms).
     - If found within 2000 ms: returns/prints `telemetry: http://127.0.0.1:<port>/`.
     - If not yet ready after 2000 ms (e.g. heavy host load): still exits `0` (preserving SPC-03's no-wall-clock-failure guarantee) and prints `telemetry: starting (run 'horch telemetry url' once ready)`.
3. `horch fleet` (`crates/horch/src/cmd/recipes.rs:365`):
   - Calls `telemetry::ensure(ctx, &herdr, true)` and prints the resulting `telemetry: http://127.0.0.1:<port>/` line (or the warning line on failure, preserving `SPC-06`).
4. Orchestrator briefing (`teammates/_base/fleet-orchestrator.md`):
   - Under `== Usage limits ==`, add 1 concise line noting `horch telemetry url` prints the local telemetry UI address, and add a named sanctioned block in `crates/horch/tests/golden_prompts.rs`.
   - Note in worker briefing (`teammates/_base/fleet-worker.md` or under `== Usage limits ==`) that workers must not run `horch quota set` or `horch quota clear`.

### 4.3 CLI subcommands

| Command | Behavior |
|---|---|
| `horch telemetry` | Before TUI removal: acquires lock -> runs collector + HTTP server + TUI (if TTY) or headless status loop (if non-TTY); if locked -> TUI viewer. **After TUI removal**: acquires lock -> runs collector + HTTP server + compact live status display in the pane (`url`, `pid`, `ticks`, `last_tick_ms`, `last_error`, `Ctrl-C to stop`); if locked -> prints `telemetry collector is live (pid <n>): http://127.0.0.1:<port>/` and exits `0`. |
| `horch telemetry ensure` | Ensures a live collector on the current binary and prints `telemetry: http://127.0.0.1:<port>/` (or starting notice). |
| `horch telemetry url` | Reads `telemetry/server.json`, verifies the collector `pid` is live, prints `http://127.0.0.1:<port>/` on stdout, exits `0`. If no live collector or no `server.json`, prints an error to stderr (`no live telemetry server; run 'horch telemetry ensure'`) and exits `1`. |
| `horch telemetry open` | Calls `ensure` if no live collector is running (waiting up to 2 s for `server.json`), then opens the URL in the default browser via `HORCH_BROWSER_BIN` (if set, test seam), else `open` (macOS), `xdg-open` (Linux), or `cmd /C start "" <url>` (Windows). The browser gets `<url>#key=<key>`, which opens the page for writing 1 time. Prints the URL without the key to stdout. With no key for the live server it opens the plain URL, and a line on stderr says that the page only reads. |
| `horch telemetry open --run <slug> [--mode checkin\|triage\|plan] [--board verdict\|map]` | Same, but opens `<url>?view=runs&run=<slug>` plus `&mode=` and `&board=` for each flag given, then `#key=<key>`. The slug is percent-encoded. `--mode` and `--board` need `--run`. |
| `horch ledger facts [--run <slug\|id>] [--scope run\|project] [--as-of <rfc3339>] [--task T-<n>] [--json\|--work\|--records [--json]]` | Read-only. Prints the Run Board of a run as text, headline line first. `--json` prints the same bytes as `GET /api/runs/<slug>/board`; with `--task`, the same bytes as `GET /api/runs/<slug>/tasks/T-<n>` ([ADR 0265](../adr/0265-missing-run-board-signals-pass-through-one-fact-adapter-shared-by-cli-and-http.md)). `--work` prints `elapsed_ms`, `rows_read` and `sweep_steps` of 1 board query as JSON, not the board. `--records` prints the recorded run facts of the task ledger instead of the board, as text or with `--json` as JSON. |
| `horch telemetry collect --once` | Unchanged (`SPC-01`, exits `2` if locked; does not start the HTTP server). |
| `horch quota [--json] [--refresh]` | Unchanged flags; now reflects active manual overrides with `(manual)` marker in text output and override metadata fields in `--json`. |
| `horch quota set ...` | Writes window override and/or forced state to `quota-overrides.json`, appends `source: "manual"` to `quota-history-YYYY-MM.jsonl`, prints the updated pool row. |
| `horch quota clear ...` | Removes matching override(s) from `quota-overrides.json`, appends `source: "manual", action: "clear"` to `quota-history-YYYY-MM.jsonl`, prints confirmation. |
| `horch usage`, `horch cost`, `horch route` | Unchanged; `horch route` sees merged manual overrides and includes `(manual)` in pool detail text. |

---

## 5. Query engine (`crates/horch-core/src/telemetry/query.rs`)

### 5.1 Memory budget preservation (`NFR-02`)

`crates/horch-core/tests/nfr.rs` enforces `<= 320 B` per stored event in `Store` (`nfr_02_the_store_keeps_little_per_event`). Today:
- `Kept` is 1 per event (~200–236 B including `keys` set entry).
- `Row` is 1 per unique `(record, group_keys)` combination (thousands of times fewer rows than events).

Therefore, `Store::table` MUST keep all new string dimensions interned on `Row` (NOT on `Kept`):
- Existing `Row`: `record: u32`, `groups: [u32; 6]` (`teammate`, `phase`, `agent`, `project`, `plan`, `kind`).
- Extended `Row`: `record: u32`, `dims: [u32; 12]` covering:
  `0: teammate`, `1: via`, `2: phase`, `3: agent`, `4: model`, `5: effort`, `6: project`, `7: plan`, `8: run`, `9: kind`, `10: pool`, `11: role` (with `record` as the 13th key `record_id`).
- `Kept` keeps its exact existing fields (`ts`, `tokens`, `cost`, `row`, `model`, `idle`) — 0 extra bytes per event!
- `pool` is derived at push time via `quota::pool_for(&e.agent, &e.model)`.
- Missing optional strings (`via`, `effort`, `phase`, `project`, `plan`, `run`) intern as `"-"`.

### 5.2 Keys and filter syntax

**Event query keys** (valid for `by` and `filter` on `/api/series`, `/api/breakdown`, `/api/sessions`):
`teammate`, `via`, `phase`, `agent`, `model`, `effort`, `project`, `plan`, `run`, `kind`, `pool`, `role`, `record`, plus derived time filters `date` (`YYYY-MM-DD` UTC), `hour` (`0`..`23` UTC), `weekday` (`0`..`6` Sun..Sat UTC).

**Invocation query keys** (valid for `by` and `filter` on `/api/invocations`):
`requested`, `ran_as`, `outcome`, `by`, `mode`, `project`, `run`, `task`, `pool`, `ran_pool`, `pool_state`, `teammate` (alias for `ran_as` when non-null else `requested`), `agent`, `model`, `phase`, `role`, `record`, plus `date`, `hour`, `weekday`.

**Filter parameter format**:
- Query param `filter` is a comma-separated list of `key:value` pairs (values percent-encoded if they contain `,` or `:`): e.g. `filter=project:/Users/x/multi-herdr,pool:claude`.
- Alternatively, repeated `filter=key:value` query parameters are accepted and combined.
- Semantics: logical **AND** across distinct keys; if the same key appears multiple times, logical **OR** across its values.
- Unknown filter key returns `400 Bad Request` naming the invalid key.

### 5.3 Time window and bucket rules

- `from` (inclusive) and `to` (exclusive): RFC 3339 UTC timestamps.
  - Defaults when omitted: `to = now`, `from = now - 30 days`.
  - If `from >= to`: returns `400 Bad Request`.
- `bucket`: one of `"5m"`, `"1h"`, `"1d"`, `"1w"`, `"auto"`.
  - `"auto"` chooses: `5m` if `span <= 6h`, `1h` if `span <= 48h`, `1d` if `span <= 90d`, `1w` if `span > 90d`.
  - Bucket alignment is UTC floor: `5m` aligned to 5-minute UTC boundaries, `1h` to `:00:00Z`, `1d` to `00:00:00Z`, `1w` to Monday `00:00:00Z`.
  - Every bucket timestamp in `buckets` is RFC 3339 UTC. Empty buckets emit `0` (or `0.0` for cost) so charts always receive dense aligned arrays.
- **Metrics** (for `/api/series`):
  - `cost`: sum of `cost_usd.unwrap_or(0.0)` (also tracks `unpriced_events` per series)
  - `tokens`: sum of `tokens.total()` (`input + cache_write_5m + cache_write_1h + cache_read + output`)
  - `fresh`: sum of `tokens.fresh()` (`input + cache_write_5m + cache_write_1h`)
  - `cache_read`: sum of `tokens.cache_read`
  - `output`: sum of `tokens.output`
  - `events`: count of usage events (`u64`)

### 5.4 Pure query functions and test seams

Every query entry point in `horch_core::telemetry::query` is a pure function taking immutable data + `now: DateTime<Utc>` (no wall-clock reads, no network, no hidden global state):

- `query_series(table: &Table, q: &SeriesQuery, now: DateTime<Utc>) -> Result<SeriesResponse>`
- `query_breakdown(table: &Table, done_ids: &BTreeSet<String>, durations_min: &HashMap<String, f64>, q: &BreakdownQuery, now: DateTime<Utc>) -> Result<BreakdownResponse>`
- `query_invocations(rows: &[Invocation], complete_since: Option<&str>, q: &InvocationQuery, now: DateTime<Utc>) -> Result<InvocationResponse>`
- `query_sessions(records: &[Record], table: &Table, invocations: &[Invocation], quota: &QuotaView, q: &SessionsQuery, now: DateTime<Utc>) -> Result<SessionsResponse>`
- `build_session_detail(record: &Record, events: &[Event], invocation: Option<&Invocation>, context: Option<SessionContext>, task: Option<TaskMeta>, quota: &QuotaView, now: DateTime<Utc>) -> SessionDetail`
- `query_quota_history(entries: &[QuotaHistoryEntry], q: &QuotaHistoryQuery, now: DateTime<Utc>) -> Result<QuotaHistoryResponse>`

**Historical reads beyond 35 days**:
- Token events: `Store` retains `retention_days` (default 35 days). Queries with `from` earlier than the oldest stored event return all available data plus `data_starts_at: Option<String>` (the earliest available event timestamp) so the UI can note coverage boundaries.
- Invocations and quota history: retained 400 days on disk. If `from` falls within the last 35 days, invocations are answered directly from memory. If `from` precedes the in-memory horizon, the server reads only the overlapping `invocations-YYYY-MM.jsonl` month files on demand. Quota history always reads only the overlapping `quota-history-YYYY-MM.jsonl` month files on demand.

**Session duration & median calculation**:
- For a session record: `minutes = ((end - start).num_seconds().max(0) as f64) / 60.0`, where `start = record.created_at` and `end = record.finished_at` (or last event timestamp / `record.updated_at` for completed sessions, or `now` for live sessions).
- In `BreakdownRow`, `median_minutes: Option<f64>` is the exact statistical median of `minutes` across the distinct records contributing to that group key (feeding the Teammates leaderboard and Teammate drawer).

**Per-turn context tokens & compaction threshold for `SessionDetail`**:
- Turn events for a single `record_id` are loaded by scanning only the `events-YYYY-MM-DD.jsonl` files spanning `[record.created_at.date(), end.date()]` and filtering `e.record_id == record_id`, sorted by `(e.ts, index)`.
- For each turn:
  - `cumulative_cost_usd` = running sum of priced turns (`None` turns add 0 and increment `unpriced_events`).
  - `context_tokens`: for non-subagent turns, `tokens.input + tokens.cache_write_5m + tokens.cache_write_1h + tokens.cache_read + tokens.output` (matching `telemetry::context::claude_usable`); `null` on subagent turns so subagent calls do not distort the main context curve.
- Current authoritative context & threshold: computed via `horch_core::telemetry::context::read_current()` + `horch_core::compaction::window` (`BASE_THRESHOLD` / `model_window` / `record.compact_window`). If the transcript is unreadable or gone, `context.current_tokens` is `null` and `context.threshold` still reports the resolved threshold when known.

### 5.5 Run Board queries (`crates/horch-core/src/telemetry/query/run_board/`)

The Run Board shows 1 task-ledger run. Its queries read the task ledger, not the telemetry store.

- Entry points: `query_run_list`, `query_run_board`, `query_task_dive`, `query_resource_dive`, `query_chain_dive`. Each takes a read-only SQLite connection and explicit `now` and `as_of` times.
- A run loads in 1 batched read-only pass (1 query per table, filtered by run). The queries make no network or `gh` call.
- Every response has `schema_version: 1` and `generated_at`. Durations are integer seconds, maps are ordered and every list has a total order, so the same records and clock give the same bytes.
- A signal the task ledger may lack is a `Fact<T>`: `{"recorded": true, "value": ...}` or `{"recorded": false, "reason": "..."}` ([ADR 0265](../adr/0265-missing-run-board-signals-pass-through-one-fact-adapter-shared-by-cli-and-http.md)).
- Plan rules: the contended files, causes, serial chains and god files come from `taskledger::contention`, the engine that `add-map --dry-run` uses. `break_down_first` is true when `detect_god_files` finds the path. `god_file` then holds the numbers from the plan, the ledger and git, and is absent otherwise. It is a judgement for the planner, not a refusal.
- The god-file git scan covers a window of landed commits and keeps its result in `<state root>/cache/god-file-git/`. The run list and the chain dive read no git.
- Shared worktrees: `worktree_group` names the group of a task. A task that landed in a shared worktree has its git changed files "not recorded", because 1 landing holds the commits of all members.
- Folding: a review task folds into its parent work task. 3 or more work tasks with the same first 2 title words (a ticket code prefix such as `T12-a:` is dropped), persona, blockers and queue column fold into a fan-out group `G<n>`. Full task trails load only for a deep dive.
- Scale budget, on a synthetic run of 1,000 tasks and 14,000 events: the JSON of `query_run_board` is at most 512 KiB. A board with twice the tasks runs the same number of SQL statements and at most 2.1 times the rows read and the wait-sweep steps (`query_run_board_work`). No test asserts the time.
- Time target, not asserted in a test: `query_run_board` takes at most 250 ms in release on such a run. `horch ledger facts --work` measures it on a real ledger.

---

## 6. HTTP server and API contract (`crates/horch/src/cmd/telemetry/server.rs`)

### 6.1 Server architecture (`server/http.rs`)

- No HTTP server crate: `server/http.rs` parses HTTP/1.1 on a `std::net::TcpListener` ([ADR 0207](../adr/0207-the-telemetry-server-serves-each-connection-on-its-own-thread.md)).
- Bind address: `127.0.0.1:<port>` ONLY.
- Threading:
  - 1 acceptor thread. It gives each connection its own thread, at most 64 open connections; the 65th gets `503 Service Unavailable` without a wait on the acceptor thread.
  - Each request head and body must arrive within 30 s of the previous reply, or of the connect. Else the connection closes.
  - The parser refuses with `400`: a head over 16 KiB, more than 100 headers, a line without CRLF, a control byte other than tab, a header name that is not a token, `Transfer-Encoding`, 2 different `Content-Length` values, a `Content-Length` that is not only digits.
  - SSE connections (`GET /api/stream`) are handed off to dedicated lightweight stream threads (max 16 concurrent subscribers; returns `503` if limit reached) so long-lived streams never occupy request workers.

### 6.2 Security and headers

**Host check (every request — GET and POST)**:
- Require exactly 1 `Host` header, equal to `127.0.0.1:<port>` or `localhost:<port>` (case-insensitive hostname, exact port match). `Origin` and `X-Horch-Token` must also appear at most 1 time.
- Otherwise return `403 Forbidden` with `{"error":"invalid Host header"}`.

**Write protection (every POST request)**:
1. `Host` check passes.
2. `Origin` header MUST be present and equal `http://127.0.0.1:<port>` or `http://localhost:<port>`.
3. `X-Horch-Token` header MUST be present and match the write token via constant-time byte comparison. `POST /api/unlock` is the only route that does not need it.
4. Any failure returns `403 Forbidden` with `{"error":"forbidden"}`.
5. Request body size capped at `64 KiB` (`413 Payload Too Large` if exceeded).

A `POST` to `/api/runs` or any path under it answers `405` with `{"error":"the run board is read-only: use GET"}` after the `Host` check, before the write protection. A method other than `GET` and `POST` answers `405` on every path.

**Security headers**:
- All responses include `X-Content-Type-Options: nosniff` and `Cache-Control: no-store` (except `/api/stream` which sets `Cache-Control: no-cache`).
- `GET /` includes:
  `Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'`
- No CORS (`Access-Control-Allow-Origin`) header is ever sent.
- Error responses for `/api/*` always return JSON: `{"error": "<human-readable message>"}`.

### 6.3 Routes

#### `GET /`
- Returns `200 OK`, `Content-Type: text/html; charset=utf-8`.
- Serves embedded `crates/horch/ui/index.html` with:
  - `<meta name="horch-url" content="http://127.0.0.1:<port>">`
- The page takes `#key=` out of the address before it does anything else, sends the key to `POST /api/unlock` and keeps the token in memory only. A page with no token only reads: a write fails with a message that names `horch telemetry open`. So does a page after a reload, and a page of an older collector.

#### `POST /api/unlock`
- Body `{"key": "<key>"}`. Protected by `Host` and `Origin`.
- `200` with `{"token": "<token>"}` for a key that was not used before, `403` for a wrong or used key, `400` for a body with no key.

#### `GET /assets/<path>`
- Serves embedded static files via a compile-time match table (`include_bytes!`):
  - `styles.css`, `runs.css` -> `text/css; charset=utf-8`
  - `app.js`, `api.js`, `state.js`, `charts.js`, `format.js`, `views/*.js`, `views/runs/*.js`, `drawers/*.js` -> `text/javascript; charset=utf-8`
- Rejects any path containing `..` or unknown asset with `404 Not Found`.

#### `GET /api/snapshot`
Returns `200 OK`, `application/json`:

```json
{
  "snapshot": {
    "schema": 1,
    "generated_at": "2026-12-01T18:00:00Z",
    "collector": { "pid": 46901, "version": "0.5.3", "started_at": "2026-11-27T10:00:00Z" },
    "pools": { "...": "merged PoolReading map (with probe_used, manual, manual_state)" },
    "live": [ "...LiveRow (with run field added)..." ],
    "rollups": { "5h": {}, "today": {}, "7d": {} },
    "insights": { "orchestrator_share": 0.27, "cache_hit": 0.91, "idle_spend_share": 0.06, "top_plan": "..." },
    "unread": [ { "record_id": "...", "role": "...", "agent": "...", "reason": "...", "project": "/Users/x/multi-herdr", "teammate": "opus", "pool": "claude", "last_event_at": null } ],
    "projects": 2
  },
  "overrides": { "schema": 1, "overrides": [], "state_overrides": [] },
  "server": {
    "url": "http://127.0.0.1:4690/",
    "port": 4690,
    "pid": 46901,
    "version": "0.5.3",
    "started_at": "2026-11-27T10:00:00Z",
    "uptime_sec": 374400,
    "tick_count": 187200,
    "last_tick_ms": 11.4,
    "last_error": null,
    "tick_samples": [
      { "ts": "2026-12-01T17:58:00Z", "total_ms": 14.2, "phases": { "read": 4.1, "build": 3.0 } }
    ],
    "files": [
      { "name": "events-*.jsonl", "bytes": 1248900, "file_count": 35, "starts_at": "2026-10-28" },
      { "name": "invocations-*.jsonl", "bytes": 189400, "file_count": 2, "starts_at": "2026-11-01" },
      { "name": "quota-history-*.jsonl", "bytes": 42100, "file_count": 2, "starts_at": "2026-11-01" },
      { "name": "cursors.json", "bytes": 165000, "file_count": 1, "starts_at": null },
      { "name": "snapshot.json", "bytes": 98200, "file_count": 1, "starts_at": null },
      { "name": "quota.json", "bytes": 2900, "file_count": 1, "starts_at": null },
      { "name": "quota-overrides.json", "bytes": 412, "file_count": 1, "starts_at": null }
    ],
    "policy": { "...effective Policy object..." },
    "data_coverage": {
      "events_since": "2026-10-28T00:00:00Z",
      "invocations_since": "2026-10-28T00:00:00Z",
      "invocations_complete_since": "2026-12-01T18:00:00Z",
      "quota_history_since": "2026-12-01T18:00:00Z"
    }
  },
  "filter_options": {
    "projects": ["/Users/x/multi-herdr"],
    "pools": ["claude", "codex", "google", "opencode-zen", "local"],
    "teammates": ["orchestrator", "opus", "sonnet"],
    "runs": ["telemetry-ui"]
  }
}
```

#### `GET /api/stream`
- Returns `200 OK`, `Content-Type: text/event-stream; charset=utf-8`, `Cache-Control: no-cache`, `Connection: keep-alive`.
- On connect, immediately sends `event: snapshot\nid: <seq>\ndata: <compact /api/snapshot JSON>\n\n`.
- On every subsequent changed snapshot, override write, or live-pane metric change, emits a new `event: snapshot` frame.
- Sends `: keepalive\n\n` every 15 seconds while idle.

#### `GET /api/series`
- Query params: `metric` (`cost|tokens|fresh|cache_read|output|events`, default `cost`), `bucket` (`5m|1h|1d|1w|auto`, default `auto`), `from`, `to`, `by` (optional event key), `filter`.
- Returns `200 OK`:
  ```json
  {
    "metric": "cost",
    "bucket": "1d",
    "from": "2026-11-02T00:00:00Z",
    "to": "2026-12-01T18:00:00Z",
    "data_starts_at": "2026-10-28T00:00:00Z",
    "buckets": ["2026-11-02T00:00:00Z", "..."],
    "series": [
      { "key": "opus", "values": [12.40, 18.10], "total": 30.50, "unpriced_events": 0 }
    ]
  }
  ```

#### `GET /api/breakdown`
- Query params: `from`, `to`, `by` (1 key or 2 comma-separated keys: `<key1>` or `<key1>,<key2>`), `filter`.
- Returns `200 OK`:
  - 1 key:
    ```json
    {
      "from": "...", "to": "...", "by": ["teammate"], "data_starts_at": "...",
      "rows": [
        {
          "key": "opus",
          "tokens": { "input": 100, "cache_write_5m": 0, "cache_write_1h": 50, "cache_read": 9000, "output": 400, "reasoning": 80 },
          "cost_usd": 41.20,
          "share": 0.48,
          "records": 12,
          "done": 10,
          "cache_hit": 0.93,
          "cost_per_done": 3.80,
          "median_minutes": 24.5,
          "unpriced_events": 0,
          "events": 310
        }
      ],
      "unpriced": [ { "model": "...", "events": 2, "tokens": {}, "last_event_at": "2026-12-01T17:42:10Z" } ],
      "totals": {
        "tokens": {},
        "cost_usd": 85.80,
        "records": 28,
        "done": 22,
        "cache_hit": 0.91,
        "cost_per_done": 3.55,
        "orchestrator_share": 0.27,
        "idle_spend_share": 0.04,
        "unpriced_events": 0,
        "events": 655
      }
    }
    ```
  - 2 keys (`by=teammate,project`):
    ```json
    {
      "from": "...", "to": "...", "by": ["teammate", "project"], "data_starts_at": "...",
      "row_keys": ["opus", "sonnet"],
      "col_keys": ["/Users/x/multi-herdr"],
      "cells": [
        { "row": "opus", "col": "/Users/x/multi-herdr", "tokens": {}, "cost_usd": 41.20, "records": 12, "done": 10, "cache_hit": 0.93, "cost_per_done": 3.80, "unpriced_events": 0, "events": 310 }
      ],
      "unpriced": []
    }
    ```

#### `GET /api/invocations`
- Query params: `mode` (`series|breakdown|flows|rhythm|rows`, default `rows`), `bucket` (for `series`, default `auto`), `from`, `to`, `by` (1 or 2 invocation keys), `filter`, `limit` (default `200`, max `1000`), `offset` (default `0`), `sort` (`ts|requested|ran_as|outcome|pool|launch_ms`, default `ts`), `dir` (`asc|desc`, default `desc`).
- Returns `200 OK`:
  - `mode=series`: `{from, to, bucket, complete_since, total, buckets:[...], series:[{key, values:[u64...], total: u64}]}`
  - `mode=breakdown` (1 key): `{from, to, by:[key], complete_since, total, rows:[{key, count, share, spawned, substituted, refused, launch_failed, median_launch_ms}]}`
  - `mode=breakdown` (2 keys): `{from, to, by:[k1, k2], complete_since, total, row_keys:[...], col_keys:[...], cells:[{row, col, count, spawned, substituted, refused, launch_failed}]}`
  - `mode=flows`: `{from, to, complete_since, total, links:[{requested, target, outcome, count}]}` (where `target` is `ran_as` when non-null else `outcome`)
  - `mode=rhythm`: `{from, to, complete_since, total, weekdays:["Sun","Mon","Tue","Wed","Thu","Fri","Sat"], hours:["00",...,"23"], counts:[[u64; 24]; 7]}`
  - `mode=rows`: `{from, to, complete_since, total, limit, offset, rows:[Invocation...]}`

#### `GET /api/sessions`
- Query params: `from`, `to`, `filter`, `q` (case-insensitive substring match against `role`, `teammate`, `via`, `agent`, `model`, `phase`, `plan`, `run`, `task_head`, `project`, `record_id`), `live_only` (`true|false`, default `false`), `sort` (`started_at|cost|tokens|fresh|cache_read|output|minutes|teammate|role|project|model|phase|run|state`, default `started_at`), `dir` (`asc|desc`, default `desc`), `limit` (default `200`, max `1000`), `offset` (default `0`).
- Returns `200 OK`:
  ```json
  {
    "from": "...", "to": "...", "total": 412, "live_count": 9, "limit": 200, "offset": 0,
    "rows": [
      {
        "record_id": "...", "session_id": "...", "role": "sonnet-3", "teammate": "sonnet",
        "via": null, "substitution_reason": null, "kind": "worker", "agent": "claude",
        "model": "claude-sonnet-5", "effort": "medium", "phase": "implementation",
        "plan": "golden-prompts-whitespace", "run": "telemetry-ui", "task_id": "T-4",
        "task_head": "Run horch ledger claim.", "project": "/Users/x/multi-herdr",
        "pool": "claude", "pool_state": "tight", "status": "working",
        "live": true, "idle": false, "done": false,
        "started_at": "2026-12-01T17:12:00Z", "updated_at": "2026-12-01T17:58:00Z",
        "finished_at": null, "minutes": 46.0,
        "tokens": { "input": 100, "cache_write_5m": 0, "cache_write_1h": 50, "cache_read": 9000, "output": 400, "reasoning": 80 },
        "fresh": 150, "cost_usd": 1.42, "unpriced_events": 0,
        "rate_tokens_per_min": 2300.0, "rate_usd_per_hour": 1.85,
        "last_event_at": "2026-12-01T17:58:00Z", "invocation_id": "..."
      }
    ]
  }
  ```

#### `GET /api/session/<record_id>`
- Returns `200 OK` (or `404 Not Found` if `record_id` is unknown):
  ```json
  {
    "session": { "...SessionSummary..." },
    "invocation": { "...Invocation or null..." },
    "task": { "run": "telemetry-ui", "task_id": "T-4", "title": "...", "status": "working" },
    "turns": [
      {
        "index": 1, "ts": "2026-12-01T17:12:14Z", "event_id": "msg_01",
        "model": "claude-sonnet-5", "subagent": false, "delta": false,
        "tokens": { "input": 60, "cache_write_5m": 0, "cache_write_1h": 2502, "cache_read": 91363, "output": 1210, "reasoning": 300 },
        "cost_usd": 0.0412, "cumulative_cost_usd": 0.0412, "context_tokens": 95135
      }
    ],
    "context": {
      "current_tokens": 95135,
      "threshold": 300000,
      "window": 1000000,
      "provisional": false,
      "pending": false,
      "compactions": [
        { "at": "2026-12-01T17:40:00Z", "offset": 412000, "trigger": "auto", "pre_tokens": 168000, "post_tokens": 42000 }
      ]
    }
  }
  ```

#### `GET /api/quota/history`
- Query params: `pool` (optional), `window` (optional), `scope_model` (optional), `from`, `to`.
- Returns `200 OK`:
  ```json
  {
    "from": "...", "to": "...", "data_starts_at": "...",
    "entries": [ { "...QuotaHistoryEntry..." } ]
  }
  ```

#### `POST /api/quota/override`
- Protected by `Host`, `Origin`, and `X-Horch-Token`.
- Request JSON (discriminated by `action`):
  - Set 1 or more window overrides:
    ```json
    {
      "action": "set",
      "pool": "claude",
      "windows": [
        { "window": "5h", "scope_model": null, "used": 0.25, "resets_at": null },
        { "window": "7d", "scope_model": null, "used": 0.85, "resets_at": "2026-12-04T14:00:00Z" }
      ],
      "hold": "until_probe",
      "note": "claude.ai settings page shows 85%"
    }
    ```
  - Force pool state:
    ```json
    {
      "action": "force_state",
      "pool": "claude",
      "state": "exhausted",
      "resets_at": null,
      "hold": "pinned",
      "note": "Marked exhausted"
    }
    ```
  - Clear override(s):
    ```json
    {
      "action": "clear",
      "pool": "claude",
      "window": null,
      "scope_model": null
    }
    ```
- Validation (`400 Bad Request`): unknown pool (must be in `POOLS` or already present in `quota.json`), `used` outside `0.0..=1.0` or NaN/infinite, invalid window syntax, invalid `hold` (must be `"until_probe"` or `"pinned"`), invalid `state` (must be `"ok"`, `"tight"`, or `"exhausted"`), invalid RFC 3339 `resets_at`, `note` longer than 240 chars.
- Side effects: atomically writes `quota-overrides.json`, appends `source: "manual"` line(s) to `quota-history-YYYY-MM.jsonl`, immediately refreshes `SharedState.snapshot` with merged pools, and broadcasts an SSE `snapshot` event.
- Response (`200 OK`): `{"ok": true, "pool": "claude", "reading": { "...merged PoolReading..." }, "overrides": { "...QuotaOverrides..." }}`.

#### Run Board routes (`GET /api/runs*`)

All are read-only `GET` routes ([ADR 0264](../adr/0264-the-run-board-is-read-only-and-serves-only-run-referenced-files.md)). `<slug>` names a task-ledger run. Path and query values are percent-decoded. An unknown run answers `404` `{"error":"no run `<slug>`"}`; an unknown task or chain answers `404` in the same form. A bad parameter answers `400` and names it. Without a task ledger, `/api/runs` answers an empty list and each run route answers `404`; a read never creates the ledger. The first read upgrades a ledger of an older schema, with a backup. When that upgrade cannot run, or the ledger is newer than this horch, each route answers `500` with 1 sentence that names both schema versions and what to do.

| Route | Answer |
|---|---|
| `GET /api/runs[?project=<root>]` | Runs grouped by Herdr workspace (`(no workspace)` for none), active first then newest, with the live orchestrator, `default_run` (newest active, else newest), `default_mode` (`checkin` when a run is active, else `plan`) and `pre_run_ideas`. An active run carries `headline` and `stage_line`; a workspace with more than 1 active run carries `workspace_total_headline`. `pre_run_ideas` lists plan folders that hold a brief, spec or ticket map and match no run; it reads no file content. |
| `GET /api/runs/<slug>/board` | The board: `run`, `headline`, `time_to_land`, `stage_line`, `time_in_state`, `plan_folder`, `milestones`, `batches`, `groups`, `tasks`, `run_files`, `pr_merge_state` and the `verdicts` for `checkin`, `triage` and `plan`. Query: `scope=run\|project` (default `run`), `as_of=<RFC 3339>` (omitted: live), `project_runs=1..50` (default 20). A running task carries its worker's `record_id`; the page reads pane reachability from `GET /api/agents`. In `verdicts.checkin.who_works`, `worktree_group` and `group_worker_count` name a shared worktree and its workers. In `verdicts.triage`, `lanes.lanes_by_worktree` holds 1 lane per shared worktree and 1 for each of the 24 single-task worktrees with the most wait and work time, `lanes.worktree_lanes_hidden` counts the others, `lanes.default_lanes_mode` names the lanes to show first, and the went-well block holds `worktrees_used` and `workers_per_worktree`. |
| `GET /api/runs/<slug>/workflow` | The workflow graph of the run, made from its tasks that name a workflow phase: `workflows` (`id`, `name`), `nodes` (1 per phase: `id` = `<workflow id>/<phase id>`, `title`, `state` as in `horch workflow plan --next`, `task` = the newest task, `tasks`, `teammate`, `skills`, `gate`, `failure` when a task is held after failed attempts, `kind` = `step`, `orchestrator` or `team`, `node` = the id of the node in the workflow file for a team and an orchestrator step, else `null`, and `members` = `task`, `teammate`, `state`, `failure` of each task that a team or a map put in the place of its ticket) and `edges` (`from`, `to`). The lists are empty for a run without a workflow. It always shows the present state. |
| `GET /api/runs/<slug>/tasks/<task>` | Task deep dive: trail (no `woke` events; text capped at 240 characters, `DONE` at 4,000), workers, finish steps, waits (`recorded_waits` with the reason and cause of each recorded span, `waits` as derived from claims), `holds`, `questions` with their answers, changed files (recorded first, else from git), `conflicts` with their files, compactions, estimate and the files the run names for the task. `<task>` is `T-<n>` or a task id. |
| `GET /api/runs/<slug>/resource?path=<encoded>[&scope=]` | File or folder deep dive: the tasks whose `Own` overlaps `path`, their waits, the matching causes with a remedy, and `god_file` when the path is a god file. A missing `path` answers `400`. |
| `GET /api/runs/<slug>/chains/<id>` | Chain deep dive: the ordered items of a serial chain with link waits and shared paths. `<id>` is `longest` or an index. |
| `GET /api/runs/<slug>/file?path=<encoded>[&task=T-<n>]` | Read-only file viewer, below. |

**File route.** The allowed set comes only from the rows of the run: `tasks.task_file` and local `tasks.spec_ref`, worker and `handoff: ` event paths, finish-step evidence and run-gate logs. A ticket that is missing on disk is served from `ticket_snapshot` (`source: "snapshot"`). The route refuses, also when a row names the path: a transcript or `*.jsonl` file, a harness transcript directory, a spawn prompt, brief, bundle or pane screen, a path with `..` or a symlink that leaves the project root, `<state_root>/handoffs/` or `<ledger_dir>/evidence/`, a non-regular file and a binary file. The answer is JSON `{"path", "kind", "source", "content", "truncated", "total_bytes"}` with at most 256 KiB of UTF-8 text.

| Case | Status and `error` |
|---|---|
| Path not named by the run | `403` `file is not referenced by run `<slug>`` |
| Refused kind, root escape or binary | `403` `file kind is not allowed on the run board` |
| Named file gone, no snapshot | `404` `recorded file is no longer on disk` |

#### `GET /api/agents`
Returns `200 OK`: `{"rows": [...]}`, 1 row per row of `snapshot.live` that has a record, sorted by state (`needs_input`, `working`, `idle`, `finished`), then project, role and record id.

- Row fields: `record_id`, `role`, `teammate`, `via`, `kind`, `agent`, `model`, `project`, `run`, `task_id` (the task-ledger task of the record, else `null`), `phase`, `pool`, `task_head`, `cost_usd`, `unpriced_events`, `started_at`, `last_event_at`, `state`, `agent_status`, `backend`, `workspace_id`, `pane_id`, `reachable`.
- The server asks the pane host of each record for 1 pane list per workspace (3 s limit per call). `reachable` is true when that list holds the record's pane. `agent_status` is the status the pane host reports for it (`idle`, `working`, `blocked`, `done`, `unknown`), else `null`.
- `state`: `finished` when the execution is no longer live. Else `needs_input` for `blocked`, `working` for `working`, `idle` for `idle` and `done`. With no such status, the live row decides: `idle` when it is idle, else `working`.
- A pane host that does not answer gives rows with `reachable: false`. The route still answers 200.

#### `POST /api/focus`
- Protected by `Host`, `Origin`, and `X-Horch-Token`.
- Body: `{"record_id": "<id>"}`, with no other key. A body of another shape answers `400`.
- The record must be in the live list: else `404` `{"error": "no live session ..."}`. A record with no pane answers `409`.
- Runs `PaneHost::agent_focus` for the record's backend and pane: `herdr agent focus <pane>`, or `herdr-app do pane.focus` on hc.
- Returns `200 OK`: `{"ok": true, "pane_id": "...", "backend": "herdr"}`. A pane host error answers `502` with the error text.
- This is the only route that moves focus ([ADR 0210](../adr/0210-the-collector-focuses-a-pane-only-when-the-operator-clicks-jump.md)).

#### `POST /api/refresh`
- Protected by `Host`, `Origin`, and `X-Horch-Token`.
- Signals the tick thread to execute an immediate tick with forced quota probing (`Probing::Force`, respecting probe timeouts).
- Waits up to 15 s for completion (or returns `202 Accepted` if still running), broadcasts updated SSE `snapshot`, returns `200 OK`: `{"ok": true, "generated_at": "..."}`.

#### `GET /api/skill-graph/skill/<id>` and `GET /api/skill-graph/teammate/<name>`
- The skill route gives the skill links of the skill in `outgoing` and `incoming`, each with `from`, `to`, `type` (`depends_on`, `specializes`, `composes_with`, `similar_to`, `conflicts_with`), `class`, `when` (a list of conditions) and `reason`. `teammates` holds the links of the teammates to the skill.
- The teammate route gives the same teammate links from the side of the teammate, in `links`.

#### Workflow routes (`/api/workflows*` and `/api/workflow-parts*`)

`server/workflows.rs` serves the built-in workflows and the named workflows of the operator. A named workflow is a graph file that `horch_core::workflows::named` reads and writes in `<data root>/workflows/`. The server makes no path of its own.

| Route | Answer |
|---|---|
| `GET /api/workflows` | `{"workflows": [{"id", "name", "description", "source", "nodes", "skills", "teammates", "problems", "revision"}]}`. `source` is `yours` or `built-in`. `nodes` and `problems` are counts. `skills` and `teammates` are sorted lists of ids, also those of a team and of a fallback. A copy also has `fork_of`, the id of its original, and `not_fired: true` when no live test proved the original. A file that does not parse is in the list with its problem. |
| `GET /api/workflows/<id>` | `{"source", "revision", "graph", "problems", "hints"}`. A problem or a hint is `{"node": "n1" or null, "text"}`. A hint never stops a run. `graph` is `null` when the file does not parse. In a built-in graph the `instructions` of a node are the goal of the phase, a node has no `x` and `y`, and `hints` is empty, except for a workflow that no live test proved. A node of a built-in graph, and a node of a copy that is a phase, also has `phase`, `skills`, `title`, `goal`, `rule`, `done_when` and, when the phase has them, `gate`, `review` and `when`. The keys from `title` on are to read only: a save with them is refused. A team that nobody plans has `reports_only: true`, also to read only. The keys `runs_on`, `fallback`, `orchestrator` and `team` are those of the file ([ADR 0305](../adr/0305-a-workflow-file-holds-the-model-choice-orchestrator-steps-and-teams.md)). |
| `GET /api/workflows/<id>/export` | The file of the workflow as a download (`Content-Disposition`), named `<id>.workflow.json`. A named workflow gives the bytes of its file. A built-in workflow gives a fresh copy of itself. |
| `GET /api/workflow-search?q=<text>` | `{"hits": [{"kind", "id", "name", "source", "score", "reason", "summary"}]}`, and `not_fired: true` for a copy of a workflow that no live test proved, in the order of `horch workflow search`. Drafts are left out. No `q` answers `400`. |
| `GET /api/workflow-parts` | `{"skills": [{"id", "description", "category", "teammates"}], "teammates": [{"id", "description"}]}`. `category` is absent when it is not known. `teammates` of a skill are those that link it, the strongest link first. A teammate that cannot write a report is in neither list. |
| `GET /api/workflow-parts/search?q=<text>` | `{"hits": [{"kind", "id", "description", "why"}]}`: at most 20 hits, the skills first and then at most 5 teammates, each group in the order of `horch skills search`. No `q` answers `400`. |
| `GET /api/workflow-parts/choices?teammate=<id>` | `{"teammate", "default": {"harness", "model", "effort"}, "fallback", "harnesses": [{"harness", "problem", "models": [{"model", "efforts", "needs_approval"}], "unlisted", "falls_away"}]}`. `problem` says why the harness cannot run the teammate and how to repair it. `falls_away` lists what the teammate loses there. No `teammate` answers `400`, an unknown one `404`. |
| `POST /api/workflows/save` | Body `{"graph", "revision"}`. With `revision: null` it makes a new workflow, whose id comes from its name; the `id` in the graph can be empty. With a revision it replaces the file. Answers `{"id", "revision", "problems", "hints"}`. A graph with problems is saved as a draft. The page is the operator, so it can add `approved: true` to a `runs_on`. |
| `POST /api/workflows/fork` | Body `{"from", "name"}`. Makes a copy of the workflow `from` under a free name. Drops each approval of a model and names its node in `hints`. Answers as a save. |
| `POST /api/workflows/import/check` | Body `{"text"}`, the text of a file. Saves nothing. Answers `{"graph", "problems", "hints", "suggested_name"}`, with a name that is free. |
| `POST /api/workflows/import` | Body `{"text", "name"}`. Adds the file under that name and replaces no workflow. Drops each approval as a fork does. Answers as a save. |
| `POST /api/workflows/delete` | Body `{"id", "revision"}`. Answers `{"ok": true, "id"}`. |

- `revision` is the digest of the file. A save or a delete with another revision answers `409` and changes nothing.
- `400`: a body of another shape, an id of a wrong form, a name that is taken, or a graph that breaks a limit or has a cycle. The error names the reason, and `problems` lists each fault of the graph. `403`: the delete of a built-in workflow. `404`: no such workflow. `413`: a body over 64 KiB, or for save, import/check and import a body over 2 times the limit of a workflow file. `500`: a file, the skills or the roster cannot be read.
- An import refuses an unknown key, so a file cannot bring a check, a hook or a command. It also refuses control characters and characters that a person cannot see ([ADR 0300](../adr/0300-a-copy-of-a-workflow-names-the-phases-of-its-original.md)).
- All `POST` routes have the write protection of section 6.2.
- The names and the texts of a graph are data in the JSON answer. The page escapes them.
- The skill links and the search index load 1 time per collector, so a new skill or teammate file shows in `/api/workflow-parts*` after a restart of the collector.

---

## 7. Web UI specification (Observatory D)

The visual reference is `ai_docs/designs/telemetry-ui/mock-d.html`. Every layout, token, chart type, drawer, and interaction matches `mock-d.html`, wired to the live HTTP/SSE API instead of the mockup's seeded data generator, plus the parity fields identified in Section 8.

### 7.1 Design system tokens and responsive rules

**Default theme**: `dark` (`<html lang="en" data-theme="dark">`), persisted in `localStorage` under `horch.telemetry.theme`. Light toggle switches `data-theme="light"`.

| Token | Dark (`:root`) | Light (`[data-theme=light]`) | Role |
|---|---|---|---|
| `--bg` | `#0e1020` | `#f3f0fb` | Page canvas |
| `--panel` | `#14172b` | `#f7f4ff` | Header, cards base, dialogs |
| `--raised` | `#191c35` | `#fcfaff` | Card gradient top, drawer facts, tooltips |
| `--control` | `#1d213b` | `#eee7fa` | Inputs, buttons, row hover |
| `--ink` | `#f4f2ff` | `#201833` | Primary text |
| `--muted` | `#b0b4d2` | `#5b526f` | Secondary text, chart axes, table headers |
| `--rule` | `#333957` | `#d6cce6` | Borders, dividers, chart gridlines |
| `--input` | `#737a9d` | `#897d9d` | Control borders, dialog outlines |
| `--accent` | `#c8b3ff` | `#6640ad` | Primary interactive accent, active pills, brush |
| `--accent-ink` | `#21163d` | `#fbf7ff` | Text on accent surfaces |
| `--ok` | `#72e2bd` | `#19634f` | Pool state `ok`, live indicator, override step |
| `--tight` | `#ffd383` | `#855200` | Pool state `tight`, forecast line, threshold |
| `--exhausted` | `#ff99ab` | `#a32448` | Pool state `exhausted` |
| `--cooling` | `#84ceff` | `#145d91` | Pool state `cooling`, reset guide |
| `--broken` | `#f6a5ef` | `#962d80` | Pool state `broken` |
| `--unknown` | `#b0b4d2` | `#5b526f` | Pool state `unknown` |
| `--overlay` | `#0a0b16bb` | `#0a0b16bb` | Modal/drawer backdrop |

**Categorical palette (21 colors, `--c0`..`--c20`)**:
- Dark: `#b8a0ff`, `#68ddc4`, `#f3bc76`, `#78abff`, `#f78eb9`, `#d8de77`, `#99b8ff`, `#f09879`, `#75cbf2`, `#d697f6`, `#a6dc88`, `#f0adcb`, `#ceb78f`, `#92e0a8`, `#9894f4`, `#fa9b9d`, `#8edbcf`, `#b1c5eb`, `#edd093`, `#7ba7be`, `#cf9dbc`.
- Light: `#7755c9`, `#218874`, `#a45814`, `#356ad5`, `#b43c78`, `#777c19`, `#4968a5`, `#ad492d`, `#1a759b`, `#9543b9`, `#427922`, `#a94772`, `#806439`, `#257745`, `#5d55b6`, `#ad4049`, `#2d7f76`, `#506f9f`, `#866918`, `#3b718a`, `#915684`.
- Teammate color assignment is deterministic by sorted roster name hash/index so a teammate keeps the same color across all views, charts, and drawers.

**Typography, spacing, layout**:
- Fonts: `--body: system-ui, sans-serif`, `--mono: ui-monospace, monospace`, `--heading: ui-rounded, system-ui, sans-serif`.
- `font-variant-numeric: tabular-nums` on `body`.
- Type scale: `--xs: .75rem`, `--sm: .9rem`, `--base: 1rem`, `--lg: 1.25rem`, `--xl: 1.56rem`, `--display: 2.44rem` (`h1` is `2rem` at `<= 540px`). `h1` uses `letter-spacing: -.02em`.
- Cards (`.card`) use a flat `--panel` background with no gradient.
- Tables: a column with a number in any row is numeric. Its header and every cell, `—` included, align right. An empty string cell prints `—`. Header buttons have no inline padding, so a header lines up with its cells. An in-cell bar sits under the number at the cell bottom and does not move the text baseline; a value of `0` draws no bar. A focused row draws a 2px `--accent` ring on all 4 sides. `.clip` clips text at `12ch` and `.clip-wide` at `22ch`; the full value is in the tooltip.
- Spacing: `--s1: 4px`, `--s2: 8px`, `--s3: 12px`, `--s4: 16px`, `--s6: 24px`, `--s8: 32px`, `--s12: 48px`; `--radius: 12px`; `--pill: 999px`; `--target: 44px` minimum interactive target height; max shell width `1600px`.
- Breakpoints (verified in design critique at `390px`, `768px`, `1440px`):
  - `<= 1100px`: the System `.two-up.pair-wide` collapses to 1 column.
  - `<= 860px`: `.hero-layout` and `.two-up` collapse to 1 column; `.stats` becomes 3 columns; horizontal padding reduces to `--s4`; the first column of a `.table-scroll` table is sticky, except inside `.drawer-tables`. Wider screens have no sticky column.
  - `<= 540px`: the masthead has 3 rows: brand, then status with the 3 buttons in 1 row, then the nav as 1 horizontally scrolling row with scroll snap and no scrollbar. The server URL is hidden. The active nav pill scrolls into view. Stacked brush/heading; `.stats` and `.drawer-stats` become 2 columns; `.filters` becomes 2-column grid with full-width selects; `.drawer-tables` becomes 1 column; `#drawer` full-width `border-radius: 0`; charts horizontally scroll with `min-width: 540px`. The page never scrolls sideways.
- `@media (prefers-reduced-motion: reduce)`: disables all animations and transitions.

### 7.2 Global chrome, URL state, and interactions

1. **Masthead (`<header>`)**: a 2-column grid (brand, connection) with `--s3` vertical padding. The nav has its own row under them at every width, because 10 views do not fit beside them. The header holds the masthead, then the scope bar: the brush and, under it, the filter bar.
   - Left: Observatory SVG mark + `Observatory by horch` + live fleet/pane count summary (`N fleets · M live panes · HH:MMZ`).
   - Second row: `<nav aria-label="Telemetry views">` pill buttons: `Overview`, `Agents`, `Runs`, `Pools`, `Teammates`, `Sessions`, `Explore`, `System`, `Skill Graph`, `Workflows`. The `Runs` view hides the time brush and the filter bar.
   - Right (`.connection`): server URL (`http://127.0.0.1:<port>`), live SSE status pill (`collector live` green / `reconnecting…` amber / `disconnected` red), `Refresh` button (`POST /api/refresh`, shows `Refreshing…` while in flight), and `Light`/`Dark` theme button, and the `?` help button.
2. **Global 35-day time brush (`.brush-wrap`)**:
   - Label `Time range` + `Drag to select · UTC`.
   - Interactive SVG (`1000×44`) plotting 35-day daily spend contour (`/api/series?metric=cost&bucket=1d&from=<now-35d>&to=<now>`).
   - Pointer drag selects a custom `[from, to]` range (minimum 15 minutes); keyboard `ArrowLeft` / `ArrowRight` shifts the active window by 1 day; hover shows `Mon D · $X.XX` tooltip; footer row shows start date, selected range dates joined by ` – `, and end date in UTC.
3. **Global filter bar (`.filters`)**: in the header under the brush, as the 2nd row of the scope bar. At `> 1100px` the selects and the chips share 1 row.
   - Each select is `14rem` wide and `Time` is `8rem` wide (`100%` at `<= 540px`).
   - Selectors: `Time` (`5h`, `Today`, `7d`, `30d`, plus `Brush selection` when custom), `Project` (`All projects` + disambiguated project names), `Pool` (`All pools` + pools), `Teammate` (`All teammates` + teammates).
   - Active filter chips (`.chips`): 1 removable chip (`<label> ×`) per active filter (including cross-filters like `date`, `hour`, `weekday`, `model`, `phase`, `run`, `plan`, `outcome`, `requested`, `ran_as`) and custom brush range.
   - **URL state sync**: View, time range (`range` or `from`/`to`), all active `filter` pairs, `stack`, and Explore pivot parameters (`metric`, `rows`, `cols`, `bucket`, `plot`) live in `window.location.search` (updated via `history.replaceState` / `pushState` on view change) so any view or pivot is bookmarkable and shareable across tabs.
   - **Run Board state** (read only on `view=runs`; leaving the view drops it): `run`, `mode=checkin|triage|plan`, `board=verdict|map|workflow` (`workflow` opens `verdict` when the run came from no workflow), `scope=run|project`, `as_of=<RFC 3339>`, `lanes=worktree|resource` (the Triage lanes; without it, `worktree` when the run has a shared worktree, else `resource`), `chain=1` (longest-chain overlay), `unfold` (repeated) and `dive` (repeated, in stack order: `task:`, `file:`, `chain:`, `group:`). Graph parameters such as `mode=skill` apply only to `view=skill-graph`, so the 2 `mode` values do not collide. A slider move replaces the history entry; a view change or a deep-dive push or pop adds one.
4. **Cross-filtering**:
   - Clicking any chart segment (stream layer, stacked bar, heat map cell, calendar day cell, Sankey node/ribbon, pool name, model row, legend pill) adds that `key:value` filter to the global filter bar.
5. **Keyboard shortcuts**:
   - `/` focuses the global filter bar (`#range`), when no input/select/textarea or modal dialog is focused.
   - `g` followed by `o` (Overview), `a` (Agents), `r` (Runs), `p` (Pools), `t` (Teammates), `s` (Sessions), `e` (Explore), `Shift+S` or `y` (System) switches views.
   - `r` triggers `POST /api/refresh` (when no input/dialog is focused).
   - `?` opens/closes a compact keyboard shortcuts help modal. It lists the shortcuts in 2 groups, `Views` and `Actions`, with 1 `<kbd>` for each key of a sequence.
   - `Esc` closes any open dialog/drawer; if none is open, it pops 1 level of a Run Board deep dive, else clears the newest/all active cross-filters.
   - `Enter` on any focusable SVG mark (`tabindex="0"`) activates its click/filter/drawer action.
6. **Tooltips, unpriced markers, and live SSE updates**:
   - Every KPI tile and metric carries its exact definition (`docs/specs/telemetry.md` §9.1) in `data-tip` / `aria-label` shown on hover and keyboard focus.
   - Any cost total that includes unpriced events renders a `*` suffix with a tooltip naming the unpriced event count, tokens, and model(s).
   - **No motion noise on SSE**: When an SSE `snapshot` arrives, live-table numeric cells (`fresh`, `cache_read`, `output`, `cost`, `tpm`) and `Spend today` update **in place** via `data-live="<record_id>"` DOM nodes without destroying scroll position, active sort focus, open dialogs, or form edits. Structural changes (a pane added/removed, pool override changed, new unread notice) update only affected sections without triggering entry animations.

### 7.3 Views

#### View 1: Overview
Answers: *What is the fleet doing and what does it cost right now?*

- Order: heading, Insights strip, hero row, Live panes, 35-day spend calendar, Collector notices.
- **Insights strip (`.card.stats`, 6 tiles + top-plan subtitle/chip)**: directly after the heading.
  1. `Spend today` (UTC midnight to now inside filters, updates live via SSE, `*` if unpriced)
  2. `Orchestrator share` (`orchestrator cost / total cost`)
  3. `Cache hit` (`cache_read / (cache_read + fresh)`)
  4. `Idle spend share` (`idle event cost / total cost`)
  5. `Cost per DONE` (`cost of done sessions / done count`)
  6. `Invocations today` (all launch attempts since UTC midnight inside filters)
  - Plus `Top plan: <slug>` shown as a clickable filter chip in the strip/header when `insights.top_plan` is present (ensuring TUI parity).
- **Hero row (`.hero-layout`, 3fr / 1fr)**: both cards stretch to the same height.
  - **Spend over time** card: Hero figure (`$X.XX[*]` in `--ink` at `2rem`, followed by muted `in selected range`), `Stack by` selector (`teammate`, `phase`, `agent`, `project`, `plan`, `run`, `kind`, `model`, `pool`, `via`, `effort`), smooth SVG stream graph (`/api/series?metric=cost&by=<stack>`), interactive hover tooltips per bucket/layer, clickable legend pills to cross-filter. The legend shows the 10 largest layers and folds the rest into a `+N more` disclosure.
  - **Usage pools** rail: Link `Pool details ↗` -> Pools view. One `.gauge-row` per active pool (filtered by global pool filter; `google` shown when a reading or override exists): 64×64 SVG circular arc gauge (colored by pool state, displaying worst unscoped window `%` or `—`), clickable pool name (cross-filters), state badge (`ok`, `tight`, `exhausted`, `cooling`, `broken`, `unknown`, plus `manual` pill when overridden), subtitle in up to 2 lines, each clipped to 1 line with the full text in the tooltip: line 1 `<window> · <pace>× · <run-out forecast>` or pool note/error such as `no signal · public work only`; line 2 `resets <date> <time>Z · <scope model> <window> <used>%`, plus the cooling time and the manual note. The pool name aligns with the top of the gauge. State badges are lowercase.
- **Live panes** card:
  - Subtitle: `<N> of <M> panes in selection · <F> fleets · updates live`.
  - Sortable table backed by `snapshot.live` (filtered by global filters):
    Columns: `Role` (swatch + `role`, with `>via` badge when substituted; button opens Session drawer), `Project` (disambiguated base name clipped by `.clip-wide`), `Model`, `Phase`, `Run / Plan` (shows `run` or `plan` clipped by `.clip-wide`, tooltip shows both), `Fresh`, `Cache read`, `Output`, `Cost` (`$` with `*` if unpriced), `Tokens/min`, `Pool state` (badge, e.g. `claude:tight`), `State` (`Live` / `Idle`; idle rows dimmed).
  - Numeric columns (`Fresh`, `Cache read`, `Output`, `Cost`, `Tokens/min`) update in place on SSE events.
- **35-day spend calendar** card:
  - Monday-first week × 7-day SVG heat map (`.chart.calendar`, max-width 720 px) of daily UTC spend inside current non-time filters, with a `Less` / `More` scale row. Clicking a cell sets `date:<YYYY-MM-DD>` filter.
- **Collector notices** card:
  - Sortable table merging:
    - Unpriced models (`Signal: "Unpriced model"`, `Record: "<model> *"`, `Reason: "<N> event(s), <T> tokens not in $"`, `Seen (UTC)`)
    - Unread sessions (`Signal: "Unread session"`, `Record: "<role> (<agent>)"`, `Reason: "<unread.reason>"`, `Seen (UTC)`)
    - Collector error notice if `server.last_error` is non-null.

#### View 2: Pools
Answers: *How close is each limit, when does it run out, and what overrides are active?*

- **Closest limits** card (sortable table `pool-summary`, before the pool cards, filtered by global filters): 1 row per pool. Columns: `Pool` (a button that scrolls to the pool card and focuses it), `State` (badge), `Worst %` (the highest `Used` of the pool's windows), `Pace` and `Until reset` of that window. A pool without windows shows `—` in the last 3 columns. At `max-width: 540px` the table hides the `Until reset` column.
- **1 card per pool** (filtered by global filters):
  - Header: `<pool name>` + effective state badge as a pill (`.pool-card h2 .state`) + action buttons: `Set usage`, `Clear override` (disabled when no override active), `Mark exhausted`.
  - Active manual override banner when overridden: `manual` badge + hold (`until next probe` / `pinned`) + `set_at` + operator `note` (or forced state note).
  - **Window grid (`.two-up`)**: 1 `.pool-window` card per active window (unscoped windows like `5h`, `7d` and model-scoped windows like `7d · fable`), sorted by `Used`, high to low. A window is idle when it has no reset time and no usage. The idle windows fold into 1 note under the grid: `No usage and no reset time: <window label>, ...`.
    - Header: `<window label> window`, `Resets <Mon D HH:MMZ>`. A manual window shows `Probe <probe_used>% · Resets <...>` (or `Manual window · Resets <...>` when created on a keyless pool) + `manual` badge.
    - 4-tile `.stats`: `Used` (`%`), `Pace` (`N.NN×`, tooltip: used share / elapsed share), `Headroom / hour` (`N.NN%`), `Until reset` (`Xd Yh` / `Xh Ym`). The first label aligns with the window heading.
    - **Burn-down SVG chart** (backed by `/api/quota/history?pool=<p>&window=<w>`):
      - `Actual` solid accent line (plotted from real `quota-history` points across the current window `[window_start, now]`; falls back to single current reading point if history just started).
      - `Ideal` dashed muted linear reference line (`0%` at window start -> `100%` at reset).
      - `Forecast` dashed tight-colored line extending from `Now` at current pace to `Reset` (clamped at 100%). It shows only after 5% of the window has elapsed.
      - `Manual override` green step segment (`--ok`, stroke-width 3) whenever a `source: "manual"` entry exists in the window, with hover tooltip `Manual override · <before>% -> <after>%`.
      - Vertical cooling-colored reset guide at `Reset`.
      - The chart fits its box at every width (`.chart-scroll.fit`); it does not scroll sideways.
  - 1 legend row per pool card, after the window grid (`.burn-legend`): a 16×2 line sample and the name for `Actual` (solid accent), `Ideal` (dashed muted), `Forecast` (dashed tight) and `Reset` (dotted cooling).
  - Windowless pools (`opencode-zen`, `local`): display `No quota signal · <note/error>` (e.g. `* public work only`, `cooling until <time>`, or `pi --version exited 1`), unless a manual window was added via `Set usage`. A note that starts with `no signal` is written once: `No quota signal (<reason>)`.
  - **Top teammates by spend**: Top 5 teammates consuming this pool in the selected range (`/api/breakdown?by=teammate&filter=pool:<p>`), each a clickable button opening the Teammate detail drawer. It comes after the windows. In a card with no active window, it comes before the idle or no-signal note.
- **Override and refusal history** card:
  - Combined reverse-chronological table (30 rows until `Show all`, sortable; the page asks for at most 1000 refusals and says so when more match) of manual quota history entries (`source == "manual"` from `/api/quota/history`) and refused invocations (`outcome == "refused"` from `/api/invocations?mode=rows&filter=outcome:refused`):
    Columns: `Time (UTC)`, `Pool`, `Action` (`Set usage` / `Mark exhausted` / `Clear override` / `Refused`), `Note`. Clicking a row cross-filters by `pool`.
- **Set usage modal (`<dialog id="override">`)**:
  - Opened by `Set usage` button on a pool card.
  - For each existing window of the pool: synchronized range slider (`0..100`, label `<window label> window used (%)`) and numeric input (`0..100`, step `0.1`, no visible label, `aria-label` `<window label> window percent`) initialized to current effective `%`. The 2 inputs share 1 centre line.
  - For windowless pools (e.g. `opencode-zen`): includes an optional `Window` selector (`5h`, `7d`, `custom`) + slider/number input so the operator can create a manual window.
  - `Reset time (UTC)` (`datetime-local`, optional — blank keeps probe reset time).
  - `Duration` select: `until next probe` (`until_probe`, default) or `pinned` (`pinned`).
  - `Note` textarea (max 240 chars).
  - `Cancel` and primary `Save` button -> submits `POST /api/quota/override`, closes modal on `200 OK`, shows inline error message on `400`/`403`/`500`, shows toast on success.
  - `Mark exhausted` button on pool card -> immediately posts `{"action":"force_state","pool":"<p>","state":"exhausted","hold":"pinned","note":"Marked exhausted"}` (with undo toast).
  - `Clear override` button -> immediately posts `{"action":"clear","pool":"<p>","window":null,"scope_model":null}`.

#### View 3: Teammates
Answers: *Who is invoked, how often, what happens to their spawns, and what do they cost?*

- Coverage note in heading/subtitle when `invocations_complete_since` is later than `from`: `"Refusals and launch failures complete since <YYYY-MM-DD> UTC"`.
- **Invocations per day** card:
  - Stacked bar chart (`1000×220`, `/api/invocations?mode=series&by=teammate`), subtitle `<N> launch attempts in selected range`, clickable bars and legend pills to cross-filter.
- **Leaderboard** card:
  - Sortable table joining `/api/invocations?mode=breakdown&by=requested` and `/api/breakdown?by=teammate`. Only `Invocations` and `Cost` have in-cell bars (`.cell-track` colored by teammate, none for 0):
    Columns: `Teammate` (button `swatch + name`, clipped to 22ch, opens Teammate detail drawer), `Invocations`, `Cost` (`*` if unpriced), `Cost share`, `Tokens`, `Cost / DONE`, `Cache hit`, `Median min` (`N.N` below 60, else a duration such as `1d 7h`), `Substituted`, `Refused`, `Launch failed`, `Trend` (88×24 SVG sparkline of daily/hourly invocations). Numeric columns align right, also when every value is `—`.
  - Clicking a row (outside the drawer button) cross-filters by `teammate`.
  - The view has no separate trends card: the `Trend` column is the per-teammate sparkline.
- **Requested -> ran as** card:
  - SVG Sankey ribbon flow chart (`/api/invocations?mode=flows`), `REQUESTED` nodes on left, `RAN AS / OUTCOME` nodes on right (`ran_as` teammate or `refused` / `launch_failed`), ribbon thickness proportional to count. Clicking a node/ribbon cross-filters by `requested`, `ran_as`, or `outcome`.
- **Invocation rhythm** card:
  - 7-weekday (`Sun`..`Sat`) × 24-UTC-hour (`00`..`23`) SVG heat map (`/api/invocations?mode=rhythm`). Clicking a cell cross-filters by `weekday` and `hour`.

#### View 4: Sessions
Answers: *What did each pane do across the day and across all records?*

- **Session timeline** card:
  - Header control: `Day (UTC)` `<input type="date">` bounded to `[from, to]`.
  - Scrollable SVG bubble-and-span timeline (`.timeline`, max-height 480 px) of sessions overlapping the chosen UTC day: 1 lane per session (`role` label on left), 3-hour UTC vertical guides (`00:00`..`24:00`), horizontal duration bar + start bubble sized by `sqrt(cost)` and colored by teammate. Clicking any lane opens the Session detail drawer.
- **Session records** card (second, before Live sessions):
  - Header control: `Search sessions` input (`q` param: matches role, teammate, via, agent, model, phase, plan, run, task, project). Subtitle `<N> matching sessions`.
  - Sortable, paginated table (default 200 rows, with page controls under the scroll box when `total > limit`), backed by `/api/sessions`. The scroll box is at most `min(70vh, 640px)` tall with a sticky header row. Only `Cost` has an in-cell bar colored by teammate:
    Columns: `Role` (swatch + `role`, tooltip `role · teammate`, with `>via` badge if substituted; opens Session drawer), `Start (UTC)`, `Project`, `Model`, `Phase`, `Run / Plan` (clipped by `.clip-wide`), `Fresh`, `Cache read`, `Output`, `Cost` (`*` if unpriced), `Minutes`, `State` (`Live` / `Idle` / `DONE` / `Closed` / `Failed`).
- **Live sessions** card (last):
  - Same live table columns and in-place SSE updates as Overview `Live panes`, filtered by global filters + session search box. It shows the first 10 rows with a `Show all <N>` control, in the same scroll box as Session records. Clicking a row opens the Session detail drawer.

#### View 5: Explore
Answers: *Ad-hoc questions the fixed views do not answer.*

- **1 pivot card** (`.pivot-card`). Its toolbar row (`.pivot-toolbar`) holds the selects and `Export CSV` on the left (`.pivot-controls`, aligned to the bottom of the selects) and the plot toggle on the right. A note `<Metric> by <Rows> and <Columns> · UTC` and the result follow directly under it.
  - Controls:
    - `Metric`: `Cost`, `Tokens`, `Fresh`, `Cache read`, `Output`, `Events`, `Invocations`.
    - `Rows`: event dimensions (`teammate`, `via`, `phase`, `agent`, `model`, `effort`, `project`, `plan`, `run`, `kind`, `pool`, `role`) or invocation dimensions (`requested`, `ran_as`, `outcome`, `by`, `mode`, `project`, `run`, `pool`, `pool_state`, `teammate`, `agent`, `model`, `phase`).
    - `Columns`: `Time bucket` plus all dimensions valid for the selected metric.
    - `Time bucket`: `All`, `5m`, `Hour` (`1h`), `Day` (`1d`), `Week` (`1w`).
    - `Export CSV` button: downloads a real RFC 4180 `.csv` file (`horch-telemetry-<metric>-<rows>-<cols>.csv`) via `Blob` + object URL and shows a confirmation toast with row count and byte size.
  - Plot mode toggle (`.segmented`, 1 joined control; a 2×2 grid at `<= 540px`): `Table`, `Stacked bars`, `Lines`, `Heat map`. `Lines` is disabled (title `Lines need Columns = Time bucket`) unless `Columns == Time bucket` with a bucket other than `All`; a `plot=lines` URL then falls back to `Stacked bars`.
  - Backed by `/api/series` (when `Columns == Time bucket`) or `/api/breakdown` / `/api/invocations?mode=breakdown` (2-key pivot).
  - Table column order: the row label (clipped to 12ch, full name in the tooltip), `Total`, `Cost share` (cost metric only), then the value columns. A value cell of 0 with no unpriced events shows `—`; the CSV keeps `0` and its own column order (row label, values, `Total`). Sortable headers and `*` unpriced markers.
  - Clicking rows/bars/cells/legend items cross-filters the global filter bar.
  - All pivot controls are persisted in the URL query string.

#### View 6: System
Answers: *Is telemetry healthy, how fast are ticks, what files exist, and what settings are active?*

- Order: Collector stats strip, Collector tick timing, then Effective policy and Data files & coverage side by side (`.two-up.pair-wide`, 1 column at `<= 1100px`), then Unread sessions. The brush stays on this view, so the layout does not move between views.
- **Collector stats** strip (`.card.stats`):
  - `Collector PID`, `Version`, `Uptime`, `Tick count`, `Last tick`, `Started (UTC)`.
- **Collector tick timing** card:
  - No `collector live` badge, because the masthead shows the stream status. A `collector error` badge and an alert show when `server.last_error` is set.
  - SVG line chart (accent line, round ms axis steps) of recent tick durations (`server.tick_samples`, in milliseconds). Dots mark only the newest and the highest sample. Hover tooltips showing total ms and per-phase breakdown (`ledgers`, `resolve`, `read`, `append`, `cursor_save`, `quota`, `build`, `serialize`, `write`).
- **Effective policy** card:
  - All effective `policy.json` settings (`tick_ms`, `retention_days`, `probe_interval_min`, `probe_on_demand_age_min`, `stale_after_min`, `tight_used`, `exhausted_used`, `pace_factor`, `pace_min_used`, `headroom_ratio`, `opencode_cooldown_min`, `balance_mode`) in a read-only key-value list. Each key and value share 1 baseline, and the value is bold.
- **Data files & coverage** card:
  - Sortable table from `server.files` and `server.data_coverage`, sized to its content (`width: auto; min-width: min(100%, 640px)`):
    Columns: `File`, `Files` (count), `Size` (KiB/MiB), `Starts (UTC)` (earliest data timestamp), plus explicit callout of `Invocations complete since` (distinguishing backfilled rows from live-logged refusals) with `--s3` space under it.
- **Unread sessions** card:
  - Table of `snapshot.unread`: `Role` (`—` when it equals the record id), `Agent`, `Reason`, `Last event (UTC)`, `Record ID` (first 8 characters in `--mono`, full id in the tooltip).

#### View 7: Agents
Answers: *Which pane needs me now, and how do I get to it?* It is the 2nd button of the nav. The mockup has no such view.

- Backed by `GET /api/agents`, narrowed by the global filters. The time brush does not apply: the view shows the present.
- A summary line counts each state: `<N> need input · <N> working · <N> idle · <N> finished`.
- 1 card per state that has a row, in that order, titled `Needs input · <N>`, `Working · <N>`, `Idle · <N>`, `Finished · <N>`. No row at all gives 1 note. Filters that hide every row give a note with the number of live panes that they hide.
- Each card holds a sortable table with fixed column widths, so the columns of all cards line up:
  Columns: `Session` (swatch + `role`, with `>via` badge; opens the Session detail drawer), `Task` (`task_head`, and under it what the pane host reports: `Waiting at an approval or a question`, `Working`, `At the prompt`, `At the prompt, not seen yet`), `Project`, `Model`, `Cost` (`*` if unpriced), `Age` (since `started_at`), `Last event`, `Pane`. A session with `run` and `task_id` shows a `T-<n>` chip in `Task` that opens its task deep dive on `Runs`; an orchestrator of a run shows a run chip that opens the run in Check-in mode.
- `Pane` holds a pill button `<pane id> ↗` when `reachable` is true. A click sends `POST /api/focus` and shows the toast `Herdr focused pane <id>. Switch to your terminal window.`, or `Jump failed: <error>`. A row that is not reachable shows the pane id as text with the reason in its tooltip.
- On each SSE `snapshot` the view reads `/api/agents` again. It rewrites its part only when the markup changed, keeps the keyboard focus on the same Jump button, and drops an answer that is older than the newest request. A read that fails keeps the rows under the note `Could not refresh: the present state is not known. Last read at <HH:MM>Z.`, and the next good answer removes the note.

#### View 8: Runs
Answers: *Is the run moving, where did the time go, and what to break down next?* It is the 3rd button of the nav. The reference is mockup D of the run board; the run board is read-only, and `Jump` is its only action on the machine.

- **Run picker**: runs grouped by Herdr workspace, active first, each with its slug, stage badge, status and, when active, headline line. A workspace with more than 1 active run shows a `Workspace total` line. Plan folders with no run fold into `Ideas before build (no run yet)` with `not estimated`.
- **Empty state**: without a task-ledger run, 1 note says that a run shows once the orchestrator starts one with `horch ledger run new`, or a worker queues a solo task with `horch ledger task`.
- **Defaults**: the newest active run, mode `Check-in`; without an active run, `Plan`. Scope is `project` in `Plan`, else `run`. The `Verdict | Map` choice persists in `localStorage` under `horch.telemetry.runBoard.view`; `board` in the URL wins.
- **Run header**: slug, status, run branch and task counts by state. A live active run reloads on each SSE `snapshot`, except with `as_of` set or a deep dive open.
- **Verdict and Map**: each of the 3 modes has a `Verdict` view (answer first, evidence below) and a `Map` view (flow strip and the unfolded resource treemap, colored for the mode).
- **Check-in**: the stage line, the time in each run state (the wait for the merge has its own row) and the headline line (done by work time, tasks and worker-hours left, time to land, waits on you), then `1 · Needs you` (held tasks, open questions to the operator, review and merge gates), `2 · Stuck or blocked` (top 5 rows with who can unblock), `3 · Progress and time left` (with the 3-part time to land: task work, finish tail, expected waiting, labelled `from past runs` until every sample has recorded waits; CI reads `in the merge wait` when past PR merges give that range), the flow strip and `4 · Who works on what, where` with `Jump` and `Copy`. In place of `Jump`, a pane reads `not known` when the request for the live panes failed. An `as of` slider replays the run.
- **Triage**: `1 · Hours by state` with the task hours by wait reason, `2 · The 5 costliest problems`, `3 · What went well`, `4 · How tasks ended`, and timeline lanes `By worktree` or `By resource` with a longest-chain overlay.
- **Plan**: `1 · Verdict`, `2 · Break down first`, `3 · Serial chains`, a folded resource treemap and a `scope` control (this run, or the recent runs of the project).
- **Deep dives** (full page, with a breadcrumb stack; `← Back` and `Esc` pop 1 level): task (trail, workers, finish steps, waits, `Own` against changed files, read-only view of the files the run names), file or folder, chain, and fan-out group.
- **Missing signals** show `not recorded yet` with the reason in a tooltip. A run or task from before the run-facts records keeps that text: an empty recorded list shows only when the records began at most 15 minutes after its start; a total without a part says `at least` or `no estimate`.
- No inline `style` attribute: proportional bars and diagrams are SVG.

### 7.4 Fly-out drawers (`<dialog id="drawer">`)

Right-edge modal sheet (`width: min(720px, 100%)`, `height: 100dvh`), opens over any view, closes on `Close` button, backdrop click, or `Esc`. Preserves sort focus across in-drawer table re-sorts.

#### Fly-out A: Session detail drawer
Backed by `GET /api/session/<record_id>`.
- Optional `← Back to <teammate>` button when opened from the Teammate detail drawer.
Both drawers use 1 order: header with the primary action, a stat strip, the main chart, then the detail and the tables.
- Header: eyebrow `Session detail`, heading button with teammate swatch + `role` (clicking opens the Teammate detail drawer), `Close` button.
- **Summary strip (`.card.stats.drawer-stats.session-stats`, 4 tiles, 2 columns at `<= 540px`)**: `Status`, `Total cost` (`*` if unpriced), `Duration`, `Started UTC`.
- **Identity grid (`.drawer-facts`, 3-column `<dl>`, 2 columns at `<= 540px`)**:
  `Teammate`, `Via` (if substituted, with `substitution_reason`), `Agent`, `Model`, `Effort`, `Phase`, `Project`, `Run`, `Plan`, `Task` (`task_id` + `title`), `Pool`, `Pool state at spawn`.
- **Tokens per turn** card:
  - Stacked bar SVG chart (`640×220`) per turn (`Turn 1`..`Turn N`) by token class (`input`, `cache_write_5m`, `cache_write_1h`, `cache_read`, `output`, plus `reasoning` shown in hover tooltip without double-counting output), with class legend. Subagent turns tagged in tooltip.
- **Cumulative cost** card:
  - Line SVG chart (`640×220`) with right-edge end label (`Total USD`) and header figure (`$X.XX[*]`).
- **Context size** card:
  - Line SVG chart (`640×220`) plotting per-turn `context_tokens` against a dashed `--tight` horizontal line at `context.threshold` (`Compaction threshold`), with header note `<current> / <threshold> tokens` (or `Context unreadable` when unavailable), plus markers for any `compactions` timestamps.
- **Invocation record** card (last):
  - Key-value list (`.kv`) of the linked `Invocation` fields (`Time (UTC)`, `Requested`, `Outcome`, `Reason`, `Pool`, `Pool state`, `Mode`, `Invoked by`, `Project`, `Run`, `Task`, `Launch ms`), or `"No invocation row recorded (predates invocation logging)"` if `null`.

#### Fly-out B: Teammate detail drawer
Backed by `/api/invocations` + `/api/breakdown` + `/api/sessions` filtered to `<teammate>` within the current global time window and filters.
- Header: eyebrow `Teammate`, heading with swatch + teammate name, then the primary button `Filter the page to this teammate` (closes drawer and sets global `teammate` filter) and the `Close` button. The `Runs` view has no filters, so a filter from a drawer there opens `Overview` with that filter as a new history entry, and Back returns to `Runs`.
- **Summary strip (`.card.stats.drawer-stats`, 6 tiles in 3×2)**:
  `Invocations`, `Invocation share`, `Cost` (`*` if unpriced), `Cost per DONE`, `Cache hit`, `Median minutes` (`N.N` below 60, else a duration). Values align when a label wraps.
- **Invocation trend** card:
  - Stacked bar SVG chart (`640×220`) of invocations over time stacked by `outcome` (`spawned`, `substituted`, `refused`, `launch_failed`).
- **Requested as this teammate, ran as** card:
  - Ranked proportional bar list (`.flow-list`) showing each `ran_as` target (or outcome) and count.
- **Two-up tables (`.two-up.drawer-tables`)**:
  - `Outcomes`: sortable table of `Outcome` and `Invocations` count.
  - `Models`: sortable table of `Model`, `Sessions`, `Cost`, `Cache hit` (clicking a model closes drawer and cross-filters page by `model`).
- **Last 20 invocations** card:
  - Sortable table of the 20 most recent invocations where `requested == <teammate>`:
    Columns: `Time (UTC)`, `Ran as` (clickable button opens Session detail drawer with `← Back to <teammate>` when `record_id` exists, else `—`), `Outcome`, `Reason` (clipped by `.clip` at 12ch, full text in the tooltip), `Pool state`, `Model`.

---

## 8. TUI field-by-field parity matrix and removal plan

Every field and interaction implemented in `crates/horch/src/cmd/telemetry/view.rs`, `screen.rs`, and `mod.rs` is accounted for below. The TUI removal ticket MUST verify every row before deleting `view.rs` and `screen.rs`.

### 8.1 Field parity table

| TUI source (`view.rs` / `screen.rs` / `mod.rs`) | TUI field / element | Web UI view(s) & location |
|---|---|---|
| `view.rs:header` | Active fleet count (`N fleets`, live orchestrators) | Masthead summary + Overview `Live panes` subtitle |
| `view.rs:header` | Live pane count (`N live panes`) | Masthead summary + Overview `Live panes` subtitle + Sessions `Live sessions` |
| `view.rs:header` | Current UTC clock (`HH:MMZ`) | Masthead summary + Time brush UTC range |
| `view.rs:header` | Mode (`[collector\|viewer]`) | Masthead connection pill (`collector live`) + System `Collector PID` |
| `view.rs:header` | Active group (`group: G`), window (`window: W`), project (`project: P`) | Global filter bar (`Time`, `Project`, `Pool`, `Teammate`) + Overview `Stack by` + Explore pivot |
| `mod.rs:pool_table` | Pool name (`claude`, `codex`, `opencode-zen`, `google` when reading exists, `local`, extra keys) | Overview `Usage pools` rail + Pools view cards |
| `mod.rs:pool_table` | `5h` unscoped window `%` | Pools view `5h window` card + Overview gauge (when primary/worst) |
| `mod.rs:pool_table` | `7d` unscoped window `%` | Overview `Usage pools` gauge + Pools view `7d window` card |
| `mod.rs:pool_table` | `scoped` (model-scoped window e.g. `fable 3%`) | Pools view dedicated window card (`7d · fable`) + Overview gauge tooltip/subtitle |
| `mod.rs:pool_table` | `state` (`ok`, `ok*`, `TIGHT`, `EXHAUSTED`, `COOLING`, `BROKEN`, `UNKNOWN`) + semantic color | Overview `Usage pools` badge + Pools view pool header badge + `Closest limits` state column |
| `mod.rs:pool_table` | `resets` (short UTC time / `cooling_until`) | Pools view window `Until reset` stat & `Resets <time>` window header + Overview gauge subtitle |
| `mod.rs:pool_table` | `headroom/h` (min unscoped headroom/h `%`) | Pools view window `Headroom / hour` stat |
| `mod.rs:zen_row` | `no signal` / `* public work only` note | Overview `Usage pools` card note + Pools view card note |
| `mod.rs:no_window_row` | Windowless pool `error` / `reason` / `no reading` | Overview `Usage pools` card note + Pools view card note |
| `view.rs:live_cells` | `LIVE` (disambiguated project base name) | Overview `Live panes` `Project` column + Sessions `Live sessions` |
| `view.rs:live_cells` | `role` + `>via` substitution suffix | Overview `Live panes` `Role` column + Sessions `Role` column + Session drawer header/identity |
| `view.rs:live_cells` | `model` | Overview `Live panes` `Model` column + Sessions `Model` column + Session drawer |
| `view.rs:live_cells` | `phase` (`research`/`plan`/`implementation`/`validation`) | Overview `Live panes` `Phase` column + Sessions `Phase` column + Session drawer |
| `view.rs:live_cells` | `plan` (plan slug) | Overview `Live panes` `Run / Plan` column + Session drawer `Plan` fact + Explore `plan` dimension |
| `view.rs:live_cells` | `fresh` (`input + cache_write_5m + cache_write_1h`) | Overview `Live panes` `Fresh` column + Sessions `Fresh` column (live SSE) |
| `view.rs:live_cells` | `c.read` (`cache_read`) | Overview `Live panes` `Cache read` column + Sessions `Cache read` column (live SSE) |
| `view.rs:live_cells` | `out` (`output`) | Overview `Live panes` `Output` column + Sessions `Output` column (live SSE) |
| `view.rs:live_cells` | `$` (`cost_usd` with `*` unpriced marker) | Overview `Live panes` `Cost` column + Sessions `Cost` column (live SSE) |
| `view.rs:live_cells` | `tok/min` (`rate_tokens_per_min`) | Overview `Live panes` `Tokens/min` column + Sessions `Tokens/min` column (live SSE) |
| `view.rs:live_cells` | `state`: `idle` flag + dimmed row style | Overview `Live panes` `State` (`Idle`, dimmed row) + Sessions `Live sessions` |
| `view.rs:live_cells` | `state`: `<pool>:<state>` flag for tight/exhausted/broken/cooling | Overview `Live panes` `Pool state` badge + Sessions `Pool state` badge |
| `view.rs:draw_table` | Table row counter (`rows A-B of N`) | Overview `Live panes` subtitle + Sessions table subtitle |
| `view.rs:rollup_cells` | Windows (`live`, `5h`, `today`, `7d`) | Global filter bar `Time` selector (`5h`, `Today`, `7d`, `30d`, brush) |
| `view.rs:rollup_cells` | All 6 groups (`teammate`, `phase`, `agent`, `project`, `plan`, `kind`) | Overview `Stack by` selector + Explore `Rows` / `Columns` |
| `view.rs:rollup_cells` | `tokens` (total tokens) | Teammates leaderboard `Tokens` + Explore `metric=tokens` |
| `view.rs:rollup_cells` | `$` (`cost_usd` with `*` unpriced marker) | Overview hero figure & stream graph + Teammates leaderboard `Cost` + Explore `metric=cost` |
| `view.rs:rollup_cells` | `share` (`row cost / total cost`) | Teammates leaderboard `Share` + Explore breakdown |
| `view.rs:rollup_cells` | `cache hit` (`cache_read / (cache_read + fresh)`) | Overview `Cache hit` tile + Teammates leaderboard `Cache hit` + Teammate drawer |
| `view.rs:rollup_cells` | `$/DONE` (`cost_per_done`) | Overview `Cost per DONE` tile + Teammates leaderboard `Cost / DONE` + Teammate drawer |
| `view.rs:facts` | Status / error line (`! <error>`, `refreshing…`) | Masthead connection pill, `Refresh` button state, Overview `Collector notices`, toast |
| `view.rs:facts` + `mod.rs:unpriced_line` | `* UNPRICED plus N event(s), X tokens, not in $: <model> <n>, ...` | Overview `Collector notices` `Unpriced model` rows + `*` marker tooltips on costs |
| `view.rs:facts` | `UNREAD <role>: <reason>; ...` | Overview `Collector notices` `Unread session` rows + System `Unread sessions` table |
| `view.rs:insight_line` | `orchestrator_share` | Overview `Orchestrator share` insight tile |
| `view.rs:insight_line` | `cache_hit` | Overview `Cache hit` insight tile |
| `view.rs:insight_line` | `idle_spend_share` | Overview `Idle spend share` insight tile |
| `view.rs:insight_line` | `top_plan` | Overview insights `Top plan` clickable chip |
| `view.rs:on_key` / `screen.rs` | `g`, `w`, `p`, `r`, `?`, `Esc`, table scroll/selection, `q`/Ctrl-C | Global filter bar, Overview `Stack by`, masthead `Refresh` (`r`), help modal (`?`), `Esc` drawer/filter clear, sortable tables, `Ctrl-C` in collector pane |

### 8.2 TUI removal checklist (final implementation ticket)

Executed only after all API, UI, e2e, and visual critique tickets pass:
1. Delete `crates/horch/src/cmd/telemetry/view.rs` and `crates/horch/src/cmd/telemetry/screen.rs`.
2. Remove `TelemetrySub::Render` from `crates/horch/src/main.rs` and `TelemetryCommand::Render` + helper functions used only by `view.rs` from `crates/horch/src/cmd/telemetry/mod.rs` (keeping `pool_table` for `horch quota`!).
3. Remove `ratatui` and `crossterm` from `crates/horch/Cargo.toml`, `crates/horch-core/tests/nfr.rs` (`nfr_05_no_new_runtime_crates`), and `scripts/check-deps.sh`.
4. Delete obsolete TUI render golden files (`crates/horch/tests/golden/telemetry-*.txt`, `crates/horch-e2e/tests/golden/telemetry-e2e.txt`).
5. Update `crates/horch-e2e/tests/scenario.rs` step 9 (replace `horch telemetry render` golden check with an HTTP `GET /api/snapshot` + `GET /` check against the collector) and `docs/specs/telemetry.md` (§12.4 and the `SPC-04`, `SPC-07`, `SPC-08`, `SPC-09` rows) so `scripts/check-req-coverage.sh` and `scripts/verify-telemetry-e2e.sh` pass cleanly.
6. Update `horch telemetry` bare entrypoint to run the collector + HTTP server + compact pane status line when lock is acquired, or print the live URL and exit `0` when lock is held.

---

## 9. Test seams and verification plan

Every layer is verified hermetically with no network access and no real harness binaries (`NFR-01`).

### 9.1 Test seams

| Seam | Mechanism | Purpose |
|---|---|---|
| Clock | `HORCH_NOW` / `clock::now()` | Deterministic timestamps for invocations, overrides, expiry, buckets, and retention |
| State root | `HORCH_STATE_DIR` | Private temp dir per test |
| Quota fixture | `HORCH_QUOTA_FILE` | Deterministic base quota without probing; still merges state-dir `quota-overrides.json` when present |
| Server port | `HORCH_TELEMETRY_PORT` | Set to `0` in parallel tests to avoid port contention on `4690..=4699`; set to an occupied port to test fallback |
| Browser open | `HORCH_BROWSER_BIN` | Fake script/binary capturing argv so `horch telemetry open` tests never launch a real browser |
| Caller attribution | `HORCH_INVOKED_BY` | Explicitly tags `"horch"` (reviewers, comment-removers, steward) and `"respawn"` |

### 9.2 Verification cases (no browser required)

1. **Invocation log (`horch-core` unit + `horch-e2e`)**:
   - Fake-harness spawns produce exactly 1 JSON line for each of the 4 outcomes (`spawned`, `substituted`, `refused`, `launch_failed`).
   - Two concurrent `O_APPEND` writes from parallel threads produce 2 intact, valid JSON lines with no interleaving.
   - 400-day retention prunes old month files and preserves current ones.
   - One-time backfill synthesizes `backfilled: true` rows once, skips already-recorded `record_id`s, and writes `invocations-backfill.json` with `complete_since`.
   - Append failure (e.g. read-only directory) warns on stderr and does not fail the spawn.
2. **Quota overrides & history (`horch-core` unit + `horch-e2e`)**:
   - Pure table tests on `merge_overrides`: `until_probe` active before newer probe and expired after `observed_at > set_at`; `pinned` survives newer probe and expires at `resets_at <= now`; creating a window on `opencode-zen`; `force_state: exhausted|tight|ok` precedence; `probe_used` preserved.
   - `horch quota set claude --state exhausted` causes `horch route opus` to print `SUBSTITUTED:` or `REFUSED:` and `horch quota` to print `(manual)`; `horch quota clear claude` restores `SPAWN:`.
   - Every `set`, `force_state`, and `clear` appends a `source: "manual"` entry to `quota-history-YYYY-MM.jsonl`.
   - Collector tick appends a probe entry to `quota-history-YYYY-MM.jsonl` only when a window/state changes (quiet tick writes 0 bytes).
3. **Query engine (`horch-core` unit)**:
   - Pure table tests for `query_series` (all 6 metrics, all buckets including `auto`, multi-key filters, empty buckets, unpriced counts), `query_breakdown` (1-key and 2-key pivots, `median_minutes`, `cost_per_done`), `query_invocations` (`series`, `breakdown`, `flows`, `rhythm`, `rows` pagination & sorting), `query_sessions` (search `q`, live vs closed, sorting), `build_session_detail` (per-turn cumulative cost, subagent exclusion from context curve), and `query_quota_history`.
   - `nfr_02_the_store_keeps_little_per_event` remains `<= 320 B/event` after adding the 12 interned dimensions on `Row`.
4. **HTTP server & security (`horch` unit + `horch-e2e`)**:
   - Port fallback: when candidate port is already bound by a test `TcpListener`, server falls through to the next port and records the bound port in `server.json` (mode `0600`).
   - `GET` with wrong `Host` (e.g. `evil.example:4690`) -> `403`.
   - `POST /api/quota/override` and `POST /api/refresh`: missing `X-Horch-Token` -> `403`; wrong token -> `403`; missing or foreign `Origin` -> `403`; valid `Host` + `Origin` + `X-Horch-Token` -> `200`.
   - `POST /api/unlock`: the key of `horch telemetry open` -> `200` 1 time, then `403`; missing or foreign `Origin` -> `403`; no value in the page or in `server.json` can write.
   - `GET /` returns `200`, holds no token, sets `Content-Security-Policy` with `frame-ancestors 'none'` and no `'unsafe-inline'`.
   - `GET /api/stream` delivers initial `event: snapshot` and a second `event: snapshot` after `POST /api/quota/override`.
   - Every `/api/*` route tested end-to-end against fixture transcripts and ledgers; state dir + API responses scanned for `TEL-11` sentinels (`SENTINEL-CONTENT`, fixture emails, `acct_`) -> 0 hits.
5. **Start wiring (`horch-e2e`)**:
   - `horch fleet` output contains `telemetry: http://127.0.0.1:<port>/`.
   - `horch telemetry url` prints the URL; `horch telemetry open` invokes `HORCH_BROWSER_BIN` with the URL and a key, and with the plain URL when `server.json` names another address.
6. **UI & visual verification**:
   - ES module syntax check (`node --check` on every `crates/horch/ui/**/*.js` file).
   - Browser pass over all 6 views, both fly-out drawers, Set usage modal, filter bar, brush, and theme toggle against a live local collector with fixture data.
   - Design critique at `390px`, `768px`, and `1440px` viewports in both dark and light themes, fixing any high-cost layout/contrast/overflow findings before TUI removal.
7. **Workspace gates**:
   - `cargo test --workspace --locked`
   - `cargo clippy --workspace --bins --release --locked -- -D warnings`
   - `scripts/check-deps.sh`
   - `scripts/check-req-coverage.sh`
   - `HORCH_TEAMMATES_DIR=teammates horch teammates --check`

---

## 10. Reference build decomposition (proposal for the ticket writer)

The brief proposes 16 units (minus unit 1, this spec). The ticket writer makes the final split; the table below summarizes the file-ownership boundaries and dependency graph so units can run in parallel without merge conflicts.

| Wave | Proposed unit | Primary owned files | Depends on |
|---|---|---|---|
| 1 | Invocation log & spawn/fleet call sites | `horch-core/src/telemetry/invocations.rs`, `horch-core/src/execution/legacy.rs`, `execution/store.rs`, `horch/src/cmd/spawn.rs`, `recipes.rs`, `taskledger_spawn.rs` | Spec |
| 1 | Quota overrides, quota history & CLI | `horch-core/src/routing/quota_override.rs`, `quota.rs`, `snapshot.rs`, `decision.rs`, `horch/src/cmd/quotacmd.rs`, `horch/src/main.rs` (quota subcommands) | Spec |
| 2 | Query engine & `Store::table` dimensions | `horch-core/src/telemetry/query.rs`, `store.rs`, `collect.rs`, `telemetry/mod.rs` | Wave 1 (both) |
| 3 | HTTP server, SSE hub & security | `horch/src/cmd/telemetry/server.rs`, `horch/src/cmd/telemetry/server/http.rs` | Wave 2 |
| 4 | Start wiring, `url`/`open`, briefing & headless pane | `horch/src/cmd/telemetry/mod.rs`, `recipes.rs` (fleet URL print), `horch/src/main.rs` (telemetry subcommands), `teammates/_base/fleet-orchestrator.md`, `golden_prompts.rs` | Wave 3 |
| 4 | UI shell (tokens, layout, brush, filter bar, URL state, API/SSE client, SVG chart primitives, drawers scaffold) | `crates/horch/ui/index.html`, `styles.css`, `app.js`, `api.js`, `state.js`, `charts.js`, `format.js`, `drawers/*` | Wave 3 |
| 5 | View: Overview | `crates/horch/ui/views/overview.js` | UI shell |
| 5 | View: Pools & Set usage modal | `crates/horch/ui/views/pools.js` | UI shell |
| 5 | View: Teammates & Teammate drawer | `crates/horch/ui/views/teammates.js`, `drawers/teammate.js` | UI shell |
| 5 | View: Sessions & Session drawer | `crates/horch/ui/views/sessions.js`, `drawers/session.js` | UI shell |
| 5 | Views: Explore & System | `crates/horch/ui/views/explore.js`, `views/system.js` | UI shell |
| 6 | Hermetic e2e API/start tests + browser smoke pass | `crates/horch-e2e/tests/telemetry_ui*.rs` | Wave 4 + Wave 5 |
| 6 | Visual design critique at 390 / 768 / 1440 px (+ fix tickets) | Critique report & targeted UI CSS/JS fixes | Wave 5 |
| 7 | TUI removal (`view.rs`, `screen.rs`, `ratatui`, `crossterm`, spec/script updates) | `telemetry/view.rs`, `screen.rs`, `mod.rs`, `main.rs`, `Cargo.toml`, `nfr.rs`, `check-deps.sh`, `scenario.rs`, `docs/specs/telemetry.md` | Wave 6 |
| 8 | Documentation (`README.md`, `docs/specs/telemetry.md` pointers, `CHANGELOG.md`) | Docs only | Wave 7 |

---

## 11. Open questions

None (0 open questions). All product and architectural decisions from Part 2 of the brief are settled, and all file formats, HTTP routes, query semantics, UI views, fly-outs, TUI parity mappings, and test seams are fully specified above.
