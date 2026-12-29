# Token classes are priced without double counting or guessing

`TokenClasses` in `crates/horch-core/src/telemetry/mod.rs` keeps 1 field per
token class (TEL-03), and `usage::Tokens` is the 1 shape that every harness's
token counts are converted into. In both, `input` is fresh (uncached) input
only. `reasoning` is already inside `output` for every harness, so it is
reported for information and never priced or added again. An event whose
model has no price stays unpriced. It is never counted as $0, so a missing
price stays visible instead of understating spend.

## Consequences

- Codex reports cached tokens inside its input count, so the Codex reader
  subtracts them. Counting both would bill cache reads twice. Claude and pi
  already report cached tokens separately.
- The snapshot counts events with no price in `unpriced_events`.
- Only an event stored without a cost is priced at read time. A stored cost
  is the price at collection time and is kept.
- In pi 0.87, `cacheWrite` includes `cacheWrite1h`, so the reader splits the
  1 h part out.
