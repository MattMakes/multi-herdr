# Design guidance: NoSQL databases

Scope: document stores (MongoDB, Firestore), key-value stores (DynamoDB, Redis), wide-column stores (Cassandra, Bigtable, HBase), and event logs with serialized records (Avro, Protocol Buffers).

## How to use this file

1. Ask the questions in "Requirement questions" in order. Stop early if a statement in "When this database type fits, and when it does not" sends the engineer to another type.
2. Each answer names decision statements (`D<n>`). Read them, and give the engineer the options with their benefit and cost.
3. Use "Design for today" to check the model at its current size, and "Design for tomorrow" to plan each later change.
4. In a running system, check "Warning signs" and read the named statements again.
5. Citations use `<report file> [S<n>]`, with the report files in `docs/research/schema-design/`. `p<n>` is a page of the source PDF.
6. `(inference)` marks a statement that no source states. Treat it as a proposal, not a finding.
7. A `Prefer` line appears only where a source says which option wins, and under which condition.

## When this database type fits, and when it does not

**D1.** If the application slices the same data in many ad hoc ways (user-defined filters, reports, analytics), then consider a relational store. Or consider a NoSQL store for the transactions plus a separate analytics copy fed by a change stream.
- Relational benefit: any new query works without a new table or index layout.
- Relational cost: the slides place relational stores at vertical scale and NoSQL stores at OLTP scale out.
- NoSQL plus analytics copy benefit: the OLTP path keeps 1-request reads, and analytics runs on a copy (stream to Athena or OpenSearch).
- NoSQL plus analytics copy cost: a second store, a pipeline, and a delay before the copy is current.
- Prefer: Fowler recommends a relational or graph store when the same data is sliced in many ways. Houlihan recommends an RDBMS for high-velocity OLAP.
- Source: nosql-design.md [S15]; nosql-design.md [S19] p8, p30, p32, p40.

**D2.** If the queries are not known yet (a young product, an open discovery phase), then consider a relational store. Or consider a document store with 1 collection per entity. Or consider DynamoDB with 1 table per entity (multi-table).
- Relational benefit: new queries need no data migration.
- Relational cost: less scale out per request than a NoSQL aggregate.
- Document store benefit: aggregates can change shape per document while the product learns.
- Document store cost: the implicit schema still lives in code and churns (2.8% to over 30% of commits).
- DynamoDB multi-table benefit: each entity keeps its own backup, stream and mapper support.
- DynamoDB multi-table cost: entities read together take more than 1 request.
- Prefer: DeBrie names young products as an exception to single-table design. Query-first methods assume the query list is known.
- Source: nosql-design.md [S18][S20][S2]; nosql-design.md [S8] p9.

**D3.** If the main reads follow relations to a variable depth (friends of friends, paths, recommendations), then consider a graph store. Or consider a DynamoDB adjacency list with an inverted index, if each read follows 1 or 2 fixed hops.
- Graph benefit: a traversal of any depth is 1 query.
- Graph cost: a separate paradigm with its own schema and evolution tools.
- Adjacency list benefit: many-to-many reads in 1 request per hop, in the same table.
- Adjacency list cost: each hop is a separate request, and the key layout fixes the hop direction.
- Source: graph.md [S21][S23]; nosql-design.md [S19] p28, p34-p39.

**D4.** If most reads and writes touch 1 cluster of data at a time by a known key, and the latency target holds at high request volume, then NoSQL fits. Continue with the requirement questions.
- No alternative applies here, because this is the case that the NoSQL sources design for: aggregates read by key, with millisecond variance at millions of requests per second per table.
- Source: nosql-design.md [S15]; nosql-design.md [S19] p8, p12.

**D5.** If the normal path writes many independent entities in 1 atomic step (a transfer between 2 accounts), then consider a relational store. Or consider a NoSQL model in which that atomic unit is 1 item, 1 document or 1 row. Or consider multi-document transactions.
- Relational benefit: transactions across any rows.
- Relational cost: scale out is harder.
- Single-aggregate benefit: Bigtable makes every read or write under 1 row key atomic, and MongoDB makes 1 document write atomic.
- Single-aggregate cost: the aggregate boundary is fixed, and a later split loses the shared atomic write.
- Multi-document transaction benefit: no change to the model.
- Multi-document transaction cost: distributed transactions cost more than single-document writes.
- Source: nosql-design.md [S1] p2-p3; nosql-design.md [S23][S14].

**D6.** If the business replays or audits the full history of changes, then consider an event log with serialized events (Avro or Protocol Buffers) and projections for reads. Or consider a document store with an append-only collection and the bucket pattern.
- Event log benefit: the complete history stays available, including for audit and court cases.
- Event log cost: a steep learning curve, eventual consistency, slow projection rebuilds, and event schema evolution are the challenges that 25 engineers named.
- Append-only collection benefit: 1 store and 1 query language.
- Append-only collection cost: no upcaster or registry tooling for old shapes.
- Source: nosql-evolution.md [S12] p1, p4, p11-p13; nosql-design.md [S31].

**D7.** If the data is a lookup by key with expiry (sessions, caches, rate limits), then consider a key-value store such as Redis, with `object-type:id` keys and a time to live.
- No alternative is given, because the sources treat the key name and the expiry as the whole schema of this case.
- Benefit: the store deletes expired keys with no application code.
- Cost: a rename of a key pattern is a full rewrite.
- Source: nosql-design.md [S30].

## Themes

### TH1. Design from the access patterns, not from the entities

- **Idea.** List each query and its frequency first. Group the data that 1 request reads or writes into 1 aggregate. Key each table, partition or document by the query that reads it.
- **Benefit.** Each common request is 1 read of 1 partition. On RUBiS with 200,000 users, a workload-driven schema answered 1 transaction up to 125 times faster than an expert schema.
- **Without it.** A query that crosses aggregates needs joins in code or a full scan. A new access pattern then needs a back-fill of every item.
- Source: nosql-design.md [S2][S15]; nosql-design.md [S3] p10; nosql-design.md [S18].

### TH2. Choose keys for even load and for locality, early

- **Idea.** The partition or row key decides where data lives and which reads are cheap. Spread writes across nodes, and keep data that is read together in 1 key range.
- **Benefit.** Load spreads across nodes, and range reads hit few machines. Bigtable compressed web pages 10 to 1 because related rows sat together.
- **Without it.** A key that starts with a timestamp sends all new writes to 1 node. A key cannot change in place, so the fix is a delete and a reinsert of every row.
- Source: nosql-design.md [S1] p2, p7; nosql-design.md [S27][S28].

### TH3. Embed, reference or copy, by the update path

- **Idea.** Embed data that is read and changed with its parent and stays small. Reference data that grows or changes on its own. Copy a field only when its update path is known or the copy should freeze.
- **Benefit.** Reads take 1 request, and each change touches a known number of places.
- **Without it.** Unbounded arrays grow past size limits. Copies of often-changed data cause update anomalies and heavy write load.
- Source: nosql-design.md [S23][S29]; nosql-design.md [S3] p10.

### TH4. Use the layout idiom of the chosen store

- **Idea.** Each variant has its own idiom: 1 table per query in Cassandra, item collections and overloaded indexes in DynamoDB, document patterns in MongoDB, few column families grouped by retention in Bigtable and HBase, `type:id` keys in Redis.
- **Benefit.** The store's strengths (sorted keys, item collections, per-family garbage collection) do the work instead of application code.
- **Without it.** Cassandra queues fill with tombstones, HBase slows above 2 or 3 families, and a single-table design with GraphQL keeps the costs without the latency benefit.
- Source: nosql-design.md [S2][S19][S21][S26][S27][S28][S30].

### TH5. Put an explicit version on every record

