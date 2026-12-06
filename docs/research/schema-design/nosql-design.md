# NoSQL schema design for document, key-value and wide-column stores

Research report. Scope: schema design techniques that let a NoSQL data model grow (add entities, attributes, relations, access patterns, tenants) and contract (deprecate, remove, merge, split) without downtime or data loss. Stores covered: document (MongoDB, Firestore), key-value (DynamoDB, Redis) and wide-column (Cassandra, Bigtable, HBase).

## Summary

1. Design from the access patterns, not from the entities. Group data that is read and written together into one aggregate, and key each table, partition or document by the query that reads it [S2][S15][S26].
2. Put an explicit version number on every stored record and let the application read every live version. Migrate old records lazily on access or in a background job, never in a stop-the-world batch [S7][S9][S22].
3. Denormalize only where the update path is known and cheap. Duplicate immutable or rarely changed fields. Reference data that changes often or grows without bound [S3][S23].
4. Choose row keys and partition keys for even load and for locality. Avoid keys that start with a timestamp or a sequential id. Treat a key change as a data migration [S1][S27][S28].
5. Add an optional validator on top of the schemaless store once the shape is stable, and start it in a permissive mode (MongoDB `moderate` level) so old records do not block writes [S11][S24][S25].

Empirical evidence shows that NoSQL schemas change often: 2.8% to over 30% of commits touch the schema, against under 2% in a relational study, and additions dominate [S8].

## Techniques

Each technique has 5 parts: what it is, when to use it, growth, contraction and costs.

### T1. Aggregate-oriented design

- **What it is.** An aggregate is a cluster of closely related data that the application reads and writes as one unit. Key-value values, documents and column families are all aggregates. The aggregate is the boundary for atomic writes [S13][S14][S15]. The term comes from Domain-Driven Design aggregates [S16].
- **When to use it.** When most reads and writes touch one aggregate at a time, for example one order with its lines, or one user with their settings. Fowler recommends a relational or graph store when the same data must be sliced in many different ways [S15].
- **Growth.** A new attribute goes inside the aggregate with no change to other aggregates. A new access pattern that crosses aggregates needs a materialized view or a second aggregate shape, often built by map-reduce [S14][S15].
- **Contraction.** Removing an attribute is local to the aggregate. Splitting an aggregate needs a data migration, because the aggregate is the unit of storage and of atomicity.
- **Costs.** Queries across aggregates are harder and slower. Relationships between aggregates are not enforced by the store [S14].

### T2. Query-first modeling (Chebotko method for Cassandra)

- **What it is.** A 4-step workflow: conceptual model, application workflow (the list of queries), logical model, physical model. 4 principles guide it: know your data, know your queries, nest data, duplicate data. 5 mapping rules map each query to a table: entities and relationships become tables (MR1), equality-search attributes become the leading key columns and the partition key (MR2), range-search attributes become clustering columns (MR3), ordering attributes become clustering columns with a sort direction (MR4), and key attributes complete the primary key so each row is unique (MR5) [S2]. The Apache Cassandra documentation uses this method and its notation, one table per query, named `<entity>_by_<lookup>` [S26].
- **When to use it.** Wide-column stores where joins do not exist and each read must hit one partition. The method assumes the query list is known up front.
- **Growth.** A new query adds a new table. Existing tables do not change, so the change is additive and safe. The new table must be back-filled from the source data.
- **Contraction.** A query that is no longer used lets you drop its table. Before you drop it, confirm that no reader uses it. Data that exists only in that table is lost, so keep 1 table as the system of record.
- **Costs.** Every duplicated value must be written to every table that holds it, and the Cassandra docs do not say how to keep the copies in sync [S26]. Designs that depend on deletes create tombstones that slow reads [S26].

### T3. Workload-driven and cost-based schema design

- **What it is.** The designer gives a conceptual model plus a weighted workload of queries and updates. An optimizer picks the column families or document structures. NoSE uses a binary integer program to choose column families and query plans for Cassandra [S3][S4]. De Lima and Mello map an EER conceptual schema plus workload and data volume to embed and reference decisions for document stores [S5][S6]. Atzeni et al. propose NoAM, a system-independent abstract model, as an intermediate step before mapping to a specific store [S10].
- **When to use it.** When the workload is known and measurable, and the schema has many entities and queries. The tools capture expert rules of thumb without encoding them [S3].
- **Growth.** A new query or a change in query weights is a new input. The optimizer produces a new schema, and the difference between old and new schemas is the migration plan. NoSE produced a different schema for each workload mix it was given [S3].
- **Contraction.** Removing a query from the workload lets the optimizer remove column families that only served it.
- **Costs.** On the RUBiS benchmark NoSE was up to 125 times faster than an expert schema for 1 transaction and 1.8 times faster on the weighted average. When writes were weighted 100 times, NoSE was slower than the expert schema, because it does not know which queries run together [S3]. The tools are research prototypes. Each recommendation still needs a data migration to reach.

