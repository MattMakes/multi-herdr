# Specification: Daily Work Journal (`work-journal`)

## Problem Statement

When running multiple horch fleets alongside interactive harness sessions across several projects on one machine, the operator has no single place to see what work happened today and what is running right now.

- The task ledger records fleet runs, tasks, claims, progress notes, and `horch done` summaries, while session records track spawned panes, but neither view rolls up a full local day of completed and in-flight work across every project on the machine.
- The operator's own interactive sessions (started directly in Claude Code, Codex, Antigravity, or pi rather than spawned by horch) do not appear alongside fleet work at all.
- While a worker or operator session is mid-turn, the operator cannot tell at a glance what tool it last invoked, when its last hook fired, or what its latest progress note or prompt was.
- Native OpenTelemetry export is not an acceptable foundation: Claude OTel drops the 5m/1h cache split and thinking tokens and stamps personal identity (`user.email`, account ids) on records, and enabling or redirecting native OTel in harness settings would disturb any OTel setup the operator already runs.

The operator wants a machine-local daily work journal that answers two questions for any local calendar day: what bodies of work finished that day (with their session ids and 1-line summaries), and what is currently in flight right now.

## Solution

horch adds a machine-local **work journal** built from two sources already on the operator's machine: the existing SQLite task ledger (plus session records) and a new horch-owned **hook event** log fed by lightweight harness lifecycle hooks.

- **Zero OTel interference**: horch collects live detail strictly through harness hooks and extensions, never through OpenTelemetry. horch never adds, modifies, or removes any native OTel setting in any harness configuration, and never ships an OTLP receiver or OTel crate. Tokens and cost continue to come from harness transcripts (keeping `telemetry.md` D1 intact).
- **Automatic for fleet panes, opt-in for operator sessions**: Every session horch spawns on a hook-capable harness gets horch hooks wired automatically at launch where the harness supports per-launch hook configuration (and falls back to the task ledger wherever a harness lacks a hook or per-launch flag). One reversible opt-in command (`horch hooks install` / `horch hooks remove`) installs or removes horch hooks in the operator's own harness settings so operator sessions appear in the same daily journal, leaving every other setting byte-equal on round-trip.
- **Fast, fail-open hook ingestion**: A dedicated `horch hook` subcommand reads a bounded payload from stdin, extracts only allowlisted non-sensitive fields, appends 1 compact JSON line to `<state root>/telemetry/hooks-YYYY-MM.jsonl` (400-day retention, mode `0600`), and exits `0` within a strict wall-clock budget — even when the state root is missing, read-only, or broken. Heavy work never runs inside a hook.
- **Background summaries for ended operator sessions**: Fleet tasks display their `horch done` summary. When an operator session ends, the singleton telemetry collector runs a background summary call using the smallest Claude model (`haiku`) on the operator's subscription login — with `ANTHROPIC_API_KEY` removed and hook recursion disabled — and caches the 1-line summary. If the call fails or is pending, the entry falls back to the session's first prompt clipped to 1 line.
- **Unified per-day views across every project**: One journal per machine covers every project and filters by project. Days follow the operator's local time zone, and an entry spanning midnight appears on every local day where it had activity (started, was in flight, or ended). The operator reads the journal in three surfaces — a new **Journal** tab on the telemetry web page (backed by a new HTTP endpoint and live SSE updates), `horch journal [--date <YYYY-MM-DD>] [--watch]` printing 1 day as Markdown (with `--watch` for a live terminal view, never writing a markdown file on its own), and 1 compact summary line in the `horch telemetry` collector status block. No full-screen `ratatui` terminal viewer is added; the retired telemetry TUI stays removed.

## User Stories

### Daily journal browsing and filtering

1. As an operator, I want to run `horch journal` with no flags, so that I see today's completed and in-flight work across all projects on my machine in Markdown.
2. As an operator, I want to run `horch journal --date YYYY-MM-DD`, so that I can review the work done on any past local calendar day within retention.
3. As an operator, I want `horch journal` to print Markdown only to stdout and never create daily markdown files on disk, so that my repositories and home directory stay uncluttered.
4. As an operator, I want to run `horch journal --json`, so that I can inspect or pipe the exact structured journal data returned by the telemetry HTTP API.
5. As an operator, I want to filter `horch journal` by project (`--project <path-or-name>`), so that I can focus on 1 repository when I worked on several projects in the same day.
6. As an operator, I want `horch journal` to work even when the telemetry collector is not running, so that I can always read my daily journal directly from the task ledger and hook event log.
7. As an operator, I want a Journal tab on the telemetry web page, so that I can browse any day's fleet runs, tasks, and operator sessions alongside cost and pool headroom.
8. As an operator, I want to switch days in the web UI Journal tab with Previous, Today, Next, and a date picker, so that I can step backward and forward through recent days quickly.
9. As an operator, I want the web UI Journal tab to honor the global Project filter bar, so that choosing a project narrows the journal consistently with every other telemetry view.
10. As an operator, I want the web UI Journal tab to refresh live over the existing SSE stream when hook events, task-ledger progress notes, task completions, or operator session summaries arrive, so that I see live work without manual reloads.
11. As an operator, I want to click a fleet task or session in the web UI Journal tab to open the existing Session detail drawer, so that I can inspect token usage, context, and turns without switching tabs.
12. As an operator, I want journal days to follow my local time zone rather than UTC, so that late-evening work appears on the calendar day I actually did it.
13. As an operator, I want a task or session that spans local midnight to appear on every local day it was active (started, in flight, or ended), so that overnight work is never missing from either day's journal.
14. As an operator, I want 1 journal per machine that covers every project automatically, so that I do not have to configure or aggregate separate journals per repository.

### Fleet work representation

15. As an operator, I want every fleet task I worked on to appear as 1 journal entry grouped under its run, so that related tasks stay organized under the run branch and pull request they belong to.
16. As an operator, I want a run group in the journal to display the run slug, title (when set), project path, run status, run branch, pull request link (when present), and orchestrator session id(s), so that I have full context for the run.
17. As an operator, I want a fleet task that took multiple attempts (for example after a reap or handoff) to remain 1 journal entry listing every attempt's session id in chronological order, so that retries do not fragment 1 piece of work into duplicate entries.
18. As an operator, I want every finished fleet task entry to show its start time, end time, every session id, and its `horch done` summary, so that I have a complete record of what was accomplished.
19. As an operator, I want cancelled fleet tasks that had started work to appear with their start and end times and a clear cancelled status, so that abandoned work is still visible in the day's record.
20. As an operator, I want queued tasks that were never claimed or worked on to be excluded from the daily journal, so that the journal reflects work actually started rather than the backlog.
21. As an operator, I want horch-spawned workers outside a task-ledger run (such as standalone `horch spawn` sessions) to still appear in the journal from their session records and hook events, so that every horch-spawned session is always accounted for.
22. As an operator, I want every spawned worker on Claude Code, Codex, and pi to emit hook events automatically at launch with no opt-in required, so that fleet work has live tool and timing detail out of the box.
23. As an operator, I want OpenCode and Prime fleet workers (and any harness event a harness cannot report) to appear from the task ledger without errors or missing rows, so that mixed-harness fleets still produce a complete journal.

