# Decision statements

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

### TH1. Access patterns and aggregates

**D8.** If the team can list the queries with their frequencies, then consider query-first design by hand (Chebotko: 1 table per query). Or consider a cost-based schema advisor (NoSE). Or consider aggregates drawn from the entity model, then checked against the query list.
- Query-first benefit: each query reads 1 partition, and a new query is a new table.
- Query-first cost: every copied value is written to every table, and the Cassandra docs do not say how to keep the copies in sync.
- Advisor benefit: on RUBiS, NoSE was 1.8 times faster than an expert schema on the weighted average.
- Advisor cost: a research prototype for Cassandra only. It lost to the expert when writes were weighted 100 times, because it does not know which queries run together.
- Entity-first benefit: easy to explain and close to the domain model.
- Entity-first cost: queries that cross aggregates need extra reads.
- Prefer: the advisor when the workload is many queries with known weights and reads dominate. Hand design when the designer knows which queries run together.
- Source: [ND-S2][ND-S26]; [ND-S3] p10-p11.

**D9.** If most requests read 1 parent with its children (1 order with its lines, 1 user with settings), then consider 1 aggregate: 1 document, 1 DynamoDB item collection, or 1 wide row. Or consider separate entities joined in application code.
- Aggregate benefit: 1 read, and 1 atomic write.
- Aggregate cost: a later split of the aggregate is a data migration.
- Separate entities benefit: each entity changes on its own.
- Separate entities cost: joins in code add reads and latency to every request.
- Source: [ND-S15][ND-S14]; [ND-S19] p17.

**D10.** If a new access pattern crosses aggregates, then consider a materialized view or second table fed by a change stream. Or consider a secondary index. Or consider serving that query from a relational or search copy.
- View benefit: the new read is 1 request.
- View cost: a stream consumer with at-least-once delivery, so updates are idempotent.
- Index benefit: the store keeps it current.
- Index cost: DynamoDB global secondary indexes have their own provisioned capacity.
- Search copy benefit: free-form queries.
- Search copy cost: another store and a delay.
- Source: [ND-S14][ND-S15]; [ND-S19] p18, p30-p31.

**D11.** If the same data is read by several different keys, then consider 1 table per lookup with copied data (Cassandra, `<entity>_by_<lookup>`). Or consider overloaded secondary indexes on 1 table (DynamoDB). Or consider 1 main record plus lookup records that hold only the main key.
- Table per lookup benefit: each read is 1 partition.
- Table per lookup cost: each write goes to every table.
- Overloaded index benefit: 1 index serves many patterns, and the store maintains it.
- Overloaded index cost: generic attribute names make the model harder to read.
- Lookup record benefit: no copy of the payload.
- Lookup record cost: 2 reads per request. (inference)
- Source: [ND-S2][ND-S26]; [ND-S19] p21-p22.

**D12.** If some transactions are rare and others are frequent, then consider a layout that makes the frequent ones 1 request and lets the rare ones cost more. Or consider equal treatment of all queries.
- Weighted benefit: NoSE gained its speed by making updates for rare transactions (StoreBuyNow) more expensive.
- Weighted cost: a change in the mix makes the layout wrong, and the change needs a new schema plus a data migration.
- Equal benefit: stable under a changing mix.
- Equal cost: slower common requests.
- Source: [ND-S3] p10.

### TH2. Keys

**D13.** If writes arrive in time order (logs, metrics, events, sequential ids), then consider a key that starts with a high-cardinality value (a user or device id) followed by the time. Or consider a salted or hashed key prefix. Or consider a reversed key.
- Id-then-time benefit: writes spread over ids, and 1 id's history is 1 range read.
- Id-then-time cost: a query across all ids by time needs another table.
- Salted or hashed benefit: even spread even with few ids.
- Salted or hashed cost: range reads need 1 read per salt value, and sort order is lost.
- Reversed key benefit: spreads sequential values and keeps them readable.
- Reversed key cost: only point reads stay cheap.
- Prefer: Bigtable docs prefer readable keys, because hashing breaks sort order and Key Visualizer. HBase docs list salting first. See "Open choices".
- Source: [ND-S27][ND-S28].