### T4. Single-table design (DynamoDB)

- **What it is.** All entity types of 1 service live in 1 table. Items that are read together share a partition key, so they form an item collection that 1 query returns. Keys use generic names (`PK`, `SK`), sort keys encode the entity type, and secondary indexes are overloaded so 1 index serves many access patterns. Adjacency lists model many-to-many relations. Write sharding adds a suffix to hot keys [S17][S18][S19][S20].
- **When to use it.** When the access patterns are known and stable, entities are read together, and latency per request matters. The AWS guide says single-table design fits entities with high access correlation [S20].
- **Growth.** A new entity type adds new key prefixes in the same table. A new access pattern often needs a new secondary index. If the pattern needs a new attribute on old items, a back-fill job must scan and update every item. DeBrie calls this "friction", not impossible [S18].
- **Contraction.** Removing an entity type means deleting its items by key prefix. Backups, encryption and streams are shared by the whole table, so you cannot drop or archive 1 entity type at the table level [S20].
- **Costs.** Steep learning curve. All entities share 1 backup, 1 encryption key and 1 change stream. Higher-level SDK mappers and GraphQL resolvers are harder to use [S18][S20]. Analytics needs the data unwound first [S18].

### T5. Embed or reference

- **What it is.** A decision rule for each relation in a document store. Embed when the data is read together, updated together, archived together, is a "has-a" relation, or must change in 1 atomic write. Reference when the child side has high cardinality, grows without bound, is large, is written at different times, can exist without its parent, or when duplication is too hard to manage [S23]. Firestore expresses the same choice as nested maps versus subcollections, and keeps documents "lightweight" by moving large child lists, such as chat messages, to subcollections [S29].
- **When to use it.** For every relation in a document model, at design time and again when an access pattern changes.
- **Growth.** A new 1-to-few relation can be embedded with no change to other collections. A relation that starts small and grows should be moved to a reference before it hits size limits [S23].
- **Contraction.** An embedded field is removed with the document. A referenced collection can be dropped once no document points to it. In Firestore, deleting a parent document does not delete its subcollections, so contraction needs an explicit delete [S29].
- **Costs.** Embedding duplicates data and makes multi-document updates necessary when the shared data changes. Referencing costs extra reads or `$lookup` joins. Distributed transactions cost more than single-document writes [S23].

### T6. Controlled denormalization (extended reference and computed values)

- **What it is.** Copy only the fields that readers need from a related record (extended reference), or store a precomputed value (computed pattern) [S21]. Classify each duplicated value: immutable, temporal (a value at a point in time, such as the shipping address on an order), stale-sensitive or stale-tolerant [S23].
- **When to use it.** Read-heavy paths where the copied fields change rarely or where the copy should freeze at write time.
- **Growth.** Adding a copied field is additive. The writer of the source record must learn to update the new copy, or a trigger must do it [S23].
- **Contraction.** Removing a copied field needs no back-fill. Readers must fall back to the source record first.
- **Costs.** Update anomalies: each change to the source must reach every copy. MongoDB advises a reference when the data changes often, because "frequently updating duplicate data can cause heavy workloads" [S23]. NoSE's results show the right level of denormalization depends on the update weight [S3]. All 10 projects in the Scherzinger and Sidortschuck study had at least 1 denormalized entity class [S8].

### T7. Document structure patterns (polymorphic, attribute, bucket, outlier, subset)