- **Idea.** Each record holds a `schema_version` field from the first release. A record without it is version 1. The code keeps 1 read handler per live version and writes only the newest.
- **Benefit.** Old and new shapes live side by side with no downtime. A batch migration that filters on the version can restart after an interruption.
- **Without it.** Handlers guess the version from which fields exist, and 2 versions with the same shape are read wrongly.
- Source: nosql-design.md [S22]; nosql-evolution.md [S1] p4, p7-p8; nosql-evolution.md [S19].

### TH6. Choose the migration timing per change: eager, lazy or hybrid

- **Idea.** Eager rewrites all records at release. Lazy rewrites each record when it is read. Hybrid strategies (incremental, predictive, adaptive) mix the 2 against limits on latency and cost.
- **Benefit.** The team pays for migration where it matters: hot data stays fast, and cold data costs nothing until it is read.
- **Without it.** Eager jobs on a busy store may find no right moment to run. Lazy migration with no sweep leaves old versions and their handlers in place for good.
- Source: nosql-evolution.md [S1] p2; nosql-evolution.md [S3] p5-p7.

### TH7. Change by expand, migrate, contract

- **Idea.** Add the new shape next to the old one. Move all readers, writers and records. Remove the old shape in a later release, after a scan shows that nothing uses it.
- **Benefit.** Each step is reversible until the contract step, and no release breaks a running reader.
- **Without it.** An in-place rename or retype breaks old readers. A removal in the same release as the code change loses data.
- Source: nosql-evolution.md [S20][S11]; nosql-design.md [S7].

### TH8. Make serialized records and events compatible by rule

- **Idea.** In Avro, give new fields defaults. In Protocol Buffers, give new fields new tag numbers and reserve deleted ones. Check each new schema in a registry, and keep immutable event logs readable with upcasters.
- **Benefit.** Producers and consumers deploy at different times, and old data stays readable.
- **Without it.** A reused tag decodes old data into the wrong field. A non-transitive check passes a schema that cannot read old retained data.
- Source: nosql-evolution.md [S14][S15][S16][S17][S18][S12].

### TH9. Turn enforcement on in stages, and learn the real shapes first

- **Idea.** Infer the shapes that exist in the data before a change. Add a validator once the shape is stable, starting in a permissive level. Make a field required only after every record has it.
- **Benefit.** The store rejects bad writes without blocking updates to old records.
- **Without it.** A strict validator makes updates to old invalid documents fail. A removal misses records that hold a field nobody knew about.
- Source: nosql-design.md [S24][S25]; nosql-evolution.md [S6][S7].

## Requirement questions

The questions run from the most to the least effect on the model.

**Q1. "List the reads and writes your application does. For each one, how often does it run, and what does it give as input?"**
- Why: the query list decides the aggregates, the keys and the tables.
- Listen for: a full, stable list with frequencies (D8, D12). A short list of reads by 1 key (D4, D9). "We don't know yet" or "users build their own filters" (D1, D2). Many reads of the same data by different keys (D11).
- Follow-up: "Which 3 screens or API calls carry most of the traffic, and what does each one read?"

**Q2. "Does a typical request read or change 1 thing with its parts, such as 1 order with its lines, or does it combine many unrelated records?"**
- Why: NoSQL fits work that stays inside 1 aggregate.
- Listen for: 1 thing with its parts (D4, D9). Many records combined, or reports (D1, D10). Paths through relations of any depth (D3). Data that is replayed or audited as history (D6). Lookups with expiry (D7).
- Follow-up: "Take your most common request. Which records does it touch, and could they live in 1 document?"

**Q3. "Which store do you plan to use, and is that choice fixed?"**
- Why: the layout idiom differs per variant.
- Listen for: DynamoDB (D26, D27). Cassandra (D28, D29). Bigtable or HBase (D30, D31). MongoDB or Firestore (D19, D32, D33). Redis (D18). Kafka with Avro or Protobuf (D51, D52).
- Follow-up: "Is the store chosen by the team, or set by the platform you deploy on?"

**Q4. "Which changes succeed or fail together in your business rules?"**
- Why: the aggregate is the unit of atomic writes in most NoSQL stores.
- Listen for: parent and children together (D25). Independent entities together, such as 2 accounts (D5).
- Follow-up: "If the second write fails after the first succeeds, what does the user see?"

**Q5. "How much data do you hold today, how fast does it grow, and do most reads hit recent records or all records evenly?"**
- Why: size and access skew decide the key layout and the migration timing.
- Listen for: data that arrives in time order (D13, D34). Reads of ranges of related rows (D15). Small data (D38). Large data with most reads on recent records (D39). Reads spread evenly (D40).
- Follow-up: "What share of your reads touch records older than 30 days?"

**Q6. "Is there a key, user, product or counter that gets far more traffic than the others?"**
- Why: 1 hot key limits the whole table to 1 node.
- Listen for: a popular item, a global counter, a big tenant (D14). Writes in time order (D13).
- Follow-up: "What is the peak request rate for your single busiest key, against the average?"

**Q7. "For each relation, how many children can 1 parent have, and does that number keep growing?"**
- Why: bounded children embed, and unbounded children need a reference.
- Listen for: a few, bounded (D19). Growing without limit (D20). A few huge outliers (D33). Many-to-many (D24). Variable fields per subtype (D32).
- Follow-up: "What is the largest number you have seen for 1 parent, and what will it be in 2 years?"

**Q8. "What is your read to write ratio, and how often do shared values such as names or prices change?"**
- Why: the update rate decides how much to copy.
- Listen for: values that rarely change (D21). Values that freeze at write time (D22). Heavy writes (D23). Rare but expensive transactions (D12).
- Follow-up: "When a customer changes their name, how many records show that name?"

**Q9. "How many tenants or customers share the data, how large is the biggest one, and does any need isolation?"**
- Why: the tenant key decides how 1 tenant is moved, exported or deleted.
- Listen for: many small tenants (D16). Few large or regulated tenants (D16).
- Follow-up: "Have you ever had to delete or export all data of 1 customer?"

**Q10. "How long do you keep each kind of data, and does old data expire by age or by count?"**
- Why: retention decides column families, buckets and garbage collection.
- Listen for: expiry by age or count (D31). Time series kept in windows (D34). Full history kept (D6, D54).
- Follow-up: "Which data could you delete after 1 year without anyone noticing?"

**Q11. "Does any law or contract force you to delete or anonymize personal data on request?"**
- Why: deletion conflicts with immutable logs and with copied fields.
- Listen for: GDPR or similar with an event log (D56). Deletion of a field or entity everywhere (D50).
- Follow-up: "Where does a user's email address end up today, including copies?"

**Q12. "How often does the data shape change, how many teams or services read the data, and do they deploy on their own schedule?"**
- Why: high churn and independent readers need versions and compatibility rules.
- Listen for: frequent changes (D35, D47). Several teams or services (D51, D52). Long retention of messages (D53). A JSON hop between services (D57).
- Follow-up: "In the last 3 months, how many releases changed a stored field?"

**Q13. "What read latency do you promise, and are you billed per request?"**
- Why: these limits decide lazy, eager or hybrid migration.
- Listen for: a hard latency limit (D41). Per-request billing (D42). Queries over all records after a change (D44).
- Follow-up: "What is your p99 latency target for the busiest read?"

**Q14. "Is there data in the store today, and do you know every shape it holds?"**
- Why: a change on unknown data misses records.
- Listen for: existing data with unknown shapes (D59, D36). Existing data with a version field (D35, D43). Plans to make fields required (D58, D60).
- Follow-up: "Can you name a field that some old records have and new ones do not?"

**Q15. "How many engineers work on the data model, and how well do they know the store?"**
- Why: some layouts have a steep learning curve.
- Listen for: a small team new to the store (D2, D26). Custom migration code with no tests (D46).
- Follow-up: "Who on the team has run a data migration on this store before?"

## Decision statements