**D14.** If 1 key gets far more traffic than the others (a popular item, a global counter, a large tenant), then consider write sharding with a suffix (`KEY#0` to `KEY#N`) and a read across all suffixes. Or consider moving the hot value to its own item updated less often (inference). Or consider a cache in front of the hot reads (inference).
- Write sharding benefit: the load spreads across N partitions.
- Write sharding cost: N reads to rebuild the value.
- Separate item benefit: the rest of the aggregate stays cool.
- Separate item cost: 1 more read.
- Cache benefit: no data model change.
- Cache cost: does not help hot writes.
- Source: [ND-S19] p20, p22; [ND-S27] (repeated updates to 1 row cause a hot spot).

**D15.** If reads fetch ranges of related rows (pages of 1 web domain, events of 1 user), then consider a key prefix that keeps them together, such as a reversed host name (`com.google.maps/index.html`). Or consider a hashed key with a secondary index for the range.
- Prefix benefit: 1 range read on few machines, and better compression (10 to 1 on Webtable).
- Prefix cost: a large group can become a hot range.
- Hashed benefit: even load.
- Hashed cost: the range read goes through an index.
- Source: [ND-S1] p2, p7.

**D16.** If many small tenants share the data, then consider the tenant id as the first key segment. Or consider a tenant attribute in each record with a filter. If tenants are few, large or regulated, consider 1 table or database per tenant.
- Tenant prefix benefit: 1 range or prefix delete removes or exports 1 tenant.
- Tenant prefix cost: a large tenant can become a hot prefix (see D14).
- Tenant attribute benefit: no key change. (inference)
- Tenant attribute cost: deleting 1 tenant is a scan. (inference)
- Table per tenant benefit: isolation and separate backups. (inference)
- Table per tenant cost: more tables to create, migrate and monitor. (inference)
- Source: [ND-S30][ND-S27]; [SYN-G4] (no source gives a per-tenant store rule).

**D17.** If the key layout is not settled, then consider loading a sample with the real key distribution before launch. Or consider a stable surrogate id as partition key, with natural attributes in sort keys or indexes. Or consider choosing now and planning the key change as a copy to a new table.
- Sample benefit: hot spots show before data exists. (inference)
- Sample cost: time before the first release. (inference)
- Surrogate id benefit: merges and splits remap ids without a key change. (inference)
- Surrogate id cost: lookups by natural value need an index.
- Plan-the-copy benefit: no delay.
- Plan-the-copy cost: HBase row keys cannot change, so the change is a delete and reinsert of every row.
- Source: [ND-S27][ND-S28]; [SYN-P4].

**D18.** If the store is a key-value store such as Redis, then consider `object-type:id:field` key names with colons. Or consider hash tags `{...}` for keys that need multi-key operations in a cluster.
- Naming benefit: a prefix finds every key of 1 type, with `SCAN`.
- Naming cost: long keys cost memory and lookup time.
- Hash tag benefit: multi-key operations work in a cluster.
- Hash tag cost: too many keys in 1 hash slot harm performance.
- Source: [ND-S30].

### TH3. Embed, reference and copy

**D19.** If child data is read with the parent, changes with the parent, and stays bounded, then consider embedding it. Or consider a reference.
- Embed benefit: 1 read and 1 atomic write.
- Embed cost: each embedded copy of shared data needs its own update.
- Reference benefit: the child changes alone.
- Reference cost: extra reads or `$lookup` joins.
- Prefer: MongoDB lists "read together, updated together, archived together, has-a" as reasons to embed.
- Source: [ND-S23][ND-S29].

**D20.** If a child list grows without a limit (messages, events, followers), then consider a referenced collection or Firestore subcollection. Or consider the bucket pattern (1 document per time window). Or consider the subset pattern (recent children embedded, the rest referenced).
- Reference benefit: the parent stays small.
- Reference cost: 1 more read per list.
- Bucket benefit: old buckets are archived or deleted whole.
- Bucket cost: application logic decides when a bucket is full.
- Subset benefit: the common read stays 1 request.
- Subset cost: 2 places to update.
- Prefer: Firestore moves large child lists such as chat messages to subcollections to keep documents light.
- Source: [ND-S23][ND-S29][ND-S31][ND-S21].