| Pattern | What it does | Growth | Contraction |
|---|---|---|---|
| Polymorphic | Keeps similar but not equal documents in 1 collection [S21][S31] | A new subtype is a new document shape, no new collection | A dead subtype is deleted by its type field |
| Attribute | Moves many similar fields into an array of key-value pairs so 1 index covers them [S21] | A new attribute is a new array entry, no new index | Removing an attribute deletes array entries |
| Bucket (group data) | Groups a series of events into 1 document per time window [S31] | New data goes to new buckets | Old buckets are archived or deleted whole |
| Outlier | Handles rare large documents in a separate path so they do not drive the main design [S21] | Keeps the common shape stable as outliers grow | The outlier path can be removed when outliers stop |
| Subset | Keeps the most used part of a large relation in the main document, the rest elsewhere [S21] | New detail goes to the secondary document | Rarely used detail can be dropped from the main document first |
| Archive | Moves old data to separate storage [S31] | Keeps the hot collection small | The main tool for contraction by age |

- **When to use them.** Polymorphic and attribute suit catalogs with variable fields. Bucket suits time series. Outlier and subset suit relations with a long tail.
- **Costs.** Each pattern adds application logic. The attribute pattern makes per-field validation and typing harder. MongoDB's own pages on these patterns list few disadvantages [S21].

### T8. Schema version field with lazy, eager or no migration

- **What it is.** Each document carries a `schema_version` field. Documents without it are version 1. The application has a handler for each live version and writes only the newest version [S22]. Existing data is migrated in 1 of 3 ways: all at once (eager), on access (lazy), or never [S22]. Research names the same choice eager, lazy stepwise and lazy composite migration. Lazy composite migration collapses a chain of pending changes into 1 step [S7][S9]. Sadalage and Fowler give the same advice: schemaless stores still have an implicit schema in code, so read in a tolerant way and migrate incrementally [S14].
- **When to use it.** Whenever downtime is not allowed or a full migration takes hours or more [S22]. Add the field before the first schema change, not after.
- **Growth.** A new attribute or shape is a new version number. Old documents keep working through their handler.
- **Contraction.** A field removal is a new version without that field. When no document of an old version remains, delete that version's handler. Lazy migration never finishes on data that is never read, so a background sweep is needed before an old handler can go.
- **Costs.** Code must keep handlers for every live version. An indexed field that moves between versions can need 2 indexes during migration [S22]. Lazy migration adds latency to the first read of each old record. Klettke et al. propose blending lazy and eager migration to balance these costs [S9]. Scherzinger and Sidortschuck report that backward compatibility with legacy entities "may become an overwhelming task" [S8].

### T9. Declarative evolution operations

- **What it is.** A small language of 5 operations on entity kinds: add, delete, rename, move (a property to another entity kind) and copy (a property to another entity kind) [S7]. Object mappers implement some of them lazily, for example Objectify's `@AlsoLoad` renames a field on load [S8].
- **When to use it.** As the vocabulary for every schema change record. Each change in the evolution playbook below maps to 1 or more of these operations.
- **Growth.** Add and copy cover new attributes and new denormalized copies.
- **Contraction.** Delete, rename and move cover removal, renaming, merging and splitting of entity kinds.
- **Costs.** Move and copy compute joins across entity kinds. Wide-column stores cannot rename a property or move it between column families easily [S7]. Renames cannot be detected automatically from code history [S8].

### T10. Row key and partition key design for even load

- **What it is.** Bigtable keeps rows in lexicographic order and splits row ranges into tablets, the unit of distribution and load balancing. Keys should be chosen for locality, for example a reversed host name (`com.google.maps/index.html`) keeps 1 domain's pages together [S1]. Keys that start with a timestamp or a sequential id send all new writes to 1 node (a hot spot) [S27][S28]. Bigtable docs put a high-cardinality value such as a user id before a timestamp, use `#` as a delimiter, put low-cardinality segments first and pad numbers [S27]. HBase docs list salting, deterministic hashing and key reversal as ways to spread writes [S28].
- **When to use it.** Every wide-column table and every DynamoDB partition key. Redis Cluster has the same issue with hash slots: hashtags `{...}` put keys in 1 slot, but too many keys in 1 slot harm performance [S30].
- **Growth.** A new tenant or entity type gets its own key prefix. A new access pattern that needs a different key order needs a second table or index. DynamoDB write sharding adds suffixes to spread a hot key [S19].
- **Contraction.** A prefix-scoped key layout lets you delete or archive 1 tenant or 1 entity type by range.
- **Costs.** HBase row keys cannot be changed. A key change is a delete and a reinsert of every row [S28]. Bigtable docs warn that the wrong key leads to "a painful data migration process later" [S27]. Salting and hashing make range reads harder [S28].

### T11. Column families by access and retention

