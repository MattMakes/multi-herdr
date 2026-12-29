# Run cost is read from harness transcripts by session id

`crates/horch-core/src/usage.rs` reports what a fleet run cost, read back
from the transcripts of each harness (ImCesar/cezaar#49, extended past
Claude). Attribution is exact: the ledger holds the session id of each
worker, and every harness names its transcript after that id. Nothing is
matched by time. The token readers live in `telemetry::readers`, shared
with the telemetry collector. `usage.rs` keeps the prices and the skill
scan.

Prices are a dated table per million tokens in the code. `--pricing
<file.json>` overrides any row without a rebuild. The rows are read from
the vendors' own price pages (platform.claude.com/docs/en/about-claude/pricing,
the model pages of developers.openai.com), and this record does not repeat
the numbers.

## Consequences

- A Claude Code transcript is found by its `<sid>.jsonl` name in every
  project directory. horch does not derive the cwd slug: that rule belongs
  to Claude Code, and the session id alone is unique.
- Streaming writes several records for 1 API response, each with the same
  message id and a usage that only grows, so the last record per id is the
  response. Records that Claude Code marks `<synthetic>` are its own and
  are no API calls.
- A Codex rollout carries running totals that are written more than once,
  so the last one is the session. Newer rollouts nest the same fields
  elsewhere (getagentseal/codeburn#1380), so the reader searches for the
  key depth-first.
- Known gaps: usage from Codex auto-compaction is missing from the totals
  (openai/codex#47003), so a compacted session reads low. A Codex session
  that switched models is priced entirely as its last model.
- A row can hold a second price for long prompts. It is chosen for each
  request alone, when input, cache writes and cache reads together are over
  the limit, and then applies to the whole request.
- `codex-auto-review` has no price row, on purpose. It is the approval
  reviewer of Codex, and OpenAI publishes no per-token price for it. Its
  events stay unpriced.
- A model alias (`opus`, `sol`) has no row of its own. `newest_in_family`
  resolves it to the highest version of the family among the price rows,
  and the Codex fallbacks of the roster use the same function. A model
  release then needs 1 new price row.
- A row for a retired model id stays, because old transcripts name it.
