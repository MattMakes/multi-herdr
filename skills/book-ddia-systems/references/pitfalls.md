# Pitfalls to flag in a review

Flag each match as a separate item, with its fix.

1. **Store picked for popularity.** The choice ignores how the engine balances read cost against write cost. Fix: compare engines against the measured read/write mix.
2. **Replica lag ignored.** Leads to stale reads and lost updates. Fix: decide read-your-writes, monotonic and causal guarantees explicitly (see `replication.md`).
3. **Two-phase commit across services by default.** Slow and fragile. Fix: local transactions with compensating steps, or an outbox.
4. **Every key hashed.** Range scans become scatter-gather across all partitions. Fix: range or compound keys where range queries matter.
5. **Serializable assumed.** Hides write skew. Fix: confirm the engine's real default and guard invariants that span rows.
6. **Wrong processing style.** Batch jobs used where answers must arrive in milliseconds add delay. Stream jobs used for a single bulk load add complexity with no gain. Fix: batch for bounded data, stream for unbounded.
7. **Every fault treated as recoverable.** Corruption is not fixed by retry or failover. Fix: checksums, verified backups and restore drills.