- **What it is.** A column family groups columns that are read together and share settings. Bigtable families must exist before use, should be few and should rarely change, while the number of columns is unbounded [S1]. Garbage collection (keep the last n versions, or keep values newer than an age) is set per family [S1][S27].
- **When to use it.** Group columns by retention and access, not by entity.
- **Growth.** A new column inside an existing family needs no schema change. A new family is a table update [S27].
- **Contraction.** Retention rules delete old versions without application code. A whole family can be dropped when its data is no longer needed.
- **Costs.** HBase "does not do well with anything above two or three column families" [S28]. Bigtable supports about 100 per table [S27].

### T12. Key naming schema for key-value stores

- **What it is.** Redis has no namespaces. The documented convention is `object-type:id` with colons between sections, for example `user:1000:followers` [S30]. DynamoDB single-table design uses the same idea in sort keys such as `ORDER#123` [S19].
- **When to use it.** Every key-value store. The key name is the only schema the store has.
- **Growth.** A new entity type is a new prefix. New sub-records extend the key path.
- **Contraction.** `SCAN` with a prefix pattern finds the keys of a retired type without blocking the server. `KEYS` blocks the server and is for debugging only [S30]. A time to live (`EXPIRE`) removes keys automatically [S30].
- **Costs.** Very long keys cost memory and lookup time. A rename of a key pattern is a full rewrite [S30].

### T13. Optional validation on a schemaless store

- **What it is.** A JSON Schema validator attached to a collection. MongoDB supports `$jsonSchema` validators with a level (`strict`, `moderate`, and `constraint` since 9.0) and an action on failure [S24][S25]. Pezoa et al. gave the first formal semantics of JSON Schema and showed that validation scales: they validated all 18.4 million Wikidata entities [S11].
- **When to use it.** MongoDB recommends validation for "an established application with a defined data structure" [S24]. Rules need not cover every field.
- **Growth.** Add a new field as optional in the validator, then make it required after back-fill.
- **Contraction.** Remove a field from `required` before writers stop sending it. `moderate` lets old invalid documents be updated without validation, so the validator can tighten before all data is clean [S25].
- **Costs.** `strict` does not check old documents, but updates to an old invalid document fail [S25]. Pezoa et al. found that validators disagreed on border cases of the draft standard, so behavior can differ between tools [S11].

### T14. Schema inference from stored data

- **What it is.** Tools that read a schemaless database and infer every version of each entity and relation. Sevilla Ruiz et al. infer versioned conceptual schemas and use them to draw the schema and to generate validators [S12].
- **When to use it.** Before a contraction, to learn which versions and fields still exist in the data. Before adding a validator (T13).
- **Growth.** Shows which new versions have appeared since the last design review.
- **Contraction.** Shows when the last document of an old version is gone, so the handler in T8 can be removed.
- **Costs.** Inference reads the whole dataset. Tools that union all fields as nullable produce wrong combinations [S12].

## Evolution playbook

Each list uses the operations of T9 and the version field of T8. Run each step only after the previous step is deployed everywhere.

### Add a field

1. Add the field as optional to the validator, if there is one [S24].
2. Increase `schema_version`. Make readers accept documents with and without the field [S22].
3. Make writers write the field.
4. Back-fill old records lazily on access or with a background job [S9][S22].
5. When inference or a count shows no old version left, make the field required [S12].

### Change a field (rename, retype or move)

1. Add the new field with the new name, type or location (steps 1 to 3 above).
2. Write both old and new fields for 1 release.
3. Migrate old records to the new field [S7].
4. Move readers to the new field.
5. Stop writing the old field. Remove it from the validator. Delete it from stored records.
6. If the field is indexed or is part of a key, build the new index first and keep both during the migration [S22]. A key change is a copy into a new table, then a switch, then a drop [S28].

### Remove a field

1. Confirm that no reader uses it. Remove it from readers first.
2. Remove it from `required` in the validator [S25].
3. Stop writing it. Increase `schema_version`.
4. Delete it from stored records with a background job, or let retention rules expire it [S27].
5. Delete copies of the field in other aggregates, if it was denormalized [S23].

### Add an entity

1. Choose its aggregate boundary and its key prefix or collection [S15][S30].
2. List its access patterns and design its key from them [S2].
3. In single-table design, check that existing indexes can serve its access patterns before you add a new index [S19].
4. Add a validator for it once its shape is stable [S24].

### Change an entity (split or merge)