**D21.** If a field from a related record is read often and changes rarely, then consider copying it (extended reference). If it changes often, consider a reference.
- Copy benefit: no extra read.
- Copy cost: every change to the source updates every copy.
- Reference benefit: 1 write per change.
- Reference cost: 1 more read.
- Prefer: NoSE chose not to copy data that is updated often but read rarely (the user's AboutMe text) and gained speed from it. MongoDB says frequent updates of copies cause heavy workloads.
- Source: [ND-S3] p10; [ND-S23][ND-S21].

**D22.** If a copied value records a fact at a point in time (the shipping address or price on an order), then consider a frozen copy with no sync. Or consider a reference to a versioned source record.
- Frozen copy benefit: no update path, and history stays correct.
- Frozen copy cost: storage for each copy.
- Versioned reference benefit: 1 copy.
- Versioned reference cost: the source keeps every version. (inference)
- Source: [ND-S23].

**D23.** If writes are heavy (10 to 100 times the read weight on shared data), then consider less copying, with more normalized tables or documents. Or consider an advisor with a storage limit.
- Less copying benefit: each update touches 1 place.
- Less copying cost: reads take more requests.
- Storage limit benefit: NoSE trades copies for space by a single limit.
- Storage limit cost: a research tool.
- Source: [ND-S3] p10, p12.

**D24.** If a relation is many-to-many, then consider a DynamoDB adjacency list (1 item per edge) with an index that swaps partition and sort key. Or consider arrays of references in documents. Or consider a separate link collection.
- Adjacency list benefit: both directions in 1 request each.
- Adjacency list cost: the edge items are a second copy to keep in step.
- Reference array benefit: simple.
- Reference array cost: the array can grow without limit (see D20).
- Link collection benefit: bounded documents.
- Link collection cost: 2 reads.
- A copy of a value across a many-to-many relation can give a result that depends on update order. A dry run detects this in quadratic time.
- Source: [ND-S19] p28, p34-p39; [NE-S1] p8.

**D25.** If parent and child change in 1 atomic step, then consider keeping them in 1 aggregate (1 row, 1 document, 1 item). Or consider a multi-document transaction. Or consider a single-entity write plus a compensating step (inference).
- Aggregate benefit: Bigtable makes 1 row atomic regardless of the number of columns.
- Aggregate cost: the aggregate grows with the child list.
- Transaction benefit: no change to the model.
- Transaction cost: more expensive than a single-document write.
- Compensating step benefit: no transaction. (inference)
- Compensating step cost: more code and a window of inconsistency. (inference)
- Source: [ND-S1] p2-p3; [ND-S23].

### TH4. Layout idioms per store

**D26.** If the store is DynamoDB, then consider single-table design when entities are read together and access patterns are stable. Or consider multi-table design when entities are rarely read together, the product is young, or the API is GraphQL.
- Single-table benefit: 1 request returns an item collection of several entity types.
- Single-table cost: steep learning curve, 1 shared backup, encryption key and stream, and analytics needs the data unwound.
- Multi-table benefit: per-entity backups and streams, and mapper support.
- Multi-table cost: more requests for related data.
- Prefer: the AWS guide fits single-table to entities with high access correlation. DeBrie calls multi-table "good and sufficient" otherwise.
- Source: [ND-S17][ND-S18][ND-S19][ND-S20].

**D27.** If DynamoDB has many secondary access patterns, then consider overloaded indexes with generic attribute names (`GSI1PK`, `GSI1SK`). Or consider 1 index per pattern.
- Overloaded benefit: few indexes serve many patterns.
- Overloaded cost: each index has separately provisioned capacity, and the model is harder to read.
- Per-pattern benefit: clear names.
- Per-pattern cost: the index count grows with each pattern.
- Source: [ND-S19] p16, p18, p21.

**D28.** If the store is Cassandra, then consider equality attributes as the partition key, range attributes as clustering columns, and sort attributes as clustering columns with a direction (mapping rules MR2 to MR4). No alternative applies, because Cassandra has no joins and each read targets 1 partition.
- Benefit: each query is 1 partition read in the needed order.
- Cost: a new query order needs a new table and a back-fill.
- Source: [ND-S2][ND-S26].

**D29.** If the workload deletes often in Cassandra (queues, short-lived items), then consider time-bucketed partitions with a time to live (inference). Or consider a queue or key-value store for that data.
- Time bucket benefit: old partitions age out whole. (inference)
- Time bucket cost: readers know the bucket scheme. (inference)
- Other store benefit: deletes are cheap there.
- Other store cost: a second store.
- Delete-based designs create tombstones that slow reads.
- Source: [ND-S26].

**D30.** If wide-column columns differ in access or retention, then consider column families (Bigtable locality groups) grouped by access and retention. Or consider 1 family for all columns.
- Grouped benefit: a read of 1 group skips the others' files, and a group can be held in memory.
- Grouped cost: HBase degrades above 2 or 3 families, Bigtable supports about 100, and the paper says hundreds at most.
- 1 family benefit: simple, and fits HBase.
- 1 family cost: every read loads all columns.
- Source: [ND-S1] p2, p6-p7; [ND-S27][ND-S28].

**D31.** If old data expires by age or by version count, then consider store-level expiry: Bigtable family garbage collection (keep the last n versions, or newer than an age), Redis `EXPIRE`, or a MongoDB archive collection. Or consider a delete job in the application.
- Store-level benefit: no application code, and Webtable kept the 3 newest versions of each page this way.
- Store-level cost: the rule is per family or per key, not per business rule.
- Delete job benefit: any rule.
- Delete job cost: code to run and watch, and tombstones in Cassandra (see D29).
- Source: [ND-S1] p3; [ND-S30][ND-S31].

**D32.** If documents in 1 collection share a core but differ by subtype (a product catalog), then consider the polymorphic pattern with a type field. Or consider the attribute pattern (an array of key-value pairs) for many sparse fields. Or consider 1 collection per subtype.
- Polymorphic benefit: a new subtype needs no new collection.
- Polymorphic cost: each reader branches on type.
- Attribute benefit: 1 index covers all the sparse fields.
- Attribute cost: per-field validation and typing are harder.
- Per-subtype benefit: simple validators.
- Per-subtype cost: queries across subtypes need several reads.
- Source: [ND-S21][ND-S31].

**D33.** If a few documents are much larger than the rest (a celebrity's followers, a best seller's reviews), then consider the outlier pattern (a separate path for the few). Or consider the subset pattern.
- Outlier benefit: the common shape stays small and stable.
- Outlier cost: a second code path.
- Subset benefit: the main document holds the most-used part.
- Subset cost: 2 places to read for the full data.
- Source: [ND-S21].

**D34.** If the data is a time series, then consider the bucket pattern in a document store. Or consider a wide-column row key of id then time (see D13).
- Bucket benefit: fewer, larger documents, and whole-bucket archive.
- Bucket cost: logic to open and close buckets.
- Row key benefit: range reads per id.
- Row key cost: a cross-id time query needs another table.
- Source: [ND-S31][ND-S27].

### TH5. Explicit versions

**D35.** If the store does not enforce a schema, then consider an explicit `schema_version` field from the first release. Or consider inferring the version from which fields are present. Or consider mapper annotations only (`@AlsoLoad`, `@IgnoreSave`).
- Explicit benefit: 1 handler per version, and batch jobs that filter on the version restart safely after an interruption.
- Explicit cost: code for every live version, and the field is added before the first change.
- Inferred benefit: no field to add.
- Inferred cost: 2 versions with the same shape are ambiguous.
- Annotations benefit: renames happen on load with no batch job.
- Annotations cost: the annotations stay until a scan shows no old record left.
- Prefer: MongoDB and Scherzinger et al. prefer the explicit field. Churn is high: all 10 studied projects changed their schema, in 2.8% to over 30% of commits.
- Source: [ND-S22]; [NE-S1] p4, p7-p8; [NE-S10] p9.

**D36.** If records have no creation time or other order, then consider adding a creation timestamp. Or consider relying on the version field alone.
- Timestamp benefit: Darwin rebuilds the version history of a store only when a partial order such as a timestamp exists.
- Timestamp cost: 1 more field per record.
- Version-only benefit: no extra field.
- Version-only cost: the order of changes before the field existed is lost.
- Source: [NE-S4] p2.

**D37.** If a field that is indexed or part of a key moves to a new path, then consider 2 indexes during the migration. Or consider a copy into a new table followed by a switch, for a key.
- 2 indexes benefit: readers of both versions stay fast.
- 2 indexes cost: double write cost on that field while both exist.
- New table benefit: the only path for a key change in HBase.
- New table cost: a full copy of the data.
- Source: [ND-S22][ND-S28].

### TH6. Migration timing

**D38.** If the data is small, or the affected records are rarely read during the migration window, then consider eager migration. Or consider lazy migration.
- Eager benefit: 1 shape in the data, no migration debt, no latency overhead, and simple validators.
- Eager cost: the highest migration cost, because cold data is migrated too.
- Lazy benefit: the lowest migration cost.
- Lazy cost: latency on the first read and migration debt.
- Prefer: Möller places eager migration at stores with little data, and at large data that is rarely read during the migration.
- Source: [NE-S5] p4; [NE-S3] p7.

**D39.** If the data is large and most reads hit a small hot set (often the newest records), then consider predictive migration (hot set eager, the rest lazy). Or consider lazy migration with a periodic sweep (incremental). Or consider adaptive migration against latency and cost limits.
- Predictive benefit: hot data is fast after each release.
- Predictive cost: access tracking, and wrong predictions (false positives cost migration, false negatives cost latency).
- Incremental benefit: a fixed limit on how far behind a record can fall.
- Incremental cost: sweeps cost I/O at their set times.
- Adaptive benefit: stayed within latency limits in simulation where predictive showed a latency peak.
- Adaptive cost: a research prototype (Darwin).
- Source: [NE-S3] p6-p7, p19; [NE-S5] p5.

**D40.** If reads are spread evenly over all records, then consider eager or incremental migration. Or consider lazy migration.
- Eager benefit: all records are migrated once.
- Eager cost: the job runs while the application is live.
- Lazy benefit: no release-time cost.
- Lazy cost: in the simulation, lazy migration cost more when access was even, because every record is read soon anyway.
- Source: [NE-S3] p10.

**D41.** If the read latency has a hard limit, then consider eager or predictive migration. Or consider lazy migration with a sweep that runs before peak load.
- Eager or predictive benefit: no conversion on the read path for hot data.
- Eager or predictive cost: higher migration spend at each release.
- Lazy with timed sweep benefit: low spend, with debt cleared before busy periods.
- Lazy with timed sweep cost: a lazy read can trigger an expensive write that the user waits for.
- Source: [NE-S3] p6, p12; [NE-S5] p5.

**D42.** If the store bills per read and write, and much data is cold, then consider lazy migration. Or consider eager migration.
- Lazy benefit: no cost for records that nobody reads again.
- Lazy cost: debt stays in cold data until a sweep.
- Eager benefit: a known, single cost.
- Eager cost: pays for cold data too.
- Source: [NE-S1] p2; [NE-S3] p8.

**D43.** If lazy migration is in use, then consider a sweep at set points (after n schema changes, at night, or a maximum number of versions behind). Or consider no sweep.
- Sweep benefit: old handlers and old fields can be removed at a known time.
- Sweep cost: I/O for the sweep.
- No sweep benefit: no extra jobs.
- No sweep cost: migration debt grows, and deprecated fields stay in cold data forever.
- Source: [NE-S3] p5; [NE-S5] p5; [ND-S22].

**D44.** If queries over many records (not reads by key) need to see both migrated and unmigrated records, then consider eager migration of the queried field. Or consider writing both old and new fields until migration ends. Or consider query rewriting per version.
- Eager benefit: 1 query shape.
- Eager cost: the full migration cost at once.
- Dual fields benefit: old and new queries both work.
- Dual fields cost: double writes during the migration.
- Query rewriting benefit: no data change.
- Query rewriting cost: 1 subquery per live version, very high latency without migration, and only research systems offer it.
- Source: [NE-S4] p2; [NE-S3] p7.

**D45.** If a migration copies or moves a field across a relation, then consider a dry run that checks whether any record would get 2 different values. Or consider restricting the copy to 1-to-many relations.
- Dry run benefit: finds an unsafe migration before it runs.
- Dry run cost: quadratic time in the number of records.
- 1-to-many benefit: the result does not depend on update order, so no check is needed.
- 1-to-many cost: the many-to-many case needs a different design.
- Add, delete and rename are safe by proof.
- Source: [NE-S1] p8.

**D46.** If migration code is custom and has no tests, then consider declarative operations (add, delete, rename, move, copy, each with a `where` on the version). Or consider testing the custom code on a copy of production data first (inference).
- Declarative benefit: operations can be reviewed, composed into 1 step, and run eagerly or lazily from 1 definition.
- Declarative cost: value transforms still need custom code.
- Test-on-copy benefit: finds corruption before it reaches production. (inference)
- Test-on-copy cost: a full data copy.
- Scherzinger et al. warn that wrongly applied lazy migration can corrupt entities with no way to undo.
- Source: [NE-S1] p2, p4; [NE-S2].

### TH7. Expand, migrate, contract

**D47.** If a change is a rename, type change, move, split or merge, then consider expand, migrate, contract over 2 or more releases. Or consider copy-and-transform into a new collection or stream. Or consider in-place transformation.
- Expand-contract benefit: each step is reversible until the contract.
- Expand-contract cost: 2 or more releases, and both forms in code and data during the migrate phase.
- Copy-and-transform benefit: the source stays as a rollback.
- Copy-and-transform cost: slow on large stores.
- In-place benefit: 1 schema in the data at the end.
- In-place cost: risk of data loss, and in an event store it breaks immutability and forces projection rebuilds.
- Source: [NE-S20][NE-S11]; [NE-S12] p14-p15.

**D48.** If a field is renamed in a lazily migrated store, then consider a mapper rule that loads the old name into the new field (`@AlsoLoad`, Avro aliases). Or consider dual writes of both names for 1 release.
- Load rule benefit: records rename themselves on the next save, with no batch job.
- Load rule cost: the rule stays until a scan proves no old name is left.
- Dual write benefit: old readers keep working.
- Dual write cost: double storage of the field during the change.
- Renames cannot be detected from code history, so record each rename in the change log.
- Source: [NE-S1] p8; [NE-S15]; [ND-S8].

**D49.** If an entity is split or merged, then consider a new collection, table or key prefix filled from a change stream or by dual writes. Or consider declarative `move` and `copy` operations into the new shape.
- New target benefit: the old shape stays as a rollback.
- New target cost: the new shapes lose the shared atomic write of the old aggregate.
- Move and copy benefit: reviewable and composable.
- Move and copy cost: they compute joins, and wide-column stores cannot move a property between families easily.
- Source: [ND-S7][ND-S14][ND-S31]; [NE-S1].

**D50.** If a field or entity is to be removed, then consider a scan or schema inference that shows no reader and no record still uses it, then removal in a separate release. Or consider marking it deprecated in a data contract with a notice period.
- Scan benefit: proof from the data.
- Scan cost: a full read of the store.
- Contract benefit: consumers get a stated notice period.
- Contract cost: process and tooling, with no peer-reviewed evidence on outcomes.
- In Firestore, delete subcollections explicitly. In Redis, find keys with `SCAN`, not `KEYS`.
- Source: [NE-S6][NE-S24]; [ND-S29][ND-S30].

### TH8. Serialized records and event logs

**D51.** If records are serialized and readers and writers deploy at different times, then consider Protocol Buffers (tag numbers, reserved deleted tags). Or consider Avro (defaults, with the writer schema stored or registered with the data). Or consider JSON with tolerant readers.
- Protobuf benefit: old readers skip new tags, and unknown fields survive a round trip.
- Protobuf cost: rules kept by hand or by lint (no required fields, no type changes).
- Avro benefit: compact data and rename by alias.
- Avro cost: the reader needs the exact writer schema, and only fields with defaults can be removed.
- JSON benefit: readable, and no schema tooling.
- JSON cost: no compatibility check, and a missing field shows up only at a later step.
- Source: [NE-S14][NE-S15][NE-S16][NE-S17][NE-S21].

**D52.** If more than 1 team produces or consumes the data, then consider a schema registry with a compatibility mode. Or consider consumer-driven reader tests shared with the producer.
- Registry benefit: an incompatible schema is rejected at write time.
- Registry cost: each mode fixes the upgrade order (consumers first under BACKWARD, producers first under FORWARD).
- Reader tests benefit: the producer build catches a break for its real consumers.
- Reader tests cost: each consumer writes and shares tests.
- Prefer: most systems combine both: enforcement at the producer, tolerance at the consumer.
- Source: [NE-S18][NE-S21].

**D53.** If messages or records are kept for a long time, then consider a TRANSITIVE compatibility mode. Or consider the default BACKWARD mode.
- Transitive benefit: each new schema is checked against every earlier version.
- Transitive cost: fewer changes pass.
- Default benefit: more changes pass.
- Default cost: it checks only the latest version, so a new schema can fail to read old retained data.
- Source: [NE-S18].

**D54.** If an event log is kept immutable for audit, then consider versioned events with weak schema at first. Or consider upcasters. Or consider copy-and-transform into a new store.
- Versioned and weak schema benefit: the simplest to build.
- Versioned and weak schema cost: version branches fill the application logic.
- Upcaster benefit: no version branches in the domain code, and the log stays immutable.
- Upcaster cost: loading slows as upcasters pile up, and upcasters cannot change ids or timestamps.
- Copy-and-transform benefit: clears the upcaster chain and can redraw stream boundaries.
- Copy-and-transform cost: slow on large stores.
- Prefer: Overeem et al. advise starting with versioned events and weak schema, moving to upcasting, and using copy-and-transform only when performance or maintainability drops. In practice, 12 of 25 engineers used upcasters and 14 used copy-and-transform.
- Source: [NE-S12] p14-p15; [NE-S23].

**D55.** If an event log does not need strict immutability, then consider cut-off moments (change the store with backups kept). Or consider in-place transformation.
- Cut-off benefit: the audit trail survives in the backups. 3 of 19 systems worked this way.
- Cut-off cost: restores need the backups.
- In-place benefit: 1 schema and ad hoc fixes. 8 of 19 systems allowed changed events.
- In-place cost: cached projections are rebuilt, and data loss is possible.
- Prefer: Overeem et al. limit in-place transformation to systems that need neither immutability nor an audit trail.
- Source: [NE-S12] p7, p14-p15.

**D56.** If personal data in an immutable log is subject to deletion on request (GDPR), then consider a separate store for personal data that is joined to events on read. Or consider anonymizing or removing the data by rewriting events.
- Separate store benefit: deletion touches 1 store, and events stay immutable.
- Separate store cost: every read joins 2 stores.
- Rewrite benefit: 1 store.
- Rewrite cost: the log is no longer immutable.
- Source: [NE-S12] p12.

**D57.** If a message passes through a service that converts it to JSON and back, then consider keeping the binary form end to end. Or consider a proto3 runtime that keeps unknown fields on the path.
- Binary benefit: unknown fields from newer writers survive.
- Binary cost: the intermediate service cannot read fields it does not know.
- Unknown-field runtime benefit: the service can read what it knows.
- Unknown-field runtime cost: a JSON step drops unknown fields, so that step has to go.
- Source: [NE-S16].

### TH9. Staged enforcement and inference

**D58.** If the data shape is stable and the application is established, then consider a validator at the `moderate` level. Or consider the `strict` level. Or consider no validator.
- Moderate benefit: new and valid documents are checked, and old invalid documents can still be updated.
- Moderate cost: old invalid documents stay invalid until migrated.
- Strict benefit: every insert and update is checked.
- Strict cost: an update to an old invalid document fails.
- None benefit: no write failures from shape.
- None cost: bad shapes reach the store, and the implicit schema lives only in code.
- Prefer: MongoDB recommends validation for an established application with a defined data structure.
- Source: [ND-S24][ND-S25]; [ND-S11].

**D59.** If an existing store holds shapes that nobody has listed, then consider schema inference over the whole store (for example on Spark). Or consider structural outlier detection. Or consider a sample.
- Full inference benefit: every optional field and type variant shows.
- Full inference cost: a full scan, and an optional field can mean a real option or a half-finished migration.
- Outlier detection benefit: finds records a migration missed.
- Outlier detection cost: a coverage measure moves a lot with a single odd document.
- Sample benefit: fast.
- Sample cost: misses rare shapes. (inference)
- Source: [NE-S7][NE-S6] p3, p13.

**D60.** If a field is to become required, then consider keeping it required only in code, with readers that handle its absence. Or consider making it required in the schema after a back-fill and a scan.
- Code-only benefit: old records and old writers do not fail validation.
- Code-only cost: the store does not guard the rule.
- Schema-required benefit: the store rejects bad writes.
- Schema-required cost: Protobuf guidance advises against required fields, because old writers fail.
- Prefer: the choice depends on who reads old data. Confluent allows a new required field under FORWARD, which protects only old readers.
- Source: [NE-S17][NE-S18]; [ND-S24].
