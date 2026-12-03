# Issue triage 15: usage prices

## #402 VALID

Worth fixing: yes
Value: high
Effort: large
Reason: The fleet runs `gemini-4-argon` in 3 teammate files, and its built-in price has been too low since 2026-11-30.

Evidence:

- `crates/horch-core/src/usage.rs:96` still prices `gpt-5.6-sol` at $4 / $20. The promotion ended on 2026-11-21. Today is 2026-12-02.
- `crates/horch-core/src/usage.rs:124-136` still prices the `gemini-4-argon` family at $2 / $10, cached $0.10. The introductory rate ended on 2026-11-30.
- `crates/horch-core/src/usage.rs:111-123` prices the `gemini-3.8-flash` family at the promotional $0.75 / $3.75. That promotion ends on 2026-12-31.
- `Price` (`crates/horch-core/src/usage.rs:49-57`) has no date field. `cost_of` (`crates/horch-core/src/usage.rs:200`) takes no timestamp.
- A correct fix picks the price by the time of each call. The per-event path has that time: `event_for` in `crates/horch-core/src/telemetry/collect.rs:798-804` and `Event::price_if_unset` in `crates/horch-core/src/telemetry/mod.rs:140-144`. `horch cost` does not have it. It prices the token totals of `Usage.by_model` (`crates/horch-core/src/usage.rs:32-36`, `crates/horch/src/cmd/cost.rs:507-521`), and those totals have no time for each call.
- A simpler fix picks rows by today's date. It is wrong because it changes the cost of old sessions. The telemetry fixtures hold `gpt-5.6-sol` calls from 2026-09 (`crates/horch-core/tests/fixtures/telemetry/EXPECTED.md`), and those calls had the promotional price.

Change: none.

Proposed fix: Add optional dated rows to `Price`, for example `until: Option<String>` plus a `then: Box<Price>`, or a list of `(from, Price)` entries. Add a `ts` argument to `cost_of`, and update its callers in `telemetry/collect.rs`, `telemetry/mod.rs`, `telemetry/store.rs`, `cmd/cost.rs`, `cmd/teammatescmd.rs` and `cmd/usagecmd.rs`. Make `horch cost` price each call, or split `Usage.by_model` by price period. Enter the post-promotion prices from the issue body. Size: about 200 to 300 lines in 7 files. Risk: medium. The change alters the pricing JSON format (it is additive, so old files still parse) and the cost that `horch cost` reports for old sessions.

## #403 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: No teammate file runs `gpt-5.6-terra` or `gpt-5.6-luna`, so only the cost of old sessions can be wrong, but the fix is 2 lines after one price check.

Evidence:

- `crates/horch-core/src/usage.rs:97` prices `gpt-5.6-terra` at $2 / $12, cached $0.20.
- `crates/horch-core/src/usage.rs:98` prices `gpt-5.6-luna` at $0.20 / $1.20, cached $0.02.
- The deleted comment at commit `877421c` (`crates/horch-core/src/usage.rs:135`) marks both rows UNVERIFIED. The repository holds no other source for these prices.
- The ticket scope forbids a fix that needs a network lookup of a vendor price that I cannot verify.

Change: none.

Proposed fix: The operator reads OpenAI's published pricing for `gpt-5.6-terra` and `gpt-5.6-luna`. Then the operator corrects the 2 rows and records the source and date in the CHANGELOG. ADR 0004 forbids a comment next to the row. Size: 2 changed lines and 1 CHANGELOG line. Risk: low.

## #404 VALID

Worth fixing: yes
Value: low
Effort: large
Reason: No teammate file runs `gemini-3.1-pro`, and a correct fix needs the same per-call pricing change as #402, so do it with #402.

Evidence:

- `crates/horch-core/src/usage.rs:99-110` prices the `gemini-3.1-pro` family at one rate: $2 / $12, cached $0.20, with cache writes at $2. That is the rate for prompts up to 200k tokens.
- `Price` (`crates/horch-core/src/usage.rs:49-57`) holds 1 rate. `Price::cost` (`crates/horch-core/src/usage.rs:70-79`) has no threshold.
- The tier depends on the prompt length of each call. `horch cost` calls `cost_of` with the token totals of a whole session (`crates/horch/src/cmd/cost.rs:516`). A threshold in `Price::cost` would charge the higher rate to every session whose total input is over 200k, which is wrong for each call under 200k. Only the telemetry event path prices 1 call at a time.

Change: none.

Proposed fix: Add `long_prompt: Option<(u64, Box<Price>)>` to `Price`, with `#[serde(default)]`. Pick the rate in `Price::cost` from `input + cache_read + cache_write_5m + cache_write_1h` of 1 call. Make `horch cost` price each call, not `Usage.by_model` totals. This is the same change to `Usage` and its readers (`read_claude`, `read_codex`, `read_pi`) that #402 needs. Enter the over-200k rate from the issue body: $4 / $18, cached $0.40. Size: about 150 lines for the threshold and the telemetry path, plus the change to the `Usage` aggregation. Risk: medium. Do it together with #402, because both need prices for each call.

## Outside my scope

- `crates/horch/src/cmd/cost.rs:507-521`: `price` charges the token totals of each session, so `horch cost` cannot use any price that depends on 1 call. #402 and #404 both depend on this.
- `crates/horch-core/src/telemetry/mod.rs:140-144`: `price_if_unset` keeps the cost that was stored when the event was collected. A later price correction (for example the #403 fix) does not change the cost of events that were already stored.
