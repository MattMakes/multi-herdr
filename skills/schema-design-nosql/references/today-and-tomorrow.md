# Design for today and for tomorrow

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

## Design for today

These statements check correctness, performance and scale at the current size. Read D13, D14, D19, D20, D25 and D28 here too.

**D61.** If traffic is unknown or ramps unevenly (launches, seasonal peaks), then consider DynamoDB on-demand capacity. Or consider provisioned capacity with auto scaling.
- On-demand benefit: no capacity planning, and it starts at zero and follows traffic.
- On-demand cost: a price per request, with no reserved discount. (inference)
- Provisioned benefit: a known spend at steady load. (inference)
- Provisioned cost: a sudden peak above the provisioned line can throttle until scaling catches up.
- Source: [ND-S19] p10-p11, p13.

**D62.** If a few small columns are read very often, then consider a Bigtable in-memory locality group or a Bloom filter for that group. Or consider a cache in the application.
- In-memory group benefit: reads of those families skip the disk.
- In-memory group cost: memory on every tablet server.
- Cache benefit: works on any store. (inference)
- Cache cost: cache invalidation code. (inference)
- Source: [ND-S1] p7.

**D63.** If application code lists keys by pattern in Redis, then consider `SCAN`. No alternative applies, because `KEYS` blocks the server and the docs limit it to debugging.
- Benefit: the server keeps serving during the scan.
- Cost: the scan returns keys in pages, and a key can appear twice. (inference)
- Source: [ND-S30].

**D64.** If other systems consume changes through a stream (DynamoDB Streams with Lambda), then consider idempotent consumers. Or consider deduplication by a change id in the consumer (inference).
- Idempotent benefit: the at-least-once delivery of the stream causes no double effect.
- Idempotent cost: each write is designed to be safe when it is repeated.
- Deduplication benefit: works for writes that cannot be idempotent. (inference)
- Deduplication cost: a store of seen ids. (inference)
- Source: [ND-S19] p31.

**D65.** If correctness depends on references between aggregates, then consider a check in application code at write time. Or consider a periodic scan for broken references. Or consider moving the relation inside 1 aggregate.
- Write check benefit: bad references are stopped early.
- Write check cost: 1 more read per write, and races between writers. (inference)
- Scan benefit: finds references that broke by any path.
- Scan cost: a full read, and errors live until the next scan.
- Inside-aggregate benefit: the store keeps the parts together.
- Inside-aggregate cost: a bigger aggregate (see D20).
- NoSQL stores rarely enforce referential integrity, and only 15 annotation changes in 10 studied projects concerned references.
- Source: [NE-S10] p11; [ND-S14].

**D66.** If 1 entity kind changes far more often than the others, then consider giving that kind its own collection or table with its own version handlers. Or consider keeping it inside a shared aggregate.
- Own collection benefit: churn stays local to 1 kind.
- Own collection cost: 1 more read where it was embedded.
- Shared benefit: 1 read.
- Shared cost: every change to that kind is a new version of the shared aggregate. (inference)
- In the studied projects, schema changes were not spread evenly: 1 entity class had 12 changes in 1 project.
- Source: [NE-S10] p9, p11.

## Design for tomorrow

These statements cover how to add, change and remove fields, entities and relations, and how to keep each step reversible. Run each step only after the step before it is deployed everywhere.

**D67.** If a field is added, then consider this order: add it as optional in the validator (or with an Avro default or a new Protobuf tag), raise `schema_version`, deploy readers that accept it absent, deploy writers, back-fill lazily or by a sweep, and make it required only after a scan. Or consider an eager back-fill in the same release, if the data is small (D38).
- Staged benefit: rollback of the writers is safe, because readers accept the field absent.
- Staged cost: 3 or more deploys.
- Eager benefit: 1 shape at once.
- Eager cost: the full migration cost at release.
- Additions are the most common change: 34.8% of changes added an entity class and 27.3% added an attribute.
- Source: [ND-S24][ND-S22]; [NE-S15][NE-S16][NE-S18]; [NE-S10] p10.

