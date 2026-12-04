# When this database type fits, and when it does not

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

**D1.** If the application slices the same data in many ad hoc ways (user-defined filters, reports, analytics), then consider a relational store. Or consider a NoSQL store for the transactions plus a separate analytics copy fed by a change stream.
- Relational benefit: any new query works without a new table or index layout.
- Relational cost: the slides place relational stores at vertical scale and NoSQL stores at OLTP scale out.
- NoSQL plus analytics copy benefit: the OLTP path keeps 1-request reads, and analytics runs on a copy (stream to Athena or OpenSearch).
- NoSQL plus analytics copy cost: a second store, a pipeline, and a delay before the copy is current.
- Prefer: Fowler recommends a relational or graph store when the same data is sliced in many ways. Houlihan recommends an RDBMS for high-velocity OLAP.
- Source: [ND-S15]; [ND-S19] p8, p30, p32, p40.

**D2.** If the queries are not known yet (a young product, an open discovery phase), then consider a relational store. Or consider a document store with 1 collection per entity. Or consider DynamoDB with 1 table per entity (multi-table).
- Relational benefit: new queries need no data migration.
- Relational cost: less scale out per request than a NoSQL aggregate.
- Document store benefit: aggregates can change shape per document while the product learns.
- Document store cost: the implicit schema still lives in code and churns (2.8% to over 30% of commits).
- DynamoDB multi-table benefit: each entity keeps its own backup, stream and mapper support.
- DynamoDB multi-table cost: entities read together take more than 1 request.
- Prefer: DeBrie names young products as an exception to single-table design. Query-first methods assume the query list is known.
- Source: [ND-S18][ND-S20][ND-S2]; [ND-S8] p9.

**D3.** If the main reads follow relations to a variable depth (friends of friends, paths, recommendations), then consider a graph store. Or consider a DynamoDB adjacency list with an inverted index, if each read follows 1 or 2 fixed hops.
- Graph benefit: a traversal of any depth is 1 query.
- Graph cost: a separate paradigm with its own schema and evolution tools.
- Adjacency list benefit: many-to-many reads in 1 request per hop, in the same table.
- Adjacency list cost: each hop is a separate request, and the key layout fixes the hop direction.
- Source: [GR-S21][GR-S23]; [ND-S19] p28, p34-p39.

**D4.** If most reads and writes touch 1 cluster of data at a time by a known key, and the latency target holds at high request volume, then NoSQL fits. Continue with the requirement questions.
- No alternative applies here, because this is the case that the NoSQL sources design for: aggregates read by key, with millisecond variance at millions of requests per second per table.
- Source: [ND-S15]; [ND-S19] p8, p12.

**D5.** If the normal path writes many independent entities in 1 atomic step (a transfer between 2 accounts), then consider a relational store. Or consider a NoSQL model in which that atomic unit is 1 item, 1 document or 1 row. Or consider multi-document transactions.
- Relational benefit: transactions across any rows.
- Relational cost: scale out is harder.
- Single-aggregate benefit: Bigtable makes every read or write under 1 row key atomic, and MongoDB makes 1 document write atomic.
- Single-aggregate cost: the aggregate boundary is fixed, and a later split loses the shared atomic write.
- Multi-document transaction benefit: no change to the model.
- Multi-document transaction cost: distributed transactions cost more than single-document writes.
- Source: [ND-S1] p2-p3; [ND-S23][ND-S14].

**D6.** If the business replays or audits the full history of changes, then consider an event log with serialized events (Avro or Protocol Buffers) and projections for reads. Or consider a document store with an append-only collection and the bucket pattern.
- Event log benefit: the complete history stays available, including for audit and court cases.
- Event log cost: a steep learning curve, eventual consistency, slow projection rebuilds, and event schema evolution are the challenges that 25 engineers named.
- Append-only collection benefit: 1 store and 1 query language.
- Append-only collection cost: no upcaster or registry tooling for old shapes.
- Source: [NE-S12] p1, p4, p11-p13; [ND-S31].

**D7.** If the data is a lookup by key with expiry (sessions, caches, rate limits), then consider a key-value store such as Redis, with `object-type:id` keys and a time to live.
- No alternative is given, because the sources treat the key name and the expiry as the whole schema of this case.
- Benefit: the store deletes expired keys with no application code.
- Cost: a rename of a key pattern is a full rewrite.
- Source: [ND-S30].
