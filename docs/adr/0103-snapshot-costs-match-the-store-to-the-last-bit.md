# Snapshot costs match the store to the last bit

The collector (`crates/horch-core/src/telemetry/collect.rs`) builds the
rollups of its snapshot so that their costs equal those of `store::rollup`
to the last bit. A floating-point sum depends on its order, so the collector
adds the events in store order, as the store does. Changing the order of
either side breaks this equality, and the page and `horch cost` would then
show different cents for the same events.

## Consequences

- The content hash of the snapshot file is taken from its bytes, because a
  serde_json parse would not give the same floats back to the last bit.
- The rollups of 1 project from the collector's table equal, per window,
  those from the event files. The collector that stored the events keeps
  their costs exact. A collector opened on the files reads some of them back
  1 ulp off, so those agree to 1e-9, and the tokens and counts agree
  exactly.