1. Write the new shape to a new collection, table or key prefix. Keep the old one.
2. Write to both shapes, or derive the new shape from a change stream.
3. Back-fill the new shape from the old one, using move and copy operations [S7].
4. Move readers to the new shape. Stop writes to the old shape. Archive, then delete it [S31].

### Remove an entity

1. Remove all readers. Remove all references from other aggregates.
2. Stop writes.
3. Archive the data if it must be kept [S31].
4. Delete by key prefix (`SCAN`, not `KEYS`, in Redis) or drop the collection or table [S30]. In Firestore, delete subcollections explicitly [S29].

### Add a relation

1. Decide embed or reference with the rules in T5 [S23].
2. For a wide-column store, add a table for each new query that follows the relation [S2].
3. For DynamoDB, add an adjacency-list item or an index [S19].
4. Back-fill the relation for existing data.

### Change a relation (one-to-few becomes one-to-many)

1. Create the referenced collection or subcollection [S23][S29].
2. Write new children to it. Keep reading the embedded array.
3. Move embedded children out in a background job.
4. Move readers. Remove the embedded array in a new schema version [S22].

### Remove a relation

1. Remove readers that follow it.
2. Delete reference fields, embedded copies, and tables or indexes that only served it [S2].
3. Delete edge items (DynamoDB adjacency list) by key prefix.

## Anti-patterns

| Anti-pattern | Failure it causes | Source |
|---|---|---|
| Row key that starts with a timestamp or a sequential id | All new writes go to 1 node (hot spot). Latency rises for other tables on the instance too | [S27][S28] |
| Choosing the row key late | A key cannot be changed in place. The fix is a full delete and reinsert | [S27][S28] |
| Unbounded embedded arrays | Documents grow past memory and size limits and become slow to read and write | [S23][S29] |
| Duplicating data that changes often | Update anomalies and heavy write load to keep copies in sync | [S23][S3] |
| Designs that rely on deletes in Cassandra (queues) | Tombstones slow reads | [S26] |
| Treating "schemaless" as "no schema" | The implicit schema lives in code. Data becomes heterogeneous and hard to evolve | [S7][S14] |
| Version inferred from which fields exist | Ambiguous handlers. MongoDB prefers an explicit version field | [S22] |
| Too many column families in HBase | Performance degrades above 2 or 3 families | [S28] |
| Single-table design with GraphQL or per-entity backup needs | Loses the latency benefit and keeps the costs | [S18][S20] |
| `KEYS` in Redis application code | Blocks the server for seconds on large databases | [S30] |
| Repeated updates to 1 row (for example a counter per device) | Hot spot on 1 row | [S27] |

## Disputes

| D | Topic | Side A | Side B |
|---|---|---|---|
| D1 | Single-table or multi-table in DynamoDB | Use 1 table per service. Item collections give 1-request reads and overloaded indexes serve many patterns [S17][S19] | Single-table design is an advanced pattern with a steep learning curve. Multi-table design is "good and sufficient" when entities are not read together. GraphQL and young products are exceptions [S18][S20] |
| D2 | Hashing row keys | HBase docs recommend salting, hashing or key reversal to spread writes [S28] | Bigtable docs recommend human-readable keys instead of hashed values, because hashing removes sort order and makes Key Visualizer harder to use [S27] |
| D3 | How much to denormalize | Duplicate data per query. Duplication is better than a join [S2][S26] | The right level depends on update weight. A cost-based tool beat an expert design on reads, but lost when writes grew 100 times [S3]. Reference data that changes often [S23] |
| D4 | Eager or lazy migration | Lazy migration costs less, because only data that is read is migrated [S9]. MongoDB lists "migrate on access" and "never migrate" as valid [S22] | Eager migration gives 1 schema in the data, simpler code and simpler validators. Lazy migration leaves old versions forever and handler code grows [S7][S8] |
| D5 | Is a schemaless store schemaless | Firestore enforces no schema, and documents in 1 collection can differ [S29] | Every application has an implicit schema in code that must be managed and migrated [S7][S14]. NoSQL schemas churn more than relational schemas [S8] |
| D6 | Column family count | Bigtable supports about 100 families per table [S27] | HBase works badly above 2 or 3 families [S28]. The HBase guide itself says to think about 10 when you port a Bigtable design |
| D7 | Venue of NoSE | The ticket names "Mior et al. NoSE, VLDB 2017" | The opened sources place NoSE at ICDE 2016 and IEEE TKDE 2017 [S3][S4]. No VLDB version was found |