### In-flight work visibility

24. As an operator, I want a dedicated "In flight" view at the top of both the Markdown output and the web UI Journal tab, so that I immediately see everything currently running.
25. As an operator, I want each in-flight fleet task entry to show its active role and harness, every session id, start time, time of the last hook event, last tool name, and latest task-ledger progress note (or last prompt if no progress note exists) cut to 1 line, so that I can tell at a glance what the worker is doing right now.
26. As an operator, I want each in-flight operator session entry to show its harness, project path, session id, start time, time of the last hook event, last tool name, and last prompt cut to 1 line, so that I can track my own active interactive sessions alongside fleet workers.
27. As an operator, I want an in-flight entry whose harness has not emitted any tool hook yet (such as OpenCode or a newly spawned pane) to display its available task-ledger and session-record fields cleanly with `-` for absent hook fields, so that partial data never breaks rendering.
28. As an operator, I want an entry that is still open today to display `"in flight"` in place of an end time, so that finished and ongoing work are unmistakably distinct.

### Operator sessions and reversible opt-in

29. As an operator, I want my own non-fleet interactive sessions on Claude Code, Codex, Antigravity, and pi to remain invisible to horch until I explicitly opt in, so that horch never touches my personal harness settings uninvited.
30. As an operator, I want 1 command (`horch hooks install`) to install horch hooks into each supported harness I use, so that opting in takes a single step.
31. As an operator, I want to optionally target 1 harness with `horch hooks install --harness <name>` and `horch hooks remove --harness <name>`, so that I can opt in or out per harness if I prefer.
32. As an operator, I want `horch hooks status` to report which harnesses have horch hooks installed and which do not, so that I can verify my opt-in state at any time.
33. As an operator, I want 1 command (`horch hooks remove`) to remove exactly the hooks horch installed, leaving every harness settings file byte-equal to how it started when I made no intervening edits, so that opting out is completely clean.
34. As an operator, I want `horch hooks remove` to preserve any settings I edited between `install` and `remove`, removing only the horch-managed hook entries, so that opting out never discards my own configuration changes.
35. As an operator, I want `horch hooks install` and `horch hooks remove` to leave every existing hook and every native OTel setting untouched across all harnesses, so that my own hooks and OTel exporters keep working undisturbed.
36. As an operator, I want running `horch hooks install` twice to be idempotent without duplicating hook entries, and running `horch hooks remove` when not installed to succeed cleanly, so that repeated runs are safe.
37. As an operator, I want each opted-in operator session to appear as 1 journal entry with its harness, project path, start time, end time or `"in flight"`, session id, and 1-line summary, so that my own direct sessions sit alongside fleet runs in the daily journal.

### Background operator session summaries

38. As an operator, I want each ended operator session to receive a concise 1-line summary written by a background Claude `haiku` call on my subscription login, so that my journal reads like a human work log instead of raw first prompts.
39. As an operator, I want the summary model call to run strictly in the background inside the telemetry collector and never inside a harness hook, so that exiting a harness session is always instantaneous.
40. As an operator, I want the summary model call to run with `ANTHROPIC_API_KEY` removed from its environment and with hooks disabled (`--setting-sources ""` and recursion guard), so that it always uses my subscription login and can never trigger an infinite loop of summary hooks.
41. As an operator, I want an ended operator session to display its first prompt cut to 1 line whenever the background summary call is still pending, fails, times out, or cannot run (for example when `claude` is unavailable), so that every entry always has a useful summary.
42. As an operator, I want a failed summary call to be recorded once rather than retried on every collector tick, so that a broken or offline host never spins CPU or burns quota.
43. As an operator, I want operator sessions on harnesses without a `SessionEnd` hook (Antigravity, or a crashed session on any harness) to transition automatically from in flight to ended after an inactivity threshold, so that they still receive a summary and do not remain stuck in flight forever.

### Reliability, safety, privacy, and retention

44. As an operator, I want `horch hook` to exit `0` within its fixed time budget even when the state root is missing, locked, read-only, or full, or when `horch` cannot parse stdin, so that a broken hook never blocks, slows, or fails any harness.
45. As an operator, I want `horch hook` to perform zero locking, zero SQLite access, zero network calls, and zero model calls, so that concurrent tool calls across dozens of panes never contend or add latency.
46. As an operator, I want every hook event to carry a stable id that survives re-reads and collector restarts without creating duplicates, so that counts and timelines stay accurate across crashes and rotations.
47. As an operator, I want hook events never to store email addresses, account ids, credentials, tool input arguments, or tool outputs, and never to write prompt text into existing token-telemetry or quota files, so that personal and sensitive data stays bounded and isolated.
48. As an operator, I want all journal hook logs and summary files to be created with owner-only permissions (`0600` on Unix) under the horch state root, matching the other telemetry files, so that local work history is private to my account.
49. As an operator, I want hook events and cached operator-session summaries to be retained for 400 days (matching the invocation log) and pruned automatically by month file, so that I have over a year of daily journals while disk growth stays bounded.
50. As an orchestrator, I want spawned workers to report hook events automatically with no extra briefing instructions or tool calls required from the worker, so that workers spend zero tokens maintaining the journal.

## Test Seams

Testing relies almost entirely on existing high-level seams in the workspace, introducing only **1 new seam** at the process boundary:

### Existing seams (reused without change)

1. **Process boundary (`RuntimeContext` / `MapEnv`)**: Controls `HOME`, `HORCH_STATE_DIR`, `HORCH_LEDGER_DB`, `HORCH_CLAUDE_BIN`, `HORCH_CODEX_BIN`, `HORCH_PI_BIN`, `HORCH_ANTIGRAVITY_BIN`, `HORCH_TELEMETRY_PORT`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, and `PI_CODING_AGENT_DIR`. Used to isolate hook ingestion, opt-in install/remove, summarizer execution, collector ticks, and CLI commands.
2. **Pinnable clock (`HORCH_NOW` via `clock`)**: Pins UTC timestamps deterministically across `horch hook`, retention pruning, idle-close detection, collector ticks, and `horch journal` default date resolution.
3. **CLI binary seam (`horch` integration tests)**: Runs the real compiled `horch` binary in isolated temp directories to verify `horch hook` time-budget and fail-open behavior, `horch hooks install` / `remove` / `status` byte-equality, and `horch journal --date` Markdown and `--json` output.
4. **Fake harness e2e seam (`horch-e2e` with `fake-claude`, `fake-codex`, `fake-antigravity`, `fake-pi`, `fake-herdr`, `fake-hc`)**: Verifies that spawned workers of each supported harness launch with horch hooks wired, that `fake-claude` handles the background summary call with `ANTHROPIC_API_KEY` absent and fails cleanly to test the fallback, and that the `tiny_http` telemetry server serves `/api/journal` with the existing security checks and SSE updates.
5. **Pure telemetry query seam (`horch-core` telemetry query module)**: Pure function taking an immutable task-ledger snapshot, session records, hook events, summary cache, local date, timezone offset, and `now` to test day filtering, midnight spanning, multi-attempt task grouping, correlation, and in-flight formatting deterministically with zero disk I/O.
6. **Web UI unit test seam (`node --test` UI suites)**: Verifies Journal tab rendering, day navigation, project filtering, in-flight cards, run grouping, and Session drawer triggers without a browser.