### TH1. Access patterns and aggregates

**D8.** If the team can list the queries with their frequencies, then consider query-first design by hand (Chebotko: 1 table per query). Or consider a cost-based schema advisor (NoSE). Or consider aggregates drawn from the entity model, then checked against the query list.
- Query-first benefit: each query reads 1 partition, and a new query is a new table.
- Query-first cost: every copied value is written to every table, and the Cassandra docs do not say how to keep the copies in sync.
- Advisor benefit: on RUBiS, NoSE was 1.8 times faster than an expert schema on the weighted average.
- Advisor cost: a research prototype for Cassandra only. It lost to the expert when writes were weighted 100 times, because it does not know which queries run together.
- Entity-first benefit: easy to explain and close to the domain model.
- Entity-first cost: queries that cross aggregates need extra reads.
- Prefer: the advisor when the workload is many queries with known weights and reads dominate. Hand design when the designer knows which queries run together.
- Source: nosql-design.md [S2][S26]; nosql-design.md [S3] p10-p11.

**D9.** If most requests read 1 parent with its children (1 order with its lines, 1 user with settings), then consider 1 aggregate: 1 document, 1 DynamoDB item collection, or 1 wide row. Or consider separate entities joined in application code.
- Aggregate benefit: 1 read, and 1 atomic write.
- Aggregate cost: a later split of the aggregate is a data migration.
- Separate entities benefit: each entity changes on its own.
- Separate entities cost: joins in code add reads and latency to every request.
- Source: nosql-design.md [S15][S14]; nosql-design.md [S19] p17.

**D10.** If a new access pattern crosses aggregates, then consider a materialized view or second table fed by a change stream. Or consider a secondary index. Or consider serving that query from a relational or search copy.
- View benefit: the new read is 1 request.
- View cost: a stream consumer with at-least-once delivery, so updates are idempotent.
- Index benefit: the store keeps it current.
- Index cost: DynamoDB global secondary indexes have their own provisioned capacity.
- Search copy benefit: free-form queries.
- Search copy cost: another store and a delay.
- Source: nosql-design.md [S14][S15]; nosql-design.md [S19] p18, p30-p31.

**D11.** If the same data is read by several different keys, then consider 1 table per lookup with copied data (Cassandra, `<entity>_by_<lookup>`). Or consider overloaded secondary indexes on 1 table (DynamoDB). Or consider 1 main record plus lookup records that hold only the main key.
- Table per lookup benefit: each read is 1 partition.
- Table per lookup cost: each write goes to every table.
- Overloaded index benefit: 1 index serves many patterns, and the store maintains it.
- Overloaded index cost: generic attribute names make the model harder to read.
- Lookup record benefit: no copy of the payload.
- Lookup record cost: 2 reads per request. (inference)
- Source: nosql-design.md [S2][S26]; nosql-design.md [S19] p21-p22.

**D12.** If some transactions are rare and others are frequent, then consider a layout that makes the frequent ones 1 request and lets the rare ones cost more. Or consider equal treatment of all queries.
- Weighted benefit: NoSE gained its speed by making updates for rare transactions (StoreBuyNow) more expensive.
- Weighted cost: a change in the mix makes the layout wrong, and the change needs a new schema plus a data migration.
- Equal benefit: stable under a changing mix.
- Equal cost: slower common requests.
- Source: nosql-design.md [S3] p10.

### TH2. Keys

**D13.** If writes arrive in time order (logs, metrics, events, sequential ids), then consider a key that starts with a high-cardinality value (a user or device id) followed by the time. Or consider a salted or hashed key prefix. Or consider a reversed key.
- Id-then-time benefit: writes spread over ids, and 1 id's history is 1 range read.
- Id-then-time cost: a query across all ids by time needs another table.
- Salted or hashed benefit: even spread even with few ids.
- Salted or hashed cost: range reads need 1 read per salt value, and sort order is lost.
- Reversed key benefit: spreads sequential values and keeps them readable.
- Reversed key cost: only point reads stay cheap.
- Prefer: Bigtable docs prefer readable keys, because hashing breaks sort order and Key Visualizer. HBase docs list salting first. See "Open choices".
- Source: nosql-design.md [S27][S28].

**D14.** If 1 key gets far more traffic than the others (a popular item, a global counter, a large tenant), then consider write sharding with a suffix (`KEY#0` to `KEY#N`) and a read across all suffixes. Or consider moving the hot value to its own item updated less often (inference). Or consider a cache in front of the hot reads (inference).
- Write sharding benefit: the load spreads across N partitions.
- Write sharding cost: N reads to rebuild the value.
- Separate item benefit: the rest of the aggregate stays cool.
- Separate item cost: 1 more read.
- Cache benefit: no data model change.
- Cache cost: does not help hot writes.
- Source: nosql-design.md [S19] p20, p22; nosql-design.md [S27] (repeated updates to 1 row cause a hot spot).

**D15.** If reads fetch ranges of related rows (pages of 1 web domain, events of 1 user), then consider a key prefix that keeps them together, such as a reversed host name (`com.google.maps/index.html`). Or consider a hashed key with a secondary index for the range.
- Prefix benefit: 1 range read on few machines, and better compression (10 to 1 on Webtable).
- Prefix cost: a large group can become a hot range.
- Hashed benefit: even load.
- Hashed cost: the range read goes through an index.
- Source: nosql-design.md [S1] p2, p7.

**D16.** If many small tenants share the data, then consider the tenant id as the first key segment. Or consider a tenant attribute in each record with a filter. If tenants are few, large or regulated, consider 1 table or database per tenant.
- Tenant prefix benefit: 1 range or prefix delete removes or exports 1 tenant.
- Tenant prefix cost: a large tenant can become a hot prefix (see D14).
- Tenant attribute benefit: no key change. (inference)
- Tenant attribute cost: deleting 1 tenant is a scan. (inference)
- Table per tenant benefit: isolation and separate backups. (inference)
- Table per tenant cost: more tables to create, migrate and monitor. (inference)
- Source: nosql-design.md [S30][S27]; README.md gap G4 (no source gives a per-tenant store rule).

**D17.** If the key layout is not settled, then consider loading a sample with the real key distribution before launch. Or consider a stable surrogate id as partition key, with natural attributes in sort keys or indexes. Or consider choosing now and planning the key change as a copy to a new table.
- Sample benefit: hot spots show before data exists. (inference)
- Sample cost: time before the first release. (inference)
- Surrogate id benefit: merges and splits remap ids without a key change. (inference)
- Surrogate id cost: lookups by natural value need an index.
- Plan-the-copy benefit: no delay.
- Plan-the-copy cost: HBase row keys cannot change, so the change is a delete and reinsert of every row.
- Source: nosql-design.md [S27][S28]; README.md P4.

**D18.** If the store is a key-value store such as Redis, then consider `object-type:id:field` key names with colons. Or consider hash tags `{...}` for keys that need multi-key operations in a cluster.
- Naming benefit: a prefix finds every key of 1 type, with `SCAN`.
- Naming cost: long keys cost memory and lookup time.
- Hash tag benefit: multi-key operations work in a cluster.
- Hash tag cost: too many keys in 1 hash slot harm performance.
- Source: nosql-design.md [S30].

### TH3. Embed, reference and copy

**D19.** If child data is read with the parent, changes with the parent, and stays bounded, then consider embedding it. Or consider a reference.
- Embed benefit: 1 read and 1 atomic write.
- Embed cost: each embedded copy of shared data needs its own update.
- Reference benefit: the child changes alone.
- Reference cost: extra reads or `$lookup` joins.
- Prefer: MongoDB lists "read together, updated together, archived together, has-a" as reasons to embed.
- Source: nosql-design.md [S23][S29].