**D68.** If a field is removed, then consider this order: mark it deprecated, remove all reads (consumers first under BACKWARD), stop writes, remove it from `required`, reserve its Protobuf number and name, delete stored values by a versioned delete or drop-on-save, delete its copies in other aggregates, and scan to confirm. Or consider leaving the stored values and only removing it from code.
- Full removal benefit: no field survives in cold data or copies.
- Full removal cost: the deleted values are gone, so archive them first to keep the step reversible. (inference)
- Code-only benefit: fully reversible.
- Code-only cost: the field stays in storage, and a later field with the same name reads stale data. (inference)
- In Avro, only a field with a default can be removed.
- Source: [NE-S24][NE-S18][NE-S16][NE-S17][NE-S14][NE-S1]; [ND-S25][ND-S23].

**D69.** If a field is renamed, retyped or moved, then consider a new field next to the old one with dual writes for 1 release, readers that fall back to the old field, a migration of old records, a scan, and then removal of the old field. Or consider a load rule (D48).
- Dual field benefit: rollback means reading the old field again.
- Dual field cost: double writes, and 2 indexes if the field is indexed (D37).
- Type changes in place cause version skew: 2 builds read the same bytes differently.
- Source: [ND-S7][ND-S22]; [NE-S17][NE-S20].

**D70.** If an entity is added, then consider a new key prefix or collection with its own version starting at 1, and a key designed from its access patterns. Or consider a new table.
- Same-table prefix benefit: in single-table design, existing overloaded indexes can serve the new entity.
- Same-table prefix cost: the new entity shares backup, encryption and stream with the rest.
- New table benefit: separate settings and easy removal.
- New table cost: no item collections shared with other entities.
- Prefer: check whether existing indexes serve the new patterns before adding an index.
- Source: [ND-S2][ND-S19][ND-S20][ND-S30].

**D71.** If a new access pattern is added, then consider a new table (Cassandra) or a new secondary index (DynamoDB), back-filled from the system of record. Or consider a view fed by a change stream.
- New table or index benefit: existing tables do not change, so the change is additive and dropping it reverses it.
- New table or index cost: a back-fill job, and a new attribute on old items means a scan and update of every item.
- View benefit: the source stays untouched.
- View cost: a stream consumer to run.
- Keep 1 table as the system of record, so that dropping a query table loses no data.
- Source: [ND-S2][ND-S18][ND-S19].

**D72.** If a relation grows from 1-to-few into 1-to-many, then consider this order: create the referenced collection or subcollection, write new children to it, move embedded children out in a background job, move readers, and remove the embedded array in a new version. Or consider the subset pattern, which keeps the newest children embedded.
- Staged move benefit: the embedded array stays readable until the end, so rollback is a reader switch.
- Staged move cost: 2 places to read during the move.
- Subset benefit: the common read stays 1 request.
- Subset cost: 2 places to update for good.
- Source: [ND-S23][ND-S29][ND-S22][ND-S21].

**D73.** If an entity is removed, then consider this order: remove readers, remove references from other aggregates, stop writes, archive, then delete by key prefix or drop the collection. Or consider archive only.
- Delete benefit: storage and handlers go away.
- Delete cost: the step is reversible only from the archive.
- Archive-only benefit: fully reversible.
- Archive-only cost: storage and the risk of stale readers. (inference)
- Entity-class removals made up 15.1% of changes in the studied projects. In Firestore, deleting a parent leaves its subcollections.
- Source: [ND-S31][ND-S30][ND-S29]; [NE-S10] p10.

**D74.** If a partition or row key changes, then consider a copy into a new table with the new key, dual writes, a switch of readers, and a drop of the old table. Or consider a new secondary index with the new key, keeping the old primary key.
- New table benefit: the old table is the rollback until the drop.
- New table cost: a full copy and double writes.
- Index benefit: no data copy.
- Index cost: the old key still decides the data distribution and any hot spot.
- Source: [ND-S28][ND-S27][ND-S19].

**D75.** If any change might need a rollback, then consider keeping the old shape, its read handler and its data until a scan proves disuse. Or consider copy-and-transform, which keeps the source untouched. Or consider an archive taken before each delete.
- Keep-old benefit: rollback is a deploy, not a data repair.
- Keep-old cost: both shapes in code and data for longer.
- Copy-and-transform benefit: the source is a full rollback.
- Copy-and-transform cost: double storage during the change.
- Archive benefit: deletes become reversible.
- Archive cost: a restore path to build and test. (inference)
- Source: [NE-S20][NE-S12][NE-S6]; [ND-S31].
