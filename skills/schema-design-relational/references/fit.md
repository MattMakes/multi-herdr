# When relational fits

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

## When this database type fits, and when it does not

Each statement uses the same form as the decision statements. Ids start with `F`.

**F1.** If queries slice the same data in many ways, ad hoc reports run next to transactions, and a write touches several entities that must stay consistent, then consider a normalized relational schema (BCNF or 4NF) with surrogate keys. Or consider a document store with a relational reporting copy.
- Relational, normalized.
  - Benefit: each fact lives in 1 table, so any new query and any change touches 1 place.
  - Cost: reads join more tables.
- Document store plus a reporting copy.
  - Benefit: reads of 1 aggregate are 1 lookup.
  - Cost: 2 stores to keep in sync, and multi-entity writes lose 1 shared transaction.
- Prefer relational when the query set is open or unknown. Source: the research synthesis decision table, from [RD-S3][RD-S4] and [ND-S15].

**F2.** If the application reads and writes 1 cluster of data at a time (an order with its lines), and no query crosses clusters, then consider a document store. Or consider relational with a JSON column for the cluster.
- Document store.
  - Benefit: the aggregate is 1 atomic read and write.
  - Cost: atomicity holds inside the aggregate only.
- Relational row with a `jsonb` (PostgreSQL) or `JSON` (MySQL) column.
  - Benefit: keeps joins and constraints for the rest of the schema.
  - Cost: any update locks the whole row, and MySQL cannot index the column directly.
- Sources: [ND-S15][ND-S23] (via the research synthesis); [RD-S18][RD-S23].

**F3.** If the query set is known, stable and small, and the data volume needs low latency across many nodes, then consider a wide-column store with 1 table per query, or DynamoDB. Or consider relational with partitioning by a tenant or shard key.
- Wide-column or DynamoDB.
  - Benefit: each query is 1 partition read at any scale.
  - Cost: a new query is a new table and a new copy of the data.
- Sharded relational.
  - Benefit: keeps SQL and ad hoc queries inside 1 shard.
  - Cost: foreign keys and global unique indexes stop working across shards, and schema changes run on every shard.
- Sources: [ND-S2][ND-S20] (via the research synthesis); [RE-S23][RE-S24].

**F4.** If the main queries follow relations of variable depth (friends of friends, bill of materials, paths), then consider a labeled property graph. Or consider relational with recursive queries.
- Property graph.
  - Benefit: traversal cost follows the edges visited, not the table size.
  - Cost: weaker tooling for ad hoc aggregation and for staged schema change.
- Relational with recursive SQL.
  - Benefit: 1 store for all data.
  - Cost: each traversal step is a join. (inference)
- Source: [GR-S21][GR-S23] (via the research synthesis). The relational reports have no measured comparison; the relational option is an inference.

**F5.** If facts must be answerable "as of time t", attributes change at different times, and the full history is kept for audit, then stay relational and read the theme TH7. Source: the research synthesis decision table, from [RD-S5][RD-S7][RD-S11].

**F6.** If the data is an immutable log of events with frequently changing event shapes, then consider an event store with versioned events. Or consider an append-only relational table with a version column. Source: [NE-S12][NE-S23] (via the research synthesis). The relational option is an (inference).