**D20.** If a child list grows without a limit (messages, events, followers), then consider a referenced collection or Firestore subcollection. Or consider the bucket pattern (1 document per time window). Or consider the subset pattern (recent children embedded, the rest referenced).
- Reference benefit: the parent stays small.
- Reference cost: 1 more read per list.
- Bucket benefit: old buckets are archived or deleted whole.
- Bucket cost: application logic decides when a bucket is full.
- Subset benefit: the common read stays 1 request.
- Subset cost: 2 places to update.
- Prefer: Firestore moves large child lists such as chat messages to subcollections to keep documents light.
- Source: nosql-design.md [S23][S29][S31][S21].

**D21.** If a field from a related record is read often and changes rarely, then consider copying it (extended reference). If it changes often, consider a reference.
- Copy benefit: no extra read.
- Copy cost: every change to the source updates every copy.
- Reference benefit: 1 write per change.
- Reference cost: 1 more read.
- Prefer: NoSE chose not to copy data that is updated often but read rarely (the user's AboutMe text) and gained speed from it. MongoDB says frequent updates of copies cause heavy workloads.
- Source: nosql-design.md [S3] p10; nosql-design.md [S23][S21].

**D22.** If a copied value records a fact at a point in time (the shipping address or price on an order), then consider a frozen copy with no sync. Or consider a reference to a versioned source record.
- Frozen copy benefit: no update path, and history stays correct.
- Frozen copy cost: storage for each copy.
- Versioned reference benefit: 1 copy.
- Versioned reference cost: the source keeps every version. (inference)
- Source: nosql-design.md [S23].

**D23.** If writes are heavy (10 to 100 times the read weight on shared data), then consider less copying, with more normalized tables or documents. Or consider an advisor with a storage limit.
- Less copying benefit: each update touches 1 place.
- Less copying cost: reads take more requests.
- Storage limit benefit: NoSE trades copies for space by a single limit.
- Storage limit cost: a research tool.
- Source: nosql-design.md [S3] p10, p12.

**D24.** If a relation is many-to-many, then consider a DynamoDB adjacency list (1 item per edge) with an index that swaps partition and sort key. Or consider arrays of references in documents. Or consider a separate link collection.
- Adjacency list benefit: both directions in 1 request each.
- Adjacency list cost: the edge items are a second copy to keep in step.
- Reference array benefit: simple.
- Reference array cost: the array can grow without limit (see D20).
- Link collection benefit: bounded documents.
- Link collection cost: 2 reads.
- A copy of a value across a many-to-many relation can give a result that depends on update order. A dry run detects this in quadratic time.
- Source: nosql-design.md [S19] p28, p34-p39; nosql-evolution.md [S1] p8.

**D25.** If parent and child change in 1 atomic step, then consider keeping them in 1 aggregate (1 row, 1 document, 1 item). Or consider a multi-document transaction. Or consider a single-entity write plus a compensating step (inference).
- Aggregate benefit: Bigtable makes 1 row atomic regardless of the number of columns.
- Aggregate cost: the aggregate grows with the child list.
- Transaction benefit: no change to the model.
- Transaction cost: more expensive than a single-document write.
- Compensating step benefit: no transaction. (inference)
- Compensating step cost: more code and a window of inconsistency. (inference)
- Source: nosql-design.md [S1] p2-p3; nosql-design.md [S23].

### TH4. Layout idioms per store

**D26.** If the store is DynamoDB, then consider single-table design when entities are read together and access patterns are stable. Or consider multi-table design when entities are rarely read together, the product is young, or the API is GraphQL.
- Single-table benefit: 1 request returns an item collection of several entity types.
- Single-table cost: steep learning curve, 1 shared backup, encryption key and stream, and analytics needs the data unwound.
- Multi-table benefit: per-entity backups and streams, and mapper support.
- Multi-table cost: more requests for related data.
- Prefer: the AWS guide fits single-table to entities with high access correlation. DeBrie calls multi-table "good and sufficient" otherwise.
- Source: nosql-design.md [S17][S18][S19][S20].

**D27.** If DynamoDB has many secondary access patterns, then consider overloaded indexes with generic attribute names (`GSI1PK`, `GSI1SK`). Or consider 1 index per pattern.
- Overloaded benefit: few indexes serve many patterns.
- Overloaded cost: each index has separately provisioned capacity, and the model is harder to read.
- Per-pattern benefit: clear names.
- Per-pattern cost: the index count grows with each pattern.
- Source: nosql-design.md [S19] p16, p18, p21.

**D28.** If the store is Cassandra, then consider equality attributes as the partition key, range attributes as clustering columns, and sort attributes as clustering columns with a direction (mapping rules MR2 to MR4). No alternative applies, because Cassandra has no joins and each read targets 1 partition.
- Benefit: each query is 1 partition read in the needed order.
- Cost: a new query order needs a new table and a back-fill.
- Source: nosql-design.md [S2][S26].

**D29.** If the workload deletes often in Cassandra (queues, short-lived items), then consider time-bucketed partitions with a time to live (inference). Or consider a queue or key-value store for that data.
- Time bucket benefit: old partitions age out whole. (inference)
- Time bucket cost: readers know the bucket scheme. (inference)
- Other store benefit: deletes are cheap there.
- Other store cost: a second store.
- Delete-based designs create tombstones that slow reads.
- Source: nosql-design.md [S26].

**D30.** If wide-column columns differ in access or retention, then consider column families (Bigtable locality groups) grouped by access and retention. Or consider 1 family for all columns.
- Grouped benefit: a read of 1 group skips the others' files, and a group can be held in memory.
- Grouped cost: HBase degrades above 2 or 3 families, Bigtable supports about 100, and the paper says hundreds at most.
- 1 family benefit: simple, and fits HBase.
- 1 family cost: every read loads all columns.
- Source: nosql-design.md [S1] p2, p6-p7; nosql-design.md [S27][S28].

**D31.** If old data expires by age or by version count, then consider store-level expiry: Bigtable family garbage collection (keep the last n versions, or newer than an age), Redis `EXPIRE`, or a MongoDB archive collection. Or consider a delete job in the application.
- Store-level benefit: no application code, and Webtable kept the 3 newest versions of each page this way.
- Store-level cost: the rule is per family or per key, not per business rule.
- Delete job benefit: any rule.
- Delete job cost: code to run and watch, and tombstones in Cassandra (see D29).
- Source: nosql-design.md [S1] p3; nosql-design.md [S30][S31].

**D32.** If documents in 1 collection share a core but differ by subtype (a product catalog), then consider the polymorphic pattern with a type field. Or consider the attribute pattern (an array of key-value pairs) for many sparse fields. Or consider 1 collection per subtype.
- Polymorphic benefit: a new subtype needs no new collection.
- Polymorphic cost: each reader branches on type.
- Attribute benefit: 1 index covers all the sparse fields.
- Attribute cost: per-field validation and typing are harder.
- Per-subtype benefit: simple validators.
- Per-subtype cost: queries across subtypes need several reads.
- Source: nosql-design.md [S21][S31].

**D33.** If a few documents are much larger than the rest (a celebrity's followers, a best seller's reviews), then consider the outlier pattern (a separate path for the few). Or consider the subset pattern.
- Outlier benefit: the common shape stays small and stable.
- Outlier cost: a second code path.
- Subset benefit: the main document holds the most-used part.
- Subset cost: 2 places to read for the full data.
- Source: nosql-design.md [S21].

**D34.** If the data is a time series, then consider the bucket pattern in a document store. Or consider a wide-column row key of id then time (see D13).
- Bucket benefit: fewer, larger documents, and whole-bucket archive.
- Bucket cost: logic to open and close buckets.
- Row key benefit: range reads per id.
- Row key cost: a cross-id time query needs another table.
- Source: nosql-design.md [S31][S27].

### TH5. Explicit versions

**D35.** If the store does not enforce a schema, then consider an explicit `schema_version` field from the first release. Or consider inferring the version from which fields are present. Or consider mapper annotations only (`@AlsoLoad`, `@IgnoreSave`).
- Explicit benefit: 1 handler per version, and batch jobs that filter on the version restart safely after an interruption.
- Explicit cost: code for every live version, and the field is added before the first change.
- Inferred benefit: no field to add.
- Inferred cost: 2 versions with the same shape are ambiguous.
- Annotations benefit: renames happen on load with no batch job.
- Annotations cost: the annotations stay until a scan shows no old record left.
- Prefer: MongoDB and Scherzinger et al. prefer the explicit field. Churn is high: all 10 studied projects changed their schema, in 2.8% to over 30% of commits.
- Source: nosql-design.md [S22]; nosql-evolution.md [S1] p4, p7-p8; nosql-evolution.md [S10] p9.

**D36.** If records have no creation time or other order, then consider adding a creation timestamp. Or consider relying on the version field alone.
- Timestamp benefit: Darwin rebuilds the version history of a store only when a partial order such as a timestamp exists.
- Timestamp cost: 1 more field per record.
- Version-only benefit: no extra field.
- Version-only cost: the order of changes before the field existed is lost.
- Source: nosql-evolution.md [S4] p2.

**D37.** If a field that is indexed or part of a key moves to a new path, then consider 2 indexes during the migration. Or consider a copy into a new table followed by a switch, for a key.
- 2 indexes benefit: readers of both versions stay fast.
- 2 indexes cost: double write cost on that field while both exist.
- New table benefit: the only path for a key change in HBase.
- New table cost: a full copy of the data.
- Source: nosql-design.md [S22][S28].

### TH6. Migration timing

**D38.** If the data is small, or the affected records are rarely read during the migration window, then consider eager migration. Or consider lazy migration.
- Eager benefit: 1 shape in the data, no migration debt, no latency overhead, and simple validators.
- Eager cost: the highest migration cost, because cold data is migrated too.
- Lazy benefit: the lowest migration cost.
- Lazy cost: latency on the first read and migration debt.
- Prefer: Möller places eager migration at stores with little data, and at large data that is rarely read during the migration.
- Source: nosql-evolution.md [S5] p4; nosql-evolution.md [S3] p7.

**D39.** If the data is large and most reads hit a small hot set (often the newest records), then consider predictive migration (hot set eager, the rest lazy). Or consider lazy migration with a periodic sweep (incremental). Or consider adaptive migration against latency and cost limits.
- Predictive benefit: hot data is fast after each release.
- Predictive cost: access tracking, and wrong predictions (false positives cost migration, false negatives cost latency).
- Incremental benefit: a fixed limit on how far behind a record can fall.
- Incremental cost: sweeps cost I/O at their set times.
- Adaptive benefit: stayed within latency limits in simulation where predictive showed a latency peak.
- Adaptive cost: a research prototype (Darwin).
- Source: nosql-evolution.md [S3] p6-p7, p19; nosql-evolution.md [S5] p5.

**D40.** If reads are spread evenly over all records, then consider eager or incremental migration. Or consider lazy migration.
- Eager benefit: all records are migrated once.
- Eager cost: the job runs while the application is live.
- Lazy benefit: no release-time cost.
- Lazy cost: in the simulation, lazy migration cost more when access was even, because every record is read soon anyway.
- Source: nosql-evolution.md [S3] p10.

**D41.** If the read latency has a hard limit, then consider eager or predictive migration. Or consider lazy migration with a sweep that runs before peak load.
- Eager or predictive benefit: no conversion on the read path for hot data.
- Eager or predictive cost: higher migration spend at each release.
- Lazy with timed sweep benefit: low spend, with debt cleared before busy periods.
- Lazy with timed sweep cost: a lazy read can trigger an expensive write that the user waits for.
- Source: nosql-evolution.md [S3] p6, p12; nosql-evolution.md [S5] p5.

**D42.** If the store bills per read and write, and much data is cold, then consider lazy migration. Or consider eager migration.
- Lazy benefit: no cost for records that nobody reads again.
- Lazy cost: debt stays in cold data until a sweep.
- Eager benefit: a known, single cost.
- Eager cost: pays for cold data too.
- Source: nosql-evolution.md [S1] p2; nosql-evolution.md [S3] p8.

**D43.** If lazy migration is in use, then consider a sweep at set points (after n schema changes, at night, or a maximum number of versions behind). Or consider no sweep.
- Sweep benefit: old handlers and old fields can be removed at a known time.
- Sweep cost: I/O for the sweep.
- No sweep benefit: no extra jobs.
- No sweep cost: migration debt grows, and deprecated fields stay in cold data forever.
- Source: nosql-evolution.md [S3] p5; nosql-evolution.md [S5] p5; nosql-design.md [S22].

**D44.** If queries over many records (not reads by key) need to see both migrated and unmigrated records, then consider eager migration of the queried field. Or consider writing both old and new fields until migration ends. Or consider query rewriting per version.
- Eager benefit: 1 query shape.
- Eager cost: the full migration cost at once.
- Dual fields benefit: old and new queries both work.
- Dual fields cost: double writes during the migration.
- Query rewriting benefit: no data change.
- Query rewriting cost: 1 subquery per live version, very high latency without migration, and only research systems offer it.
- Source: nosql-evolution.md [S4] p2; nosql-evolution.md [S3] p7.

**D45.** If a migration copies or moves a field across a relation, then consider a dry run that checks whether any record would get 2 different values. Or consider restricting the copy to 1-to-many relations.
- Dry run benefit: finds an unsafe migration before it runs.
- Dry run cost: quadratic time in the number of records.
- 1-to-many benefit: the result does not depend on update order, so no check is needed.
- 1-to-many cost: the many-to-many case needs a different design.
- Add, delete and rename are safe by proof.
- Source: nosql-evolution.md [S1] p8.

**D46.** If migration code is custom and has no tests, then consider declarative operations (add, delete, rename, move, copy, each with a `where` on the version). Or consider testing the custom code on a copy of production data first (inference).
- Declarative benefit: operations can be reviewed, composed into 1 step, and run eagerly or lazily from 1 definition.
- Declarative cost: value transforms still need custom code.
- Test-on-copy benefit: finds corruption before it reaches production. (inference)
- Test-on-copy cost: a full data copy.
- Scherzinger et al. warn that wrongly applied lazy migration can corrupt entities with no way to undo.
- Source: nosql-evolution.md [S1] p2, p4; nosql-evolution.md [S2].

### TH7. Expand, migrate, contract

**D47.** If a change is a rename, type change, move, split or merge, then consider expand, migrate, contract over 2 or more releases. Or consider copy-and-transform into a new collection or stream. Or consider in-place transformation.
- Expand-contract benefit: each step is reversible until the contract.
- Expand-contract cost: 2 or more releases, and both forms in code and data during the migrate phase.
- Copy-and-transform benefit: the source stays as a rollback.
- Copy-and-transform cost: slow on large stores.
- In-place benefit: 1 schema in the data at the end.
- In-place cost: risk of data loss, and in an event store it breaks immutability and forces projection rebuilds.
- Source: nosql-evolution.md [S20][S11]; nosql-evolution.md [S12] p14-p15.

**D48.** If a field is renamed in a lazily migrated store, then consider a mapper rule that loads the old name into the new field (`@AlsoLoad`, Avro aliases). Or consider dual writes of both names for 1 release.
- Load rule benefit: records rename themselves on the next save, with no batch job.
- Load rule cost: the rule stays until a scan proves no old name is left.
- Dual write benefit: old readers keep working.
- Dual write cost: double storage of the field during the change.
- Renames cannot be detected from code history, so record each rename in the change log.
- Source: nosql-evolution.md [S1] p8; nosql-evolution.md [S15]; nosql-design.md [S8].

**D49.** If an entity is split or merged, then consider a new collection, table or key prefix filled from a change stream or by dual writes. Or consider declarative `move` and `copy` operations into the new shape.
- New target benefit: the old shape stays as a rollback.
- New target cost: the new shapes lose the shared atomic write of the old aggregate.
- Move and copy benefit: reviewable and composable.
- Move and copy cost: they compute joins, and wide-column stores cannot move a property between families easily.
- Source: nosql-design.md [S7][S14][S31]; nosql-evolution.md [S1].

**D50.** If a field or entity is to be removed, then consider a scan or schema inference that shows no reader and no record still uses it, then removal in a separate release. Or consider marking it deprecated in a data contract with a notice period.
- Scan benefit: proof from the data.
- Scan cost: a full read of the store.
- Contract benefit: consumers get a stated notice period.
- Contract cost: process and tooling, with no peer-reviewed evidence on outcomes.
- In Firestore, delete subcollections explicitly. In Redis, find keys with `SCAN`, not `KEYS`.
- Source: nosql-evolution.md [S6][S24]; nosql-design.md [S29][S30].

### TH8. Serialized records and event logs

**D51.** If records are serialized and readers and writers deploy at different times, then consider Protocol Buffers (tag numbers, reserved deleted tags). Or consider Avro (defaults, with the writer schema stored or registered with the data). Or consider JSON with tolerant readers.
- Protobuf benefit: old readers skip new tags, and unknown fields survive a round trip.
- Protobuf cost: rules kept by hand or by lint (no required fields, no type changes).
- Avro benefit: compact data and rename by alias.
- Avro cost: the reader needs the exact writer schema, and only fields with defaults can be removed.
- JSON benefit: readable, and no schema tooling.
- JSON cost: no compatibility check, and a missing field shows up only at a later step.
- Source: nosql-evolution.md [S14][S15][S16][S17][S21].

**D52.** If more than 1 team produces or consumes the data, then consider a schema registry with a compatibility mode. Or consider consumer-driven reader tests shared with the producer.
- Registry benefit: an incompatible schema is rejected at write time.
- Registry cost: each mode fixes the upgrade order (consumers first under BACKWARD, producers first under FORWARD).
- Reader tests benefit: the producer build catches a break for its real consumers.
- Reader tests cost: each consumer writes and shares tests.
- Prefer: most systems combine both: enforcement at the producer, tolerance at the consumer.
- Source: nosql-evolution.md [S18][S21].

**D53.** If messages or records are kept for a long time, then consider a TRANSITIVE compatibility mode. Or consider the default BACKWARD mode.
- Transitive benefit: each new schema is checked against every earlier version.
- Transitive cost: fewer changes pass.
- Default benefit: more changes pass.
- Default cost: it checks only the latest version, so a new schema can fail to read old retained data.
- Source: nosql-evolution.md [S18].

**D54.** If an event log is kept immutable for audit, then consider versioned events with weak schema at first. Or consider upcasters. Or consider copy-and-transform into a new store.
- Versioned and weak schema benefit: the simplest to build.
- Versioned and weak schema cost: version branches fill the application logic.
- Upcaster benefit: no version branches in the domain code, and the log stays immutable.
- Upcaster cost: loading slows as upcasters pile up, and upcasters cannot change ids or timestamps.
- Copy-and-transform benefit: clears the upcaster chain and can redraw stream boundaries.
- Copy-and-transform cost: slow on large stores.
- Prefer: Overeem et al. advise starting with versioned events and weak schema, moving to upcasting, and using copy-and-transform only when performance or maintainability drops. In practice, 12 of 25 engineers used upcasters and 14 used copy-and-transform.
- Source: nosql-evolution.md [S12] p14-p15; nosql-evolution.md [S23].

**D55.** If an event log does not need strict immutability, then consider cut-off moments (change the store with backups kept). Or consider in-place transformation.
- Cut-off benefit: the audit trail survives in the backups. 3 of 19 systems worked this way.
- Cut-off cost: restores need the backups.
- In-place benefit: 1 schema and ad hoc fixes. 8 of 19 systems allowed changed events.
- In-place cost: cached projections are rebuilt, and data loss is possible.
- Prefer: Overeem et al. limit in-place transformation to systems that need neither immutability nor an audit trail.
- Source: nosql-evolution.md [S12] p7, p14-p15.

**D56.** If personal data in an immutable log is subject to deletion on request (GDPR), then consider a separate store for personal data that is joined to events on read. Or consider anonymizing or removing the data by rewriting events.
- Separate store benefit: deletion touches 1 store, and events stay immutable.
- Separate store cost: every read joins 2 stores.
- Rewrite benefit: 1 store.
- Rewrite cost: the log is no longer immutable.
- Source: nosql-evolution.md [S12] p12.

**D57.** If a message passes through a service that converts it to JSON and back, then consider keeping the binary form end to end. Or consider a proto3 runtime that keeps unknown fields on the path.
- Binary benefit: unknown fields from newer writers survive.
- Binary cost: the intermediate service cannot read fields it does not know.
- Unknown-field runtime benefit: the service can read what it knows.
- Unknown-field runtime cost: a JSON step drops unknown fields, so that step has to go.
- Source: nosql-evolution.md [S16].

### TH9. Staged enforcement and inference

**D58.** If the data shape is stable and the application is established, then consider a validator at the `moderate` level. Or consider the `strict` level. Or consider no validator.
- Moderate benefit: new and valid documents are checked, and old invalid documents can still be updated.
- Moderate cost: old invalid documents stay invalid until migrated.
- Strict benefit: every insert and update is checked.
- Strict cost: an update to an old invalid document fails.
- None benefit: no write failures from shape.
- None cost: bad shapes reach the store, and the implicit schema lives only in code.
- Prefer: MongoDB recommends validation for an established application with a defined data structure.
- Source: nosql-design.md [S24][S25]; nosql-design.md [S11].

**D59.** If an existing store holds shapes that nobody has listed, then consider schema inference over the whole store (for example on Spark). Or consider structural outlier detection. Or consider a sample.
- Full inference benefit: every optional field and type variant shows.
- Full inference cost: a full scan, and an optional field can mean a real option or a half-finished migration.
- Outlier detection benefit: finds records a migration missed.
- Outlier detection cost: a coverage measure moves a lot with a single odd document.
- Sample benefit: fast.
- Sample cost: misses rare shapes. (inference)
- Source: nosql-evolution.md [S7][S6] p3, p13.

**D60.** If a field is to become required, then consider keeping it required only in code, with readers that handle its absence. Or consider making it required in the schema after a back-fill and a scan.
- Code-only benefit: old records and old writers do not fail validation.
- Code-only cost: the store does not guard the rule.
- Schema-required benefit: the store rejects bad writes.
- Schema-required cost: Protobuf guidance advises against required fields, because old writers fail.
- Prefer: the choice depends on who reads old data. Confluent allows a new required field under FORWARD, which protects only old readers.
- Source: nosql-evolution.md [S17][S18]; nosql-design.md [S24].

## Design for today

These statements check correctness, performance and scale at the current size. Read D13, D14, D19, D20, D25 and D28 here too.

**D61.** If traffic is unknown or ramps unevenly (launches, seasonal peaks), then consider DynamoDB on-demand capacity. Or consider provisioned capacity with auto scaling.
- On-demand benefit: no capacity planning, and it starts at zero and follows traffic.
- On-demand cost: a price per request, with no reserved discount. (inference)
- Provisioned benefit: a known spend at steady load. (inference)
- Provisioned cost: a sudden peak above the provisioned line can throttle until scaling catches up.
- Source: nosql-design.md [S19] p10-p11, p13.

**D62.** If a few small columns are read very often, then consider a Bigtable in-memory locality group or a Bloom filter for that group. Or consider a cache in the application.
- In-memory group benefit: reads of those families skip the disk.
- In-memory group cost: memory on every tablet server.
- Cache benefit: works on any store. (inference)
- Cache cost: cache invalidation code. (inference)
- Source: nosql-design.md [S1] p7.

**D63.** If application code lists keys by pattern in Redis, then consider `SCAN`. No alternative applies, because `KEYS` blocks the server and the docs limit it to debugging.
- Benefit: the server keeps serving during the scan.
- Cost: the scan returns keys in pages, and a key can appear twice. (inference)
- Source: nosql-design.md [S30].

**D64.** If other systems consume changes through a stream (DynamoDB Streams with Lambda), then consider idempotent consumers. Or consider deduplication by a change id in the consumer (inference).
- Idempotent benefit: the at-least-once delivery of the stream causes no double effect.
- Idempotent cost: each write is designed to be safe when it is repeated.
- Deduplication benefit: works for writes that cannot be idempotent. (inference)
- Deduplication cost: a store of seen ids. (inference)
- Source: nosql-design.md [S19] p31.

**D65.** If correctness depends on references between aggregates, then consider a check in application code at write time. Or consider a periodic scan for broken references. Or consider moving the relation inside 1 aggregate.
- Write check benefit: bad references are stopped early.
- Write check cost: 1 more read per write, and races between writers. (inference)
- Scan benefit: finds references that broke by any path.
- Scan cost: a full read, and errors live until the next scan.
- Inside-aggregate benefit: the store keeps the parts together.
- Inside-aggregate cost: a bigger aggregate (see D20).
- NoSQL stores rarely enforce referential integrity, and only 15 annotation changes in 10 studied projects concerned references.
- Source: nosql-evolution.md [S10] p11; nosql-design.md [S14].

**D66.** If 1 entity kind changes far more often than the others, then consider giving that kind its own collection or table with its own version handlers. Or consider keeping it inside a shared aggregate.
- Own collection benefit: churn stays local to 1 kind.
- Own collection cost: 1 more read where it was embedded.
- Shared benefit: 1 read.
- Shared cost: every change to that kind is a new version of the shared aggregate. (inference)
- In the studied projects, schema changes were not spread evenly: 1 entity class had 12 changes in 1 project.
- Source: nosql-evolution.md [S10] p9, p11.

## Design for tomorrow

These statements cover how to add, change and remove fields, entities and relations, and how to keep each step reversible. Run each step only after the step before it is deployed everywhere.

**D67.** If a field is added, then consider this order: add it as optional in the validator (or with an Avro default or a new Protobuf tag), raise `schema_version`, deploy readers that accept it absent, deploy writers, back-fill lazily or by a sweep, and make it required only after a scan. Or consider an eager back-fill in the same release, if the data is small (D38).
- Staged benefit: rollback of the writers is safe, because readers accept the field absent.
- Staged cost: 3 or more deploys.
- Eager benefit: 1 shape at once.
- Eager cost: the full migration cost at release.
- Additions are the most common change: 34.8% of changes added an entity class and 27.3% added an attribute.
- Source: nosql-design.md [S24][S22]; nosql-evolution.md [S15][S16][S18]; nosql-evolution.md [S10] p10.

**D68.** If a field is removed, then consider this order: mark it deprecated, remove all reads (consumers first under BACKWARD), stop writes, remove it from `required`, reserve its Protobuf number and name, delete stored values by a versioned delete or drop-on-save, delete its copies in other aggregates, and scan to confirm. Or consider leaving the stored values and only removing it from code.
- Full removal benefit: no field survives in cold data or copies.
- Full removal cost: the deleted values are gone, so archive them first to keep the step reversible. (inference)
- Code-only benefit: fully reversible.
- Code-only cost: the field stays in storage, and a later field with the same name reads stale data. (inference)
- In Avro, only a field with a default can be removed.
- Source: nosql-evolution.md [S24][S18][S16][S17][S14][S1]; nosql-design.md [S25][S23].

**D69.** If a field is renamed, retyped or moved, then consider a new field next to the old one with dual writes for 1 release, readers that fall back to the old field, a migration of old records, a scan, and then removal of the old field. Or consider a load rule (D48).
- Dual field benefit: rollback means reading the old field again.
- Dual field cost: double writes, and 2 indexes if the field is indexed (D37).
- Type changes in place cause version skew: 2 builds read the same bytes differently.
- Source: nosql-design.md [S7][S22]; nosql-evolution.md [S17][S20].

**D70.** If an entity is added, then consider a new key prefix or collection with its own version starting at 1, and a key designed from its access patterns. Or consider a new table.
- Same-table prefix benefit: in single-table design, existing overloaded indexes can serve the new entity.
- Same-table prefix cost: the new entity shares backup, encryption and stream with the rest.
- New table benefit: separate settings and easy removal.
- New table cost: no item collections shared with other entities.
- Prefer: check whether existing indexes serve the new patterns before adding an index.
- Source: nosql-design.md [S2][S19][S20][S30].

**D71.** If a new access pattern is added, then consider a new table (Cassandra) or a new secondary index (DynamoDB), back-filled from the system of record. Or consider a view fed by a change stream.
- New table or index benefit: existing tables do not change, so the change is additive and dropping it reverses it.
- New table or index cost: a back-fill job, and a new attribute on old items means a scan and update of every item.
- View benefit: the source stays untouched.
- View cost: a stream consumer to run.
- Keep 1 table as the system of record, so that dropping a query table loses no data.
- Source: nosql-design.md [S2][S18][S19].

**D72.** If a relation grows from 1-to-few into 1-to-many, then consider this order: create the referenced collection or subcollection, write new children to it, move embedded children out in a background job, move readers, and remove the embedded array in a new version. Or consider the subset pattern, which keeps the newest children embedded.
- Staged move benefit: the embedded array stays readable until the end, so rollback is a reader switch.
- Staged move cost: 2 places to read during the move.
- Subset benefit: the common read stays 1 request.
- Subset cost: 2 places to update for good.
- Source: nosql-design.md [S23][S29][S22][S21].

**D73.** If an entity is removed, then consider this order: remove readers, remove references from other aggregates, stop writes, archive, then delete by key prefix or drop the collection. Or consider archive only.
- Delete benefit: storage and handlers go away.
- Delete cost: the step is reversible only from the archive.
- Archive-only benefit: fully reversible.
- Archive-only cost: storage and the risk of stale readers. (inference)
- Entity-class removals made up 15.1% of changes in the studied projects. In Firestore, deleting a parent leaves its subcollections.
- Source: nosql-design.md [S31][S30][S29]; nosql-evolution.md [S10] p10.

**D74.** If a partition or row key changes, then consider a copy into a new table with the new key, dual writes, a switch of readers, and a drop of the old table. Or consider a new secondary index with the new key, keeping the old primary key.
- New table benefit: the old table is the rollback until the drop.
- New table cost: a full copy and double writes.
- Index benefit: no data copy.
- Index cost: the old key still decides the data distribution and any hot spot.
- Source: nosql-design.md [S28][S27][S19].

**D75.** If any change might need a rollback, then consider keeping the old shape, its read handler and its data until a scan proves disuse. Or consider copy-and-transform, which keeps the source untouched. Or consider an archive taken before each delete.
- Keep-old benefit: rollback is a deploy, not a data repair.
- Keep-old cost: both shapes in code and data for longer.
- Copy-and-transform benefit: the source is a full rollback.
- Copy-and-transform cost: double storage during the change.
- Archive benefit: deletes become reversible.
- Archive cost: a restore path to build and test. (inference)
- Source: nosql-evolution.md [S20][S12][S6]; nosql-design.md [S31].

## Warning signs

| Signal in the running system | Read again |
|---|---|
| 1 node, tablet or partition takes most writes, or requests are throttled while others idle | D13, D14, D16, D17, D74 |
| Latency rises for other tables on the same instance during a write burst | D13, D14 |
| Documents or arrays keep growing, or reads of 1 document slow down | D20, D33, D72 |
| 1 update of a source record fans out to many copies, or write cost rises faster than traffic | D21, D23 |
| Each new feature needs a back-fill scan of a whole table | D8, D26, D71 |
| Read latency jumps after a release and falls over the following days | D39, D41 |
| The count of records at old versions stops falling | D43 |
| The code holds handlers or load rules for many old versions | D35, D43, D48 |
| Cassandra reads slow down as deletes pile up | D29, D31 |
| A query returns only part of the data after a change | D44 |
| Loading an aggregate from the event log slows down as releases add upcasters | D54 |
| A consumer breaks after a producer deploy, or old retained data no longer decodes | D51, D52, D53, D57 |
| A validator rejects updates to old documents | D58, D60 |
| The analytics team unwinds the single table before each report | D1, D26 |
| Over 20% of commits touch the stored schema | D35, D47 |
| A removal is planned and nobody can say which records still hold the field | D50, D59 |
| A deletion request for personal data meets copies or immutable events | D21, D56 |

Sources for the signals: nosql-design.md [S27][S28][S23][S26][S18]; nosql-evolution.md [S3][S12][S18][S10] p9.

## Worked example

A booking application for fitness classes. Gyms publish classes, members book places, and trainers read the roster.

Interview answers:

1. **Q1 (reads and writes).** "60% of traffic lists 1 gym's classes for a week. 25% lists 1 member's upcoming bookings. 10% is a trainer reading 1 class roster. 5% is booking or cancelling." Triggers D8, D9, D11, D12.
2. **Q3 (store).** "MongoDB. The choice is fixed." Triggers D19, D32, D58.
3. **Q7 (children per parent).** "A class has at most 40 places. A member books without limit over the years." Triggers D19, D20.
4. **Q8 (update rate).** "Class titles and times rarely change after they are published. Member names rarely change. The price paid stays as it was on the day of booking." Triggers D21, D22.
5. **Q9 (tenants).** "About 300 gyms. The largest holds about 5% of the data. No gym asks for isolation." Triggers D16.
6. **Q12 and Q11 (change and law).** "We ship twice a week and about 1 release in 4 changes a stored field. GDPR applies: a member can ask for deletion." Triggers D35, D39, D43, D50, D56.

Resulting model:

- `classes`: `{ _id, gymId, startsAt, title, trainerId, capacity, bookedCount, roster: [{ memberId, name }], schema_version }`.
  - The roster is embedded, because it is read with the class and bounded at 40 (D19).
  - `bookedCount` is a computed value for the weekly list (D21).
  - Index `{ gymId: 1, startsAt: 1 }` serves the 60% read in 1 query, with the tenant first (D9, D16).
- `bookings`: `{ _id, memberId, gymId, classId, startsAt, classTitle, pricePaid, status, schema_version }`.
  - A separate collection, because a member's bookings grow without limit (D20).
  - `classTitle` and `startsAt` are extended references, because they rarely change (D21). `pricePaid` is a frozen copy (D22).
  - Index `{ memberId: 1, startsAt: 1 }` serves the 25% read.
- `members`: `{ _id, gymId, name, email, schema_version }`. Personal data lives here and in the roster copies only (D56 applied to a document store: keep personal data in few places) (inference).
- A booking writes the class roster and inserts a booking in 1 multi-document transaction. Bookings are 5% of traffic, so the higher write cost lands on the rare path (D12, D25).
- A deletion request removes the member document, replaces the name in roster copies with a placeholder, and keeps bookings by id only (D50, D21).
- Each collection carries `schema_version` from the first release (D35). Most reads hit upcoming classes, so old records migrate lazily on read, with a weekly sweep that keeps every record within 2 versions of the newest (D39, D43).
- A validator at level `moderate` is added once the shapes stop changing every week (D58).

## Open choices

**OC1. DynamoDB: 1 table or 1 table per entity.**
- Side A: 1 table per service, because item collections give 1-request reads and overloaded indexes serve many patterns. nosql-design.md [S17][S19]
- Side B: multi-table is "good and sufficient" when entities are not read together, and fits young products and GraphQL. nosql-design.md [S18][S20]
- Condition: high access correlation and stable patterns favor A. Low correlation, a young product, or per-entity backups favor B.

**OC2. Hashed or readable row keys.**
- Side A: salt, hash or reverse keys to spread writes. nosql-design.md [S28]
- Side B: keep keys readable, because hashing removes sort order and makes Key Visualizer harder to use. nosql-design.md [S27]
- Condition: few distinct leading values with heavy sequential writes favor A. Range reads and a high-cardinality leading value favor B.

**OC3. How much to copy.**
- Side A: copy data per query, because a copy beats a join. nosql-design.md [S2][S26]
- Side B: the right level depends on update weight. The advisor beat an expert on reads but lost at 100 times the write weight. nosql-design.md [S3] p10; nosql-design.md [S23]
- Condition: read-heavy work on stable values favors A. Write-heavy work or often-changed values favor B.

**OC4. Eager or lazy migration.**
- Side A: lazy is cheaper, because only data that is read gets migrated. MongoDB lists "migrate on access" and "no migration" as valid options. nosql-design.md [S9]; nosql-evolution.md [S19]
- Side B: eager gives 1 shape, simple code and simple validators. Lazy migration is "little understood" and risky on production data. nosql-evolution.md [S1] p2; nosql-design.md [S8]
- Condition: skewed access, large data and per-request billing favor A. Small data, even access, strict latency or queries over all records favor B. Hybrid strategies sit between, and no single strategy wins on every metric. nosql-evolution.md [S3] p7

**OC5. Required fields.**
- Side A: do not add required fields in Protobuf. nosql-evolution.md [S17]
- Side B: Confluent allows a new required field under FORWARD. nosql-evolution.md [S18]
- Condition: old readers only favor B. Old writers or old stored data favor A.

**OC6. Immutable or editable event store.**
- Side A: keep the log immutable with upcasting and copy-and-transform. nosql-evolution.md [S12][S23]
- Side B: rewrite events in place for fixes and for privacy law. 8 of 19 systems allowed changed events. nosql-evolution.md [S12] p7
- Condition: audit or legal proof favors A. Ad hoc fixes with no audit need favor B. Privacy law favors a separate personal-data store over either (D56).

**OC7. First technique in an event-sourced system.**
- Side A: start with versioned events and weak schema. nosql-evolution.md [S12] p15
- Side B: in practice, upcasting is among the most used techniques (12 of 25 engineers) and versioned events the least used (2 of 25). Axon treats upcasting as the standard path. nosql-evolution.md [S12][S23]
- Condition: a small team that wants the simplest start favors A. A framework with upcaster support, or domain code that is kept free of version branches, favors B.

**OC8. Explicit version or inferred schema.**
- Side A: store an explicit version in each record. nosql-evolution.md [S1][S19]
- Side B: reconstruct versions from the data with inference tools. nosql-evolution.md [S6][S9]
- Condition: a new store favors A. An existing store with no recorded version needs B first, then A.

**OC9. Column family count.**
- Side A: Bigtable supports about 100 families per table. nosql-design.md [S27]
- Side B: HBase degrades above 2 or 3 families. nosql-design.md [S28]
- Condition: the store decides. Port a Bigtable design to HBase with few families.

**OC10. Tolerance or enforcement.**
- Side A: tolerant readers accept what they can and ignore the rest. nosql-evolution.md [S21]
- Side B: a registry and a data contract reject non-conforming schemas at write time. nosql-evolution.md [S18][S24]
- Condition: consumers owned by other teams favor A at the consumer. Shared, long-retained data favors B at the producer. Most systems combine both.