Scope note: Couchbase was in scope, but no Couchbase source was opened. The document-store findings come from MongoDB and Firestore sources. No arXiv survey dedicated to NoSQL schema design was found. Atzeni et al. [S10] is the closest peer-reviewed overview.

## Bibliography

Tiers: 1 foundational paper, 2 peer-reviewed paper, 3 arXiv preprint, 4 book or book author, 5 engineering blog or vendor documentation. Status: `opened` means the full text was read. `abstract only` means only the abstract, a catalog record or a summary was read.

| Id | Citation | Tier | Status |
|---|---|---|---|
| S1 | Fay Chang, Jeffrey Dean, Sanjay Ghemawat, Wilson C. Hsieh, Deborah A. Wallach, Mike Burrows, Tushar Chandra, Andrew Fikes, Robert E. Gruber. "Bigtable: A Distributed Storage System for Structured Data". OSDI 2006, pp. 205-218. https://research.google/pubs/bigtable-a-distributed-storage-system-for-structured-data/ | 2 | opened |
| S2 | Artem Chebotko, Andrey Kashlev, Shiyong Lu. "A Big Data Modeling Methodology for Apache Cassandra". IEEE International Congress on Big Data (BigData Congress) 2015, pp. 238-245. https://ieeexplore.ieee.org/document/7207225 (full text read from the authors' upload at https://www.slideshare.net/slideshow/datamodelingpaper/49659552) | 2 | opened |
| S3 | Michael J. Mior, Kenneth Salem, Ashraf Aboulnaga, Rui Liu. "NoSE: Schema Design for NoSQL Applications". ICDE 2016. DOI 10.1109/ICDE.2016.7498239. Full text read from University of Waterloo technical report CS-2015-17: https://cs.uwaterloo.ca/sites/default/files/uploads/documents/cs-2015-17_0.pdf | 2 | opened |
| S4 | Michael J. Mior, Kenneth Salem, Ashraf Aboulnaga, Rui Liu. "NoSE: Schema Design for NoSQL Applications". IEEE Transactions on Knowledge and Data Engineering 29(10), 2017. DOI 10.1109/TKDE.2017.2722412 | 2 | abstract only |
| S5 | Claudio de Lima, Ronaldo dos Santos Mello. "A workload-driven logical design approach for NoSQL document databases". iiWAS 2015. DOI 10.1145/2837185.2837218 | 2 | abstract only |
| S6 | Claudio de Lima, Ronaldo dos Santos Mello. "On proposing and evaluating a NoSQL document database logical approach". International Journal of Web Information Systems 12(4), 398-417, 2016. DOI 10.1108/IJWIS-04-2016-0018 | 2 | abstract only |
| S7 | Stefanie Scherzinger, Meike Klettke, Uta Störl. "Managing Schema Evolution in NoSQL Data Stores". arXiv:1308.0514, 2013 (DBPL 2013 workshop paper; venue not checked). https://arxiv.org/abs/1308.0514 | 3 | opened |
| S8 | Stefanie Scherzinger, Sebastian Sidortschuck. "An Empirical Study on the Design and Evolution of NoSQL Database Schemas". ER 2020, LNCS 12400, pp. 441-455. DOI 10.1007/978-3-030-62522-1_33. Preprint arXiv:2003.00054 | 2 | opened |
| S9 | Meike Klettke, Uta Störl, Manuel Shenavai, Stefanie Scherzinger. "NoSQL schema evolution and big data migration at scale". IEEE BigData 2016, pp. 2764-2774. DOI 10.1109/BigData.2016.7840924 | 2 | abstract only |
| S10 | Paolo Atzeni, Francesca Bugiotti, Luca Cabibbo, Riccardo Torlone. "Data modeling in the NoSQL world". Computer Standards & Interfaces 67, 103149, 2020. DOI 10.1016/j.csi.2016.10.003 | 2 | abstract only |
| S11 | Felipe Pezoa, Juan L. Reutter, Fernando Suárez, Martín Ugarte, Domagoj Vrgoč. "Foundations of JSON Schema". WWW 2016, pp. 263-273. DOI 10.1145/2872427.2883029 | 2 | opened |
| S12 | Diego Sevilla Ruiz, Severino Feliciano Morales, Jesús García Molina. "Inferring Versioned Schemas from NoSQL Databases and Its Applications". ER 2015, LNCS 9381, pp. 467-480. DOI 10.1007/978-3-319-25264-3_35 | 2 | abstract only |
| S13 | Pramod J. Sadalage, Martin Fowler. "NoSQL Distilled: A Brief Guide to the Emerging World of Polyglot Persistence". Addison-Wesley, 2012. ISBN 978-0-321-82662-6 | 4 | abstract only |
| S14 | Martin Fowler. "Key Points from NoSQL Distilled". martinfowler.com, 2012. https://www.martinfowler.com/articles/nosqlKeyPoints.html | 4 | opened |
| S15 | Martin Fowler. "Aggregate Oriented Database". martinfowler.com bliki, 2012-01-19. https://www.martinfowler.com/bliki/AggregateOrientedDatabase.html | 4 | opened |
| S16 | Eric Evans. "Domain-Driven Design: Tackling Complexity in the Heart of Software". Addison-Wesley, 2003. ISBN 0-321-12521-5 | 4 | abstract only |
| S17 | Alex DeBrie. "The DynamoDB Book". Self-published, 2020. https://www.dynamodbbook.com/ | 4 | abstract only |
| S18 | Alex DeBrie. "The What, Why, and When of Single-Table Design with DynamoDB". alexdebrie.com, 2020-02-05. https://www.alexdebrie.com/posts/dynamodb-single-table/ | 5 | opened |
| S19 | Rick Houlihan. "DynamoDB deep dive: Advanced design patterns" (DAT333). AWS re:Invent 2021, slides. https://d1.awsstatic.com/events/reinvent/2021/DynamoDB_deep_dive_Advanced_design_patterns_DAT333.pdf | 5 | opened |
| S20 | Amazon Web Services. "Data Modeling foundations in DynamoDB". Amazon DynamoDB Developer Guide, accessed 2026-12-03. https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/data-modeling-foundations.html | 5 | opened |
| S21 | Ken W. Alger, Daniel Coupal. "Building with Patterns: A Summary". MongoDB blog, 2019-04-26 (updated 2025-04-24). https://www.mongodb.com/blog/post/building-with-patterns-a-summary | 5 | opened |
| S22 | Ken W. Alger, Daniel Coupal. "Building with Patterns: The Schema Versioning Pattern". MongoDB blog, 2019-04-19. https://www.mongodb.com/blog/post/building-with-patterns-the-schema-versioning-pattern | 5 | opened |
| S23 | MongoDB, Inc. "Embedded Data Versus References". MongoDB Manual, accessed 2026-12-03. https://www.mongodb.com/docs/manual/data-modeling/concepts/embedding-vs-references/ | 5 | opened |
| S24 | MongoDB, Inc. "Schema Validation". MongoDB Manual, accessed 2026-12-03. https://www.mongodb.com/docs/manual/core/schema-validation/ | 5 | opened |
| S25 | MongoDB, Inc. "Specify Validation Level for Existing Documents". MongoDB Manual, accessed 2026-12-03. https://www.mongodb.com/docs/manual/core/schema-validation/specify-validation-level/ | 5 | opened |
| S26 | The Apache Software Foundation. "Logical Data Modeling". Apache Cassandra 4.1 documentation. https://cassandra.apache.org/doc/4.1/cassandra/data_modeling/data_modeling_logical.html | 5 | opened |
| S27 | Google Cloud. "Schema design best practices". Bigtable documentation, accessed 2026-12-03. https://docs.cloud.google.com/bigtable/docs/schema-design | 5 | opened |
| S28 | The Apache Software Foundation. "Apache HBase Reference Guide", chapter "HBase and Schema Design", sections 36 and 37. https://hbase.apache.org/book.html | 5 | opened |
| S29 | Google Firebase. "Cloud Firestore Data model". Firebase documentation, accessed 2026-12-03. https://firebase.google.com/docs/firestore/data-model | 5 | opened |
| S30 | Redis Ltd. "Keys and values". Redis documentation, accessed 2026-12-03. https://redis.io/docs/latest/develop/using-commands/keyspace/ | 5 | opened |
| S31 | MongoDB, Inc. "Schema Design Patterns". MongoDB Manual, accessed 2026-12-03. https://www.mongodb.com/docs/manual/data-modeling/design-patterns/ | 5 | opened |

Counts: 31 sources. 12 are tier 1, 2 or 3 (S1 to S12). None is tier 1.