### New seam (1 total)

1. **Local timezone offset seam (`HORCH_TZ_OFFSET`, read once in bootstrap into `RuntimeContext` and passed as a `FixedOffset` into the journal query)**:
   - **Why it is needed**: Local-day boundaries and midnight-spanning tests must behave identically on UTC Linux CI runners and macOS developer hosts in non-UTC time zones. Reading the system timezone implicitly inside `horch-core` would make local-day tests host-dependent and violate the architecture rule against ambient environment reads outside `runtime/`.
   - **Where it sits**: At the highest boundary — parsed once in `bootstrap` / `RuntimeContext` (format `[+-]HH:MM`, defaulting to the host's current local offset when unset) and threaded into `horch journal` and the pure journal query function.

## Implementation Decisions

### 1. Confirmed harness hook surfaces and documented gaps

Every supported harness's hook surface was verified against the installed CLIs and documentation on this host. Where a harness cannot report a lifecycle event (or cannot accept per-launch hooks), the journal falls back to the task ledger and session records, and each gap is listed explicitly below.

| Harness | Config for operator opt-in | Config for spawned workers | Supported lifecycle mapping | Confirmed gaps & fallback |
|---|---|---|---|---|
| **Claude Code** (v2.1.339) | `~/.claude/settings.json` (or `$CLAUDE_CONFIG_DIR/settings.json`), top-level `hooks` object | Merged into the single per-launch `--settings` JSON overlay (ADR 0016); runs outside Claude's Bash sandbox | `SessionStart` -> `session_start`; `UserPromptSubmit` -> `prompt`; `PreToolUse` (`*`) -> `tool_start`; `PostToolUse` (`*`) -> `tool_end`; `PostToolUseFailure` (`*`) -> `tool_end` (error); `Stop` -> `turn_end`; `SessionEnd` -> `session_end`. Non-terminal hooks use `"async": true`; `SessionEnd` runs synchronously with `timeout: 2`. | None for the core journal lifecycle. |
| **Codex CLI** (v0.166.0; `features.hooks` stable, enabled by default) | `~/.codex/hooks.json` (or `$CODEX_HOME/hooks.json`), top-level `hooks` object | On Unix, written into the per-launch private `CODEX_HOME/hooks.json` (excluding `~/.codex/hooks.json` from the symlink pass and merging existing hooks when `inherit_plugins` is true) with `--dangerously-bypass-hook-trust` so spawned panes never block on interactive hook trust | `SessionStart` -> `session_start`; `UserPromptSubmit` -> `prompt`; `PreToolUse` (`*`) -> `tool_start`; `PostToolUse` (`*`) -> `tool_end`; `Stop` -> `turn_end`; `SessionEnd` -> `session_end`. Non-terminal hooks use `"async": true`; `SessionEnd` uses `"async": false`, `timeout: 2` (Codex cancels unfinished async hooks at exit). | (1) Hosted tools (e.g., native `web_search`) do not fire local tool hooks; only local tools (`Bash`, `apply_patch`) and MCP tools do. (2) Operator opt-in hooks may require one-time trust approval via Codex `/hooks`; `horch hooks install` prints a 1-line reminder without touching `config.toml`. (3) Spawned Windows Codex workers share `~/.codex` (ADR 0028) and degrade to task-ledger-only unless opted in. (4) Older Codex releases without `features.hooks` enabled by default degrade to task-ledger-only. |
| **Antigravity CLI (`agy`)** | `~/.gemini/config/hooks.json`, top-level named hook group `"horch-journal"` (note: hooks do not live in `settings.json`) | No per-launch CLI hook flag exists on `agy` (`--settings` only overrides `settings.json` keys, not `hooks.json`, and ADR 0031 forbids overriding `HOME`). Spawned Antigravity workers emit hooks automatically when the operator has opted in; without opt-in they appear from the task ledger and session records. | `SessionStart` -> `session_start`; `PreInvocation` -> `prompt` (recorded only when `invocationNum == 0`, reading `lastUserInput`); `PreToolUse` (`*`) -> `tool_start` (`toolCall.name`); `PostToolUse` (`*`) -> `tool_end` (`toolCall.name`, `error`); `Stop` -> `turn_end`. Stdout emits `{}` for non-Stop events and `{"decision":"allow"}` for `Stop` so strict protojson parsing logs zero warnings. | (1) **No `SessionEnd` hook**: `Stop` fires per turn, not at process exit. Fleet tasks end from the task ledger; operator sessions close via collector inactivity timeout. (2) **No per-launch hook flag**: spawned workers without opt-in lack live tool-name detail and show from the task ledger only (see Open Question 2). (3) **Synchronous hooks only**: no `async` flag; relies on `horch hook`'s strict low-latency budget. (4) `--dangerously-skip-permissions` may alter `PreToolUse` delivery on some versions; `PostToolUse`, `PreInvocation`, and `Stop` still report turn activity. |
| **pi** (v1.8.0) | Standalone auto-discovered extension file `~/.pi/agent/extensions/horch-journal.ts` (respecting `$PI_CODING_AGENT_DIR`), leaving `~/.pi/agent/settings.json` untouched | Bundled TypeScript extension written to `<state root>/pi/extensions/horch-journal-<hex>.ts` (mode `0600`, content-hashed like the compaction extension) and passed via an additional `--extension` flag at launch (works alongside `--no-extensions`) | `session_start` -> `session_start`; `input` (excluding `source === "extension"`) -> `prompt`; `tool_execution_start` -> `tool_start`; `tool_execution_end` -> `tool_end` (`isError`); `agent_settled` -> `turn_end`; `session_shutdown` -> `session_end` (skipping `reason === "reload"` so `/reload` does not split a session). Spawns `horch hook` detached/unref'd on mid-session events and with a 500 ms cap on `session_shutdown`, catching all errors silently. | (1) `SIGKILL` / hard crash skips `session_shutdown`; handled by inactivity timeout. (2) Ephemeral `--no-session` runs have no transcript file, so summarization falls back to recorded prompt previews and tool names. |
| **OpenCode & Prime** | Not opted in (no hooks) | Not hooked at launch | Task ledger and session records only | No live `last_tool_name` or `last_hook_at`; in-flight detail comes from task ledger progress notes, worker status, and `last_progress_at`. |

### 2. Hook event log storage and schema (`horch-core` telemetry hook module)

- **Module**: Add a dedicated hook-event module inside `horch-core`'s telemetry subsystem, alongside the existing invocation log and event store. Keep `horch-core` free of ambient environment reads outside the runtime boundary and free of `HarnessKind` matches outside the harness adapters (use a `Capabilities` field on each harness describing hook support and whether the harness emits `SessionEnd`).
- **Storage layout**:
  - Append-only monthly JSONL files under `<state root>/telemetry/hooks-YYYY-MM.jsonl` (UTC month of `ts`), created with owner-only permissions (`0600` on Unix via existing private-file helpers).
  - Each record is serialized as 1 compact JSON line terminated by `\n`, strictly bounded under 4096 bytes, written in a single `write_all` call with `O_APPEND` / `FILE_APPEND_DATA` (no cross-process lock, matching the invocation log's concurrency guarantees).
- **Allowlisted record fields** (every other field from harness stdin is discarded on parse):
  - `event_id`: deterministic stable identifier (24-char lowercase hex SHA-256 prefix). When the harness supplies a call or turn identifier (`tool_use_id` / `toolCall.id` / `turn_id`), derived from `(harness, session_id, kind, call_or_turn_id, tool_name)`; otherwise derived from `(harness, session_id, kind, ts, tool_name, prompt_preview)` plus a short disambiguating counter only when needed within the same millisecond. Re-reading a line from disk always yields the exact stored `event_id`, and readers deduplicate by `event_id` so re-reads, restarts, and duplicate hook deliveries never produce duplicate entries.
  - `ts`: RFC 3339 UTC timestamp from `clock::now_stamp()`.
  - `harness`: `"claude" | "codex" | "antigravity" | "pi"`.
  - `session_id`: non-empty string (`session_id` on Claude/Codex/pi, `conversationId` on Antigravity).
  - `kind`: `"session_start" | "prompt" | "tool_start" | "tool_end" | "turn_end" | "session_end"`.
  - `project`: optional canonicalized project/working directory path (normalized with the same path canonicalization rules as the task ledger when the path exists on disk, else the cleaned raw path).
  - `model`: optional string when provided by the hook payload.
  - `tool_name`: optional string on `tool_start` / `tool_end` (clipped to 80 chars).
  - `tool_error`: optional bool (serialized only when `true` on `tool_end`).
  - `prompt_preview`: optional string on `prompt` only — whitespace collapsed to a single line, control characters stripped, clipped to 200 Unicode scalar characters. Never stores full prompts, tool arguments, tool outputs, email addresses, account ids, or credentials.
  - `record_id`, `worker_id`, `role`: optional fleet correlation hints populated when invoked from a horch-spawned pane.
- **Retention**: 400 days (`HOOK_RETENTION_DAYS = 400`), matching the invocation log. At collector startup and once per UTC day (ADR 0206), delete any `hooks-YYYY-MM.jsonl` whose month's last day is strictly older than `now - 400 days`.
- **Collector tailing**: Add an incremental byte-offset tailer (mirroring `InvocationTail`) inside the telemetry collector keeping the recent 35 days of hook events in memory (evicting older rows while leaving month files on disk for 400 days). Queries for dates older than 35 days read only the overlapping `hooks-YYYY-MM.jsonl` month files on demand without increasing collector RSS or affecting the `<= 320 B/event` token-store memory budget.
- **Privacy boundary with `TEL-11`**: Existing token-telemetry and quota files (`events-*.jsonl`, `invocations-*.jsonl`, `quota.json`, `quota-history-*.jsonl`, `snapshot.json`) never receive `prompt_preview` or journal summaries. Only the dedicated `hooks-YYYY-MM.jsonl` and `journal-summaries-YYYY-MM.jsonl` files hold the bounded 1-line preview and 1-line summary.

### 3. Hook ingestion CLI (`horch hook`)

- **Command shape**: `horch hook --harness <claude|codex|antigravity|pi> [--event <kind>] [--record-id <id>] [--worker-id <id>] [--role <role>] [--state-dir <path>]` (hidden from top-level help or grouped cleanly under hook plumbing).
- **Recursion guard**: If `HORCH_HOOK_SKIP=1` is set in `RuntimeContext`, emit the harness-appropriate no-op stdout and exit `0` immediately without reading stdin or writing any file.
- **Bounded read and fail-open budget**:
  - Read at most 256 KiB from stdin under a strict wall-clock budget of **500 ms** total process work (target < 15 ms typical).
  - Parse stdin using per-harness allowlisted deserializers (handling Claude/Codex snake_case, Antigravity camelCase + `invocationNum == 0` filter for `PreInvocation`, and pi extension JSON).
  - Resolve fleet correlation hints from explicit flags first, then horch pane environment values from `RuntimeContext` (`HORCH_RECORD_ID`, `HORCH_WORKER_ID`, `HORCH_ROLE`).
  - Append 1 line to `hooks-YYYY-MM.jsonl`.
  - On ANY failure (missing/unwritable/locked state root, permission error, invalid JSON, missing `session_id`, budget overrun, I/O error): suppress failure, write the valid no-op stdout for the harness (`{}` for Antigravity non-Stop, `{"decision":"allow"}` for Antigravity `Stop`, empty for Claude/Codex/pi), and **exit `0`**.
  - Never open SQLite, never contact `herdr`, never acquire a `DirLock`, never spawn a child process, and never perform network I/O.

### 4. Opt-in install, remove, and status (`horch hooks`)

- **Commands**:
  - `horch hooks install [--harness <claude|codex|antigravity|pi>]`
  - `horch hooks remove [--harness <claude|codex|antigravity|pi>]`
  - `horch hooks status [--json]`
  - When `--harness` is omitted, `install` targets every supported harness whose binary or config directory is detected on the machine, skips undetected harnesses, and prints a 1-line summary per harness; `--harness <name>` forces a single harness.
- **Managed marker and ownership**:
  - Every hook entry installed by horch invokes the resolved `horch` command (`horch hook --harness <h> ...`) with a recognizable horch signature so horch can distinguish its own hook entries from any operator-defined hooks on the same event.
  - For Claude Code (`~/.claude/settings.json`), Codex (`~/.codex/hooks.json`), and Antigravity (`~/.gemini/config/hooks.json`), horch inserts its hook entries into the existing JSON structure without altering any unrelated keys (including all OTel keys and all pre-existing operator hooks).
  - For pi, horch writes a standalone auto-discovered extension `~/.pi/agent/extensions/horch-journal.ts` (respecting `$PI_CODING_AGENT_DIR`) without touching `~/.pi/agent/settings.json`.
- **Byte-equal round-trip guarantee**:
  - On first install for a config file, horch records a state entry in `<state root>/hooks-install-state.json` (mode `0600`) storing `{ existed_before, pre_sha256, post_sha256, backup_path }` where the pre-install bytes (if the file existed) are stored in `<state root>/hooks-backups/<harness>-<hash>` (mode `0600`).
  - On `horch hooks remove`:
    - If the current config file's SHA-256 still matches `post_sha256`, restore the exact pre-install bytes atomically through the durable file I/O helper (or remove the file if `existed_before` was false), guaranteeing exact byte-equality regardless of original whitespace or key ordering.
    - If the operator edited the file after install (SHA-256 differs), parse the JSON, remove only horch's hook entries (pruning empty arrays/objects only when horch owns them), preserve every other key and edit (including all OTel keys), and write atomically.
    - For pi, remove `~/.pi/agent/extensions/horch-journal.ts` (and remove the `extensions/` directory only if horch created it and it is now empty).
  - Re-running `install` when already installed is idempotent and preserves the original `pre_sha256` / backup from the first install. Re-running `remove` when not installed exits `0` as a no-op.
- **No OTel mutation invariant**: No subcommand of `horch hooks` ever reads, writes, sets, or deletes any OTel configuration key in any harness file.
- **Spawned worker launch wiring**:
  - Claude adapter: inject horch hook entries into the per-launch `--settings` JSON overlay (merging safely with inline settings or reading and merging when a teammate specifies a settings file, while preserving ADR 0016's single overlay and passing `--record-id` / `--worker-id` / `--role` / `--state-dir`).
  - Codex adapter: on Unix, write horch hook entries into `<private CODEX_HOME>/hooks.json` (merging existing operator `hooks.json` when `inherit_plugins` is true) and add `--dangerously-bypass-hook-trust` to the Codex launch arguments.
  - pi adapter: write the content-hashed journal extension `<state root>/pi/extensions/horch-journal-<hex>.ts` (mode `0600`) and pass an additional `--extension <path>` argument alongside the existing compaction extension.
  - Antigravity adapter: documented in Section 1 and Open Question 2 (inherits operator opt-in hooks when installed; task-ledger fallback otherwise).

### 5. Journal query engine (`horch-core` telemetry journal query module)

- **Pure query interface**:
  - Input: immutable `JournalInputs` (runs, tasks, workers, latest task progress events from the task ledger; standalone session records; deduplicated hook events overlapping the target day; cached operator-session summaries), target `NaiveDate`, local `FixedOffset`, optional project filter, and `now: DateTime<Utc>`.
  - Output: `JournalDay` struct (serializable to JSON and renderable to Markdown).
- **Local-day window and midnight spanning**:
  - Convert `[date 00:00:00, next_date 00:00:00)` in the given `FixedOffset` to UTC instants `[day_start, day_end)`.
  - An entry belongs to `date` if and only if its active interval `[started_at, effective_end)` overlaps `[day_start, day_end)` (where `effective_end` is `ended_at` for finished entries, or `now` for in-flight entries when `day_start <= now`) OR it has at least 1 task-ledger event or hook event with `day_start <= ts < day_end`.
  - Future dates (`day_start > now`) return empty lists.
- **Correlation rules**:
  - Hook events link to a fleet task/worker in priority order: (1) matching `worker_id` against `workers.worker_id`, (2) matching `record_id` against `workers.legacy_record_id` or `session_records.record_id`, (3) matching `session_id` against `workers.session_id` or `session_records.session_id`.
  - All attempts (`workers` rows) for the same `task_id` collapse into **1 fleet task entry**, merging all distinct `session_id`s in chronological order and taking the active/latest worker's role, harness, and latest hook state.
  - Orchestrator workers (`workers.kind == 'orchestrator'`) attach their `session_id`s to their parent `Run` group rather than appearing as separate tasks.
  - Spawned workers with no `task_id` (outside a task-ledger run) appear under a "Standalone fleet sessions" group (or runless fleet entries) using their session record's `horch done` summary or live hook state.
  - Any `session_id` in the hook log that matches no fleet worker or session record becomes **1 operator session entry**.
- **In-flight vs. ended determination**:
  - Fleet task: in flight when `task.status` is `running` or `landing`, or any of its workers has a live `WorkerStatus`; ended when `task.status` is `done` or `cancelled`.
  - Operator session: ended when a `session_end` hook event exists (excluding pi `reload`), OR when `now - last_hook_at` exceeds the inactivity threshold (default 30 minutes after a `turn_end` event, or 60 minutes without a `turn_end` event — configurable in `policy.json`). Otherwise in flight.
- **Entry fields**:
  - Fleet task entry: `task_id` (short id, e.g. `T-4`), `title`, `status`, `in_flight`, `started_at`, `ended_at`, `session_ids`, `role`, `persona`, `harness`, `summary` (1-line `horch done` summary when finished; null when in flight), and `live` detail when in flight (`last_hook_at`, `last_tool_name`, `progress_line` = latest task-ledger `progress` event text, falling back to latest hook `prompt_preview`, cut to 1 line).
  - Operator session entry: `session_id`, `harness`, `project`, `model`, `in_flight`, `started_at`, `ended_at`, `summary` (cached model summary, else first `prompt_preview` cut to 1 line, else fallback label), `summary_source` (`"model" | "prompt_fallback" | "pending"`), and `live` detail when in flight (`last_hook_at`, `last_tool_name`, `prompt_line` = latest `prompt_preview` cut to 1 line).
- **Project filter**: Matches canonicalized project root (exact path match, or case-insensitive project directory basename match when the operator supplies a short name on the CLI). Runs with zero matching tasks on that day are omitted.

### 6. Background operator-session summarizer (telemetry collector)

- **Trigger and scheduling**:
  - Runs strictly inside the singleton telemetry collector on a dedicated background worker thread (at most 1 summary process running at a time) so collector ticks never block and NFR-02 budgets stay intact.
  - Each tick checks recently ended operator sessions (ended within the last 7 days, newest first) that have no entry yet in the summary store, and enqueues them onto a bounded channel to the summarizer thread.
- **Summary store**:
  - `<state root>/telemetry/journal-summaries-YYYY-MM.jsonl` (UTC month of `generated_at`, mode `0600`, 400-day retention, pruned alongside `hooks-YYYY-MM.jsonl`).
  - Append-only lines: `{ "session_id", "harness", "generated_at", "status": "ok" | "failed", "summary", "error" }`. Deduplicated by `session_id` (latest wins) when loaded.
- **Model invocation contract**:
  - Uses `claude_bin()` from `RuntimeContext` (honoring `HORCH_CLAUDE_BIN` in tests).
  - Scrubs environment through the single central child-environment scrubber (guaranteeing `ANTHROPIC_API_KEY` is removed in one central place per ADR 0008 and `arc_88_children_are_scrubbed_in_one_place`).
  - Sets `HORCH_HOOK_SKIP=1` on the child process AND passes `--setting-sources ""`, `--tools ""`, `-p`, `--model haiku`, `--no-session-persistence` (when supported) in an empty temporary working directory so the summary call can never load operator hooks, invoke tools, or pollute operator session history.
  - Enforces a strict wall-clock timeout (default 30 seconds); terminates the child process on timeout.
  - Builds a bounded input digest (<= 8 KiB) from the ended session's transcript (found via existing transcript location readers for `(harness, session_id)` — extracting the first operator prompt, subsequent prompts, tool names used, and final assistant text) or, if the transcript is unavailable, from the session's hook `prompt_preview`s and tool names.
  - Sanitizes the model's output to 1 plain line (<= 160 chars, control characters stripped). On any failure, writes `status: "failed"` so the collector does not spin-retry, and the journal query serves the first-prompt fallback.
  - On completion, notifies the collector's `Wake` hub so connected web UI clients receive the updated summary via SSE.

### 7. CLI, HTTP API, and Web UI surfaces

- **CLI `horch journal`**:
  - `horch journal [--date <YYYY-MM-DD>] [--project <path-or-name>] [--json] [--watch]`
  - Validates `--date` strictly as `YYYY-MM-DD` (typed error exit on invalid format). Defaults to local today using `clock::now()` + `RuntimeContext` local offset.
  - Reads the task ledger in read-only mode (if present), session records, overlapping `hooks-YYYY-MM.jsonl` files, and `journal-summaries-YYYY-MM.jsonl` directly — requiring no running collector.
  - Prints clean Markdown to stdout through the quiet-pipe stdout writer (ADR 0140) with sections: Day header (local date + timezone offset, optional project filter), **In Flight**, **Fleet Runs** (each run with its tasks), and **Operator Sessions**.
  - `--watch` refreshes the Markdown view in the terminal periodically until interrupted, providing a live terminal view without a full-screen `ratatui` TUI.
  - Never writes any markdown file to disk.
- **Telemetry collector status block**:
  - Add 1 compact journal summary line (for example, `in flight   <n> tasks, <m> operator`) to the `horch telemetry` collector status block. The retired `ratatui` screen stays removed.
- **Telemetry HTTP API**:
  - New read route: `GET /api/journal` accepting query parameters `date` (`YYYY-MM-DD`, defaults to local today), `tz_offset` (optional `[+-]HH:MM` or minutes offset, defaults to collector's resolved local offset), and `filter=project:<path>` (reusing the existing filter parser).
  - Returns `200 OK` JSON matching `JournalDay` (or `400 Bad Request` on malformed `date`, `tz_offset`, or unknown filter key). Protected by the existing `Host` header check.
  - Reads hook events from the collector's in-memory 35-day tail when the requested day falls within 35 days, and reads overlapping `hooks-YYYY-MM.jsonl` month files on demand for older days (up to 400 days). Reads task ledger rows read-only on request (or cached in `SharedState` refreshed on tick).
- **Telemetry Web UI**:
  - Add a `Journal` view to the top navigation (`Overview`, `Journal`, `Pools`, `Teammates`, `Sessions`, `Explore`, `System`) and register its ES module in the embedded asset table (`ui_assets_serve_every_file` stays green).
  - Displays: date navigation bar (`<`, date input, `Today`, `>`), summary strip (in-flight count, completed tasks, operator sessions), **In Flight** cards with live elapsed/last-hook age, last tool badge, and 1-line progress/prompt text, **Fleet Runs** collapsible cards with task rows (clickable to open the existing Session detail drawer), and **Operator Sessions** table/list with harness badge, project, start/end times, session id, and 1-line summary (with a subtle indicator when showing fallback or pending summary).
  - Honors global `Project` filter and updates live on SSE snapshot ticks.

## Testing Decisions

### What makes a good test

- Tests assert **external behavior and observable contracts only**: CLI exit codes, stdout/stderr output, files written on disk (permissions, byte-equality, JSONL lines), HTTP responses, rendered UI markup, and launched child argv/environment.
- Tests never assert internal helper names, private struct layouts, or implementation details.
- Every test is 100% hermetic (`NFR-01`): no network, no real harness binaries, no real `herdr` daemon, no files touched outside temporary directories, and pinned time (`HORCH_NOW`) and timezone (`HORCH_TZ_OFFSET`).

### Modules to test

1. **Hook ingestion (`horch hook` CLI seam + hook log unit tests)**:
   - Exits `0` within its time budget (e.g. well under 500 ms) when `HORCH_STATE_DIR` is missing, points to a regular file, is read-only (`0500`), or when stdin is empty or malformed JSON.
   - Parses payloads for Claude Code, Codex, Antigravity (including filtering `PreInvocation` to `invocationNum == 0` and emitting valid protojson stdout `{}` / `{"decision":"allow"}`), and pi (skipping `reload` on `session_shutdown`).
   - Enforces privacy: drops unknown fields (emails, account ids, credentials, tool inputs/outputs), clips `prompt_preview` to 1 line <= 200 chars, creates `hooks-YYYY-MM.jsonl` with mode `0600`, and keeps every line under 4096 bytes.
   - Honors `HORCH_HOOK_SKIP=1` by exiting `0` and writing nothing.
   - Stable `event_id`: re-reading month files, restarting the tailer, or ingesting a duplicate event adds zero duplicate records.
   - 400-day retention pruning deletes month files older than 400 days and keeps files inside 400 days.
   - Concurrent appends from multiple threads produce intact, uncorrupted JSONL lines.
2. **Journal query engine (pure `horch-core` query tests)**:
   - Given a fixture task ledger, session records, hook event log, and summary cache, returns exact `JournalDay` entries for a local day: runs with grouped tasks, multi-attempt tasks collapsed into 1 entry with all session ids, standalone spawned sessions, operator sessions, and in-flight entries with `last_hook_at`, `last_tool_name`, and progress/prompt line.
   - Midnight spanning: an entry crossing `00:00` in a non-UTC offset (`-07:00` / `+09:00`) appears on both local days and does not leak onto unrelated days; UTC day boundary differs from local day boundary as expected.
   - Project filtering returns only matching runs/tasks and operator sessions.
   - Idle-close rule transitions an Antigravity (no `SessionEnd`) operator session from in flight to ended once `now` passes the threshold.
   - Hook correlation works both via explicit `record_id`/`worker_id` and via `session_id` fallback when horch env vars are absent.
3. **Background operator-session summarizer (`horch-core` + `fake-claude` e2e)**:
   - Invokes `HORCH_CLAUDE_BIN` (`fake-claude`) with `ANTHROPIC_API_KEY` removed from child env (verified by `fake-claude` asserting its absence and matching `mut_09_*` coverage), `HORCH_HOOK_SKIP=1` set, `--model haiku`, and `--setting-sources ""`.
   - Persists a successful 1-line summary to `journal-summaries-YYYY-MM.jsonl` (mode `0600`) and serves it in subsequent journal queries.
   - When `fake-claude` exits non-zero or times out, records `status: "failed"`, does not retry on the next tick, and the journal entry falls back to the first prompt cut to 1 line.
4. **Opt-in install and remove (`horch hooks` CLI seam)**:
   - For each supported harness (Claude, Codex, Antigravity, pi): starting from a fixture config containing arbitrary key order, custom indentation, existing operator hooks, and native OTel keys (`OTEL_EXPORTER_OTLP_ENDPOINT`, `CLAUDE_CODE_ENABLE_TELEMETRY`, `[otel]`, etc.), running `horch hooks install` then `horch hooks remove` leaves every harness settings file **byte-equal** to the start.
   - No command ever adds, modifies, or removes any OTel key.
   - When the operator edits an unrelated key between `install` and `remove`, `remove` preserves the operator's edit while removing only horch's hooks.
   - Repeated `install` is idempotent; `remove` when absent is a clean no-op; `status` accurately reports installed vs. not installed.
5. **Spawned worker hook wiring (`horch-core` harness tests + `horch-e2e` fake harnesses)**:
   - Spawned Claude, Codex (Unix), and pi workers launch with horch hooks wired into their `--settings` overlay, private `CODEX_HOME/hooks.json` (+ `--dangerously-bypass-hook-trust`), and `--extension` argument respectively, with zero opt-in required.
   - Spawned OpenCode, Prime, and un-opted-in Antigravity workers still launch cleanly and appear in the journal from the task ledger.
   - Launch oracles and architecture scan tests (`arch_scan`, `architecture_doc`, `check-deps.sh`) remain green.
6. **Journal CLI (`horch journal` integration tests)**:
   - `horch journal --date YYYY-MM-DD` prints the expected Markdown for a fixture day (in flight, fleet runs + tasks, operator sessions, midnight-spanning entry) and writes zero markdown files to disk.
   - `horch journal --date YYYY-MM-DD --json` matches the HTTP `/api/journal` JSON schema.
   - `--project` filters output cleanly; invalid `--date` returns a typed error exit code.
7. **HTTP API and Web UI (`horch-e2e` telemetry server tests + `node --test` UI tests)**:
   - `GET /api/journal` returns `200` with expected JSON, validates `Host`, rejects malformed `date`/`tz_offset`/`filter` with `400`, and serves historical days beyond 35 days from disk.
   - `ui_assets_serve_every_file` passes with the new Journal view module registered.
   - `node --test` UI suite verifies Journal view rendering (in flight, fleet runs, operator sessions, empty day, project filter, day navigation, and Session detail drawer link).

### Prior art in the codebase

- Invocation log atomic appends, monthly retention, and incremental tailing: `telemetry_invocations` tests in `horch-core` and `telemetry_ui_invocations` in `horch-e2e`.
- Telemetry collector ticks, `TEL-11` privacy assertions, and crash/re-read dedupe: `telemetry_collect` and `telemetry_readers` in `horch-core`.
- Pure telemetry queries: `telemetry_query_events`, `telemetry_query_invocations`, and `telemetry_query_sessions` in `horch-core`.
- Telemetry HTTP API, security checks, and SSE streaming: `telemetry_ui_api` and `telemetry_ui_security` in `horch-e2e`.
- Harness launch wiring and `FORBIDDEN_ENV` scrubbing: `harness`, `harness_defaults`, `baseline_oracles`, and `mut_09_*` tests in `horch-core`, plus `skills_exposure` in `horch-e2e`.
- Web UI module tests: existing `node --test` suites under `crates/horch/ui-tests/`.

## Out of Scope

- **OpenTelemetry as the token or cost source**: `docs/specs/telemetry.md` D1 stands — OTel drops the 5m/1h cache split and thinking tokens and stamps personal identity on records.
- **Any native OTel export, receiver, or OTLP format**: horch never turns on or changes a harness's native OTel export, never runs an OTLP receiver, and adds no OTel crate, so local OTel setups stay completely undisturbed.
- **A remote backend or any export off this machine**: the journal is strictly local to the operator's machine.
- **Automatic daily Markdown file generation**: `horch journal` prints Markdown to stdout on demand; horch writes no daily Markdown files on its own.
- **Full transcript, tool-argument, or tool-output storage in hook logs**: hook events store only metadata, tool names, and bounded 1-line prompt previews.
- **Per-pane interactive hook approval UI**: Codex operator opt-in relies on Codex's own `/hooks` trust flow.
- **Full-screen terminal TUI viewer**: the retired `horch telemetry` `ratatui` screen stays removed, and no new `ratatui` journal viewer is added.

## Open Questions

1. **Terminal TUI view vs. retired `horch telemetry` screen**
   - **Context**: The brief notes reading the journal in 3 places, including "a journal view in the `horch telemetry` screen" (assuming `horch telemetry` is a `ratatui` screen). In the current codebase, `telemetry-ui` already removed the `ratatui` telemetry screen (`view.rs` and `screen.rs` are gone): `horch telemetry` now displays a 7-line collector status block (`url`, `pid`, `ticks`, `last tick`, `last error`, `Ctrl-C to stop`) and serves the web page, while `ratatui`/`crossterm` remain in `crates/horch` only for `horch review`.
   - **Options**:
     - **Option A (Recommended)**: Deliver the journal in the 2 active surfaces — the Journal tab on the telemetry web page and `horch journal [--date] [--project] [--json]` (optionally adding `--watch` to refresh in the terminal) — plus 1 compact summary line (e.g. `in flight   <n> tasks, <m> operator`) on the 7-line `horch telemetry` collector status pane.
     - **Option B**: Build a new standalone `ratatui` journal viewer invoked via `horch journal --tui`, reusing the `ratatui`/`crossterm` crates already in `crates/horch`.
     - **Option C**: Reintroduce a multi-view `ratatui` TUI into `horch telemetry` alongside the web server.
   - **Recommendation**: **Option A**, because it stays aligned with `telemetry-ui`'s decision to replace the telemetry TUI with the web page while still giving the operator fast, live terminal access via `horch journal`.
   - Decision: Option A (operator)

2. **Spawned Antigravity workers without operator opt-in**
   - **Context**: Verified that `agy` has no per-launch CLI flag for hooks (`--settings` overrides only `settings.json` keys, not `hooks.json`; there is no `--hooks` or `--plugin-dir` flag). Overriding `HOME` breaks Google login (ADR 0031), and writing `<repo>/.agents/hooks.json` would dirty the working tree.
   - **Options**:
     - **Option A (Recommended)**: Spawned Antigravity workers automatically emit live hooks whenever the operator has opted in (`horch hooks install`, which manages `~/.gemini/config/hooks.json`); without opt-in, spawned Antigravity workers appear in the journal from the task ledger and session records (lacking only live `last_tool_name` / `last_hook_at`).
     - **Option B**: Automatically install a horch-managed hook entry into `~/.gemini/config/hooks.json` the first time horch spawns an Antigravity worker, scoped to fire only when `HORCH_RECORD_ID` is present.
   - **Recommendation**: **Option A**, because silently modifying `~/.gemini/config/hooks.json` during a spawn violates Decision 14's strict opt-in boundary for operator config files, and Decision 15 already specifies falling back to the task ledger for harness hook gaps.
   - Decision: Option A (orchestrator)

3. **Inactivity threshold for closing operator sessions without `SessionEnd`**
   - **Context**: Antigravity has no `SessionEnd` hook (only per-turn `Stop`), and any harness can terminate abruptly (`SIGKILL` / closed terminal). An inactivity threshold is needed to mark such operator sessions ended and trigger background summarization.
   - **Options**:
     - **Option A (Recommended)**: Mark ended after **30 minutes** of inactivity following a `turn_end` (`Stop`) event, or **60 minutes** of inactivity if no `turn_end` was recorded; both configurable in `policy.json`.
     - **Option B**: Shorter threshold (10 minutes after `turn_end`), summarizing sooner at the risk of splitting a session when the operator steps away briefly.
     - **Option C**: End-of-day cutoff only (treat unclosed sessions as ended once local midnight passes).
   - **Recommendation**: **Option A**, because 30 minutes avoids premature splits during normal thinking/meeting pauses while still summarizing Antigravity sessions on the same day.
   - Decision: Option A (orchestrator)

4. **Default harness selection for `horch hooks install`**
   - **Context**: Decision 14 asks for 1 command that installs hooks into the operator's settings of each supported harness.
   - **Options**:
     - **Option A (Recommended)**: `horch hooks install` installs hooks for every supported harness (Claude, Codex, Antigravity, pi) whose binary or config directory is detected on the machine, skipping harnesses not present unless explicitly named via `--harness <name>`, and prints a 1-line summary per harness.
     - **Option B**: Write config files for all 4 harnesses unconditionally, creating `~/.codex/`, `~/.gemini/config/`, and `~/.pi/agent/` even if those tools are not installed.
   - **Recommendation**: **Option A**, because it stays a single command for everything the operator actually uses while avoiding spurious config directories for uninstalled harnesses.
   - Decision: Option A (orchestrator)

5. **Do these seams match your expectations?**
   - **Options**:
     - **Option A (Recommended)**: Keep the single new seam — pinnable local timezone offset (`HORCH_TZ_OFFSET` parsed once in `RuntimeContext`) — and reuse existing `RuntimeContext`, `HORCH_NOW`, `HORCH_*_BIN` fake harnesses, pure telemetry query functions, CLI integration harness, and `node --test` UI suites.
     - **Option B**: Introduce additional internal trait seams for the summarizer runner and harness settings file editors so they can be mocked in unit tests without running `fake-claude` or temp files.
   - **Recommendation**: **Option A**, because 1 seam is minimal and using `fake-claude` + temp `HOME` directories tests the real environment scrubbing (`ANTHROPIC_API_KEY` removal) and exact byte-level config round-tripping with zero mock drift.
   - Decision: Option A (orchestrator)

## Further Notes

### Glossary updates (`GLOSSARY.md`)

Tickets implementing this spec should add the following terms under the Telemetry section of `GLOSSARY.md`:

- **Journal**: The per-day list of finished and in-flight work across every project on the machine, built from the task ledger, session records, and hook events.
- **Journal entry**: 1 fleet task (grouped under its run) or 1 operator session on 1 local calendar day.
- **Hook event**: 1 allowlisted lifecycle record that a harness hook or extension appends through `horch hook` into `<state root>/telemetry/hooks-YYYY-MM.jsonl`. Kept 400 days.
- **Operator session**: A harness session that horch did not spawn, recorded in the journal only after the operator opts in with `horch hooks install`.

### Architecture Decision Records to write (`docs/adr/`)

Tickets implementing this spec should record these decisions in `docs/adr/` and index them in `docs/adr/README.md`:

1. **Live work detail comes from harness hooks, never from native OTel export**: Rejected an OTLP receiver and enabling Claude/Codex native OTel export, because enabling OTel would disturb the operator's own OTel setup and Claude OTel drops cache-split/thinking tokens while stamping personal identity.
2. **Ended operator sessions get a background model-written summary**: Rejected summarizing only from the first prompt and git commits. Summaries run in the telemetry collector using `claude --model haiku` with scrubbed environment (`ANTHROPIC_API_KEY` removed) and hook recursion guards, falling back to the first prompt cut to 1 line on failure.
3. **Hook logs and journal summaries are bounded local stores separate from `TEL-11` token/quota files**: Keeps existing token-telemetry and quota files strictly free of prompt text while allowing bounded 1-line prompt previews and 1-line summaries in mode-`0600` journal files with zero emails, account ids, credentials, or tool payloads.
4. **Update or supersede ADR 0038 for pi worker extensions**: ADR 0038 currently states that pi workers load only the horch compaction extension; spawned pi workers will now load both the horch compaction extension and the horch journal extension (both compiled into horch and written under `<state root>/pi/extensions/`).

### Architectural invariants to preserve during implementation

- **No new crate dependencies**: Zero new crates are needed in `horch-core` or `horch` (`chrono`, `serde_json`, `sha2`, `tiny_http`, and `rusqlite` are already allowed in `scripts/check-deps.sh`).
- **Architecture scan tests**: Every new `pub mod` in `horch-core` and every new command file in `horch` must add its row to `docs/architecture.md`; `HORCH_TZ_OFFSET` and `HORCH_HOOK_SKIP` must be read only in `bootstrap` / `runtime/`; `HarnessKind` matching stays inside `harness/` via `Capabilities`; `ANTHROPIC_API_KEY` removal for the summarizer must go through `runtime::process::scrub_child_env` with a `mut_09_*` test.
- **No comments in code (ADR 0004)** and **no dead code (ADR 0198)**: All new Rust, TypeScript, and JavaScript code (including the bundled pi journal extension and UI Journal tab module) must pass `comment_lint.py` and `dead_lint.py`.
