# NoSQL schema evolution and data versioning

This report covers how a data schema changes over time when the store does not enforce it: document and key-value stores, serialized messages, and event stores.
"Growth" means adding entities, attributes, relations, access patterns or tenants.
"Contraction" means deprecating, removing, merging or splitting them without downtime or data loss.

## Summary

1. **Expand, migrate, contract.** Add the new shape next to the old one, move readers and writers, and only then remove the old shape [S20][S11].
2. **Version field in each record, plus lazy or hybrid migration.** Each record states its schema version. Code upgrades old records when it reads them, and a background job clears the rest [S1][S3][S4][S19].
3. **Compatibility rules at the encoding layer.** New fields get defaults (Avro) or new tag numbers (Protobuf, Thrift). Removed tags and names are reserved and never reused [S14][S15][S16][S17].
4. **A schema registry that rejects incompatible changes.** Use a transitive compatibility mode and upgrade consumers or producers in the order the mode requires [S18].
5. **Upcasting for immutable event logs.** Transform old events to the current shape at read time. Use copy-and-transform to clear long upcaster chains [S12][S23].

NoSQL schemas change more often than relational ones: 2.8% to over 30% of commits change the schema, against under 2% in a relational study [S10].
Additions are the most common change. Removals are rarer but are where data loss happens.

## Techniques

Each technique lists: what it is, when to use it, how it supports growth, how it supports contraction, and its costs.

### T1. Schema version field in each record

- **What:** Each document or entity holds a numeric version property. The application keeps one read handler per live version. A record with no version field counts as version 1 [S19]. Scherzinger et al. add the version property to every entity and increment it on each evolution step, and call it an established development practice [S1]. Axon stores a revision number with each event for the same purpose [S23].
- **When:** Always, in a store with no enforced schema. Lazy migration (T2), query rewriting (T7) and upcasting (T13) all need it.
- **Growth:** A new attribute or a new shape ships as a new version. Old and new records coexist with no downtime [S19].
- **Contraction:** A removal can target only records at a given version, for example `delete blogpost.url where blogpost.version = 1` [S1]. The version count shows when an old version has no records left, so its handler can go.
- **Costs:** The application must handle every live version, which adds code. A field that moved to a new path can need 2 indexes during the transition [S19]. MongoDB prefers an explicit field over inferring the version from which fields are present [S19].

### T2. Lazy migration (migrate on read, read-repair)

- **What:** A release does not touch stored data. When the application reads a legacy record, it converts the record to the current version and writes it back [S1][S3]. The Objectify mapper for Google Datastore supports this with annotations such as `@AlsoLoad` (rename on load) and `@IgnoreSave` (drop on next save) [S1][S10].
- **When:** Large stores where much data is cold, and cloud stores billed per read and write. Eager migration of data that nobody reads again is wasted cost [S1][S2].
- **Growth:** Ship a new field with zero migration cost at release time [S3].
- **Contraction:** A dropped field leaves each record the next time that record is saved. Cold records keep the field until a later sweep.
- **Costs:** Runtime latency on the first read of each legacy record [S3][S4]. The store holds "migration debt", the cost to bring all records to the current version [S3]. Long chains of pending changes compound per read [S2]. Scherzinger et al. warn that lazy migration is "little understood" and risky on production data, because the transforms are custom code with no static check [S1]. Queries over unmigrated records need rewriting (T7) [S4].

### T3. Eager migration (batch)

- **What:** At release, a job reads every affected record, transforms it, increments its version and writes it back [S1][S3].
- **When:** Small stores, or when read latency is the main requirement. It also suits a change that queries or indexes must see everywhere at once.
- **Growth:** All records have the new shape at once. Read latency stays minimal and no migration debt builds up [S3].
- **Contraction:** A deleted field is gone from all records after the job. This is the only technique in this list that physically removes all copies in one step.
- **Costs:** Highest migration cost, because cold data is migrated too [S3][S4]. For a busy interactive application "the right moment for migrating all entities may never come", since the job runs while the application is live [S1].

### T4. Hybrid migration: incremental, predictive, self-adapting

- **What:** Strategies between eager and lazy. **Incremental** migrates lazily, then clears all legacy records at set points, for example after a number of schema changes or at night [S3][S4]. **Predictive** tracks access frequency with exponential smoothing and migrates the predicted hot set at each release. The rest migrates lazily [S4]. **Self-adapting** changes the strategy and its parameters at run time to stay inside service-level bounds on latency and cost [S3].
- **When:** Production stores with a skewed access pattern (hot and cold data), with explicit bounds on read latency and migration spend [S3].
- **Growth:** Fast releases with bounded read latency for hot data.
- **Contraction:** Incremental sweeps put a time limit on how long a deprecated field survives in cold data.
- **Costs:** More moving parts: access tracking, a prediction set size, a scheduler. Hillenbrand et al. rate the strategies on migration cost, latency, precision and recall, and no single strategy wins on all of them [S3]. Möller classifies the strategies on 4 dimensions with the same aim: an advisor that picks a strategy per case [S5].

### T5. Composite migration of version chains

- **What:** When a record is many versions behind, compose the pending chain of operations into 1 equivalent operation that jumps straight to the current version [S2].
- **When:** Long-lived lazy stores where some records skip many releases.
- **Growth:** Keeps lazy migration affordable after many releases.
- **Contraction:** An add followed by a delete of the same field composes to nothing, so the record is never written with a field that is already gone.
- **Costs:** Needs declarative operations (T6). Custom code cannot be composed. Source opened as abstract only.

### T6. Declarative schema evolution operations

- **What:** A small language of operations on a kind of entity: `add`, `delete`, `rename`, `move`, `copy`, each with an optional `where` selection [S1]. Darwin implements the same operations and generates a data migration for each schema operation [S4]. Add, delete and rename are proven "safe" in the formal model [S1].
- **When:** When migrations must be reviewed, composed (T5), or applied both eagerly and lazily from 1 definition.
- **Growth:** `add` with a default value. `copy` and `move` let a new entity take attributes from a related entity, which supports denormalized access patterns.
- **Contraction:** `delete`, `rename` and `move` express removal, renaming and the split or merge of entities as data.
- **Costs:** The language covers structure, not arbitrary value changes. Teams still write custom code for value transforms.

### T7. Query rewriting across schema versions

- **What:** A query written for version n is rewritten for each stored version: forward through the evolution operations, or backward through their inverses. The subqueries run, and the results are unioned [S4].
- **When:** With lazy or hybrid migration, when queries (not only reads by key) must see all records.
- **Growth:** New code can query on a new field and still find unmigrated records.
- **Contraction:** Old code can keep running during the migrate phase of T16.
- **Costs:** 1 subquery per live version. It is a prerequisite for lazy and hybrid migration in Darwin [S4]. Few production tools offer it outside Darwin. No production source found.

### T8. Schema inference and version history extraction

- **What:** Read the stored data and derive a schema from it. Klettke et al. extract a schema outside the store and use similarity measures to find structural outliers [S6]. Baazizi et al. infer a schema on Spark that records which fields are mandatory and which are optional, and fuse types to keep the schema concise [S7]. Their later version lets the analyst set the trade-off between precision and conciseness [S8]. Sevilla Ruiz et al. infer each "entity version", that is each structural variant of an entity type, plus references between entities [S9]. Darwin extracts the version history incrementally [S4].
- **When:** On an existing store with no documented schema, before a migration, and as a periodic audit.
- **Growth:** Shows which shapes exist before a team adds to them.
- **Contraction:** Before removing a field, inference shows how many records still hold it and in which versions. Outlier detection finds records a migration missed [S6].
- **Costs:** A full scan of the data, run on a batch engine for large stores [S7]. The result describes the data, not the intent. An optional field can be a real option or a half-finished migration.

### T9. Reader and writer schema resolution with defaults (Avro)

- **What:** The decoder takes the writer's schema and the reader's schema and converts between them. Fields match by name. A writer field that the reader lacks is ignored. A reader field that the writer lacks takes the reader's default, and with no default the read fails. Aliases map renamed fields. An unknown enum symbol takes the enum default [S15]. Every record stores its writer schema, or a version or hash that a registry resolves [S14].
- **When:** Data in files, Kafka topics or database rows where the writer schema can travel with the data.
- **Growth:** Add a field with a default. Old records read with the default [S14][S15].
- **Contraction:** Only a field that has a default can be removed, so that old readers can still fill it [S14]. Rename in 2 steps: readers add the new name as an alias first, then writers switch [S14].
- **Costs:** The reader must get the exact writer schema [S14]. Type changes are limited to the listed promotions, for example `int` to `long` [S15].

### T10. Field tags, reserved numbers and unknown fields (Protocol Buffers, Thrift)

- **What:** Each field has a tag number on the wire, and names are not encoded [S14]. Proto3 parsers keep unknown fields and write them back [S16].
- **When:** RPC and stored messages where readers and writers deploy at different times.
- **Growth:** A new field gets a new tag. Old readers skip it [S14].
- **Contraction:** Delete the field and reserve its number and its name, so no one reuses them [S16][S17]. "Never re-use a tag number" [S17].
- **Costs:** Rules to follow by hand or by lint: never add a required field, almost never change a field type or a default [S17]. Converting a message to JSON drops unknown fields [S16], so a JSON hop can silently remove data that a newer writer added.

### T11. Schema registry with compatibility modes

- **What:** A registry stores each version of a subject's schema and rejects a new version that breaks the configured rule. The modes are BACKWARD, FORWARD, FULL, their TRANSITIVE variants, and NONE. The default is BACKWARD, which checks only the latest version [S18].

| Mode | New schema checked against | Typical allowed change | Upgrade first |
|---|---|---|---|
| BACKWARD | latest version | remove a field | consumers |
| FORWARD | latest version | add a field | producers |
| FULL | latest version | add or remove optional fields only | either |
| *_TRANSITIVE | all earlier versions | same as above | same as above |
| NONE | nothing | anything | no guarantee |

- **When:** Any stream or store with more than 1 team, or with consumers the producer does not deploy.
- **Growth:** FORWARD or FULL lets producers add fields before consumers know them [S18].
- **Contraction:** BACKWARD lets consumers stop reading a field before producers stop writing it [S18].
- **Costs:** A non-transitive mode checks only the latest version. A long-retained topic can still hold data that the newest schema cannot read. Use a TRANSITIVE mode when old data stays [S18].

### T12. Tolerant reader (weak schema)

- **What:** The consumer reads only the fields it needs, ignores the rest, and keeps parsing in 1 place [S21]. In event sourcing this is "weak schema": events are described minimally and projections tolerate variation. 11 of 25 interviewed engineers used it [S12].
- **When:** Consumers of data that other teams own.
- **Growth:** Producers add fields with no consumer change [S21].
- **Contraction:** A consumer that never read a field is not affected when it goes. Consumers can share their reader tests with the producer, so the producer's build catches a breaking change [S21].
- **Costs:** Each projection handles variation itself [S12]. The tolerance can hide a missing field until a later step fails.

### T13. Event upcasting

- **What:** Old events stay unchanged in the store. At read time, a chain of upcasters converts each event revision to the next, before projections see it [S12][S23]. An upcaster can split 1 event into several, change its type, or move a field between events [S23]. 12 of 25 engineers used it [S12].
- **When:** Event-sourced systems where the log must stay immutable.
- **Growth:** A new event revision ships with 1 upcaster from the previous revision.
- **Contraction:** A field or event type is removed from the code. The upcaster maps old data away, and the stored history stays complete [S23].
- **Costs:** Loading slows as upcasters accumulate, and the store holds mixed versions [S12]. Upcasters cannot change identifiers, aggregate data or timestamps [S23].

### T14. Versioned event types

- **What:** A changed event becomes a new event type next to the old one. The store is not transformed [S12].
- **When:** Rare, large changes in meaning.
- **Growth:** The new type carries the new meaning.
- **Contraction:** None while old events exist. The old type stays in code.
- **Costs:** Application logic fills with version branches. Only 2 of 25 engineers used it [S12].

### T15. Copy-and-transform (event store or collection)

- **What:** Write transformed data to a new stream, collection or store. Leave the original untouched, then switch readers [S12][S11]. Young's book covers copy-replace, including on a live system and to change stream boundaries [S22]. In-place transformation is the alternative: rewrite stored records directly [S12].
- **When:** To clear a long upcaster chain, to fix wrong stream or entity boundaries, or when an eager change is too risky to run in place.
- **Growth:** Lets a team re-split entities or streams for new access patterns.
- **Contraction:** Lets a team merge or split entities and drop old shapes with the source kept as a rollback.
- **Costs:** Slow on large stores [S12]. Needs a deployment strategy such as blue-green or expand-contract [S11]. In-place transformation breaks immutability, risks data loss and can force projection rebuilds [S12].

### T16. Expand, migrate, contract (parallel change)

- **What:** 3 phases. Expand: add the new form next to the old. Migrate: move clients over, which is usually the longest phase. Contract: remove the old form once nothing uses it. Most database refactorings follow this pattern [S20]. Overeem et al. list expand-contract as a deployment strategy for event store conversion [S11].
- **When:** Every change that is not purely additive: rename, type change, move, split, merge, removal.
- **Growth:** The expand phase is a plain addition.
- **Contraction:** The contract phase is the only safe point to remove. It is safe only after both code and data no longer use the old form.
- **Costs:** 2 or more releases per change. Both forms live in code and data during the migrate phase.

### T17. Data contracts and schema governance

- **What:** A versioned document that states a dataset's schema and its status. ODCS (Open Data Contract Standard, from Bitol) has a required contract `version` and a `status` with values such as `proposed`, `draft`, `active`, `deprecated`, `retired` [S24]. A registry (T11) enforces the schema part on each write [S18].
- **When:** Data shared across team boundaries, such as event streams and warehouse tables.
- **Growth:** A new contract version adds fields under review.
- **Contraction:** The `deprecated` then `retired` status gives consumers a stated notice period before removal [S24].
- **Costs:** Process and tooling. The standard describes the contract, and enforcement comes from other tools. No peer-reviewed source found on outcomes.

### T18. Rename and drop on load (mapper annotations, aliases)

- **What:** The object mapper or decoder maps an old name to a new field on read. Examples: Objectify `@AlsoLoad("name") String fullName`, Objectify `@IgnoreSave` to read a field but not write it back [S1], and Avro aliases [S15].
- **When:** A rename or removal in a lazily migrated store.
- **Growth:** No direct growth role.
- **Contraction:** Renames and drops happen record by record on next save, with no batch job.
- **Costs:** The annotation must stay until no record holds the old name. Only a scan (T8) or a sweep (T4) shows when that is true. Scherzinger and Sidortschuck warn that keeping entity classes compatible with all legacy entities "could become an overwhelming task" [S10].

## Evolution playbook

Each list assumes T1 (version field) and T16 (expand, migrate, contract).

### Add a field

1. Add the field as optional, with a default (Avro) or a new tag (Protobuf) [S15][S16].
2. Register the schema. A FORWARD or FULL check must pass [S18].
3. Deploy readers that tolerate the field being absent (T12).
4. Deploy writers that set the field and the new version number [S19].
5. Backfill old records lazily or with a hybrid sweep, if code needs the value on every record (T2, T4).
6. Make the field logically required only in code. Do not add a required field at the schema level [S17].

### Change a field (rename, type, meaning)

1. Expand: add a new field with the new name or type. Do not change the old field in place [S17][S20].
2. Writers write both fields.
3. Readers read the new field and fall back to the old one (`@AlsoLoad`, Avro alias) [S1][S15].
4. Migrate old records lazily, eagerly or by a hybrid strategy (T2 to T4).
5. Run inference (T8) to confirm that no record holds only the old field.
6. Contract: stop writing the old field, then remove it as in "Remove a field".

### Remove a field

1. Mark the field deprecated in the contract [S24].
2. Remove all reads of the field. Consumers upgrade first under BACKWARD [S18].
3. Stop writing the field.
4. Remove the field from the schema. Reserve its Protobuf number and name [S16][S17]. In Avro, a field can go only if it has a default [S14].
5. Remove the stored values with a versioned `delete ... where version = n` (eager) or drop-on-save (lazy) [S1].
6. Scan the store to confirm that no record holds the field (T8). Only then remove the read fallback.

### Add an entity

1. Add the entity type with its own version field starting at 1.
2. If it denormalizes data from another entity, fill it with `copy` (T6) [S1].
3. Add references as fields with a default of absent, so old records stay valid.

### Change an entity (split or merge)

1. Expand: create the new entity types and write to both shapes.
2. Fill the new shape with `move` and `copy` operations, or with copy-and-transform into a new collection or stream [S1][S12].
3. Switch readers to the new shape. Use query rewriting (T7) where readers must see both shapes [S4].
4. Contract: stop writing the old shape, then remove it as in "Remove an entity".

### Remove an entity

1. Deprecate it in the contract and find all readers [S24].
2. Remove readers, then writers.
3. Remove references to it from other entities. NoSQL stores rarely enforce referential integrity, so check references in code or by a scan [S10].
4. Delete or archive the records. In an event store, prefer copy-and-transform to a new store over in-place deletion, unless law requires deletion (for example GDPR) [S12].

### Add a relation

1. Add a reference field or an embedded array, optional with a default of absent.
2. Fill it lazily or with a batch job.
3. If an access pattern needs both sides, decide which side holds the copy, and give it a `copy` operation [S1].

### Remove a relation

1. Stop reading the reference or embedded data.
2. Stop writing it.
3. Delete the field as in "Remove a field". For an embedded copy, remove it with `delete` or `move` back to the owner entity [S1].

## Anti-patterns

| Anti-pattern | Failure it causes | Source |
|---|---|---|
| Reuse a deleted Protobuf tag number | Old data decodes into the wrong field. | [S16][S17] |
| Add a required field | Old records and old writers fail validation at run time. | [S14][S17] |
| Change a field type or default in place | Version skew: 2 builds read the same bytes differently. | [S17] |
| Remove an Avro field that has no default | Old readers cannot decode new data. | [S14] |
| Non-transitive compatibility on long-retained data | New schema passes the check but cannot read old records. | [S18] |
| Rewrite messages through JSON in an intermediate service | Unknown fields from newer writers are dropped. | [S16] |
| Eager migration of a large live store at each release | High cost, and "the right moment ... may never come". | [S1][S3] |
| Lazy migration with no sweep | Migration debt grows, and deprecated fields live forever in cold data. | [S3] |
| Infer the version from which fields are present | Ambiguous reads when 2 versions share a shape. | [S19] |
| In-place rewrite of an event store | Immutability lost, data loss, forced projection rebuilds. | [S12] |
| Versioned event types as the default technique | Application logic fills with version branches. | [S12] |
| Custom, untested lazy-migration code on production data | Corrupted entities that cannot be recovered. | [S1] |

## Disputes

1. **Lazy migration: safe default or risk?** MongoDB presents migrate-on-access as a no-downtime benefit [S19]. Scherzinger et al. call lazy migration "little understood" and risky on production data [S1]. Hillenbrand et al. hold that neither extreme is right and that the strategy must adapt to latency and cost bounds [S3].
2. **Event store: immutable or editable?** Upcasting and copy-and-transform keep the log immutable [S12][S23]. 5 of 25 engineers still rewrite events in place for fixes, and data-privacy law can force removal [S12]. Some event stores leave out update operations on purpose [S12].
3. **Where to start in event sourcing.** Overeem et al. advise versioned events and weak schema first, then upcasting [S12]. The same study finds versioned events the least used technique (2 of 25) and upcasting among the most used (12 of 25) [S12]. Axon treats upcasting as the standard path [S23].
4. **Required fields.** Protobuf guidance says never add a required field [S17]. The Confluent JSON Schema table allows adding a required field under FORWARD compatibility [S18]. The difference comes from who must read the data: FORWARD protects only old readers.
5. **Tolerance or enforcement.** The tolerant reader accepts what it can and ignores the rest [S21]. A registry and a data contract reject a non-conforming schema at write time [S18][S24]. Most systems combine both: enforcement at the producer, tolerance at the consumer.
6. **Explicit version or inferred schema.** MongoDB and Scherzinger et al. store an explicit version [S1][S19]. The inference work reconstructs versions from the data itself [S6][S9]. The inference papers target stores where no version was recorded.

## Scope coverage

| Scope topic | Techniques or findings |
|---|---|
| NoSQL schema evolution (Scherzinger, Klettke, Störl; Darwin; lazy, eager, hybrid) | T2, T3, T4, T5, T6, T7 [S1]-[S5] |
| Schema inference from JSON (Klettke 2015; Baazizi; Ruiz) | T8 [S6]-[S9] |
| Version fields, read-repair, lazy migration on read | T1, T2, T18 |
| Avro, Protobuf, Thrift, Confluent registry compatibility | T9, T10, T11 |
| Kleppmann DDIA chapter 4 | Definitions below [S13], encoding rules [S14] |
| Event sourcing schema change (Overeem et al.) | T12 to T15 [S11][S12] |
| Data contracts and governance | T17 [S24]. No peer-reviewed source found. |
| Safe field removal without an enforced schema | Playbook "Remove a field", T10, T18 |

Kleppmann defines backward compatibility as newer code reading data written by older code, and forward compatibility as older code reading data written by newer code. A database needs both, because old and new code and data coexist [S13].

## Bibliography

Tiers: 1 foundational, 2 peer-reviewed, 3 arXiv preprint, 4 book, 5 engineering blog or vendor documentation.

| Id | Citation | Tier | Status |
|---|---|---|---|
| S1 | Scherzinger, S., Klettke, M., Störl, U. "Managing Schema Evolution in NoSQL Data Stores." DBPL 2013 (14th Int. Symposium on Database Programming Languages), Riva del Garda, 2013. arXiv:1308.0514. https://arxiv.org/abs/1308.0514 | 2 | opened |
| S2 | Klettke, M., Störl, U., Shenavai, M., Scherzinger, S. "NoSQL schema evolution and big data migration at scale." 2016 IEEE Int. Conf. on Big Data, pp. 2764-2774, 2016. DOI 10.1109/BigData.2016.7840924 | 2 | abstract only |
| S3 | Hillenbrand, A., Störl, U., Nabiyev, S., Klettke, M. "Self-adapting data migration in the context of schema evolution in NoSQL databases." Distributed and Parallel Databases 40:5-25, 2022. DOI 10.1007/s10619-021-07334-1 | 2 | opened |
| S4 | Störl, U., Klettke, M. "Darwin: A Data Platform for NoSQL Schema Evolution Management and Data Migration." EDBT/ICDT 2022 Workshops, CEUR-WS, 2022. https://epub.uni-regensburg.de/59830/1/dataplat_short3.pdf | 2 | opened |
| S5 | Möller, M. L. "Data evolution and migration strategies for NoSQL databases." 30th GI-Workshop Grundlagen von Datenbanken, CEUR-WS Vol-2126, 2018. https://ceur-ws.org/Vol-2126/paper2.pdf | 2 | opened |
| S6 | Klettke, M., Störl, U., Scherzinger, S. "Schema extraction and structural outlier detection for JSON-based NoSQL data stores." BTW 2015, LNI P-241, pp. 425-444, 2015. https://dl.gi.de/handle/20.500.12116/2420 | 2 | abstract only |
| S7 | Baazizi, M.-A., Ben Lahmar, H., Colazzo, D., Ghelli, G., Sartiani, C. "Schema Inference for Massive JSON Datasets." EDBT 2017, pp. 222-233, 2017. DOI 10.5441/002/edbt.2017.21 | 2 | opened |
| S8 | Baazizi, M.-A., Colazzo, D., Ghelli, G., Sartiani, C. "Parametric schema inference for massive JSON datasets." The VLDB Journal 28(4):497-521, 2019. DOI 10.1007/s00778-018-0532-7 | 2 | abstract only |
| S9 | Sevilla Ruiz, D., Feliciano Morales, S., García Molina, J. "Inferring Versioned Schemas from NoSQL Databases and Its Applications." ER 2015, LNCS 9381, pp. 467-480, 2015. DOI 10.1007/978-3-319-25264-3_35 | 2 | abstract only (author slides opened) |
| S10 | Scherzinger, S., Sidortschuck, S. "An Empirical Study on the Design and Evolution of NoSQL Database Schemas." ER 2020, LNCS 12400, pp. 441-455, 2020. DOI 10.1007/978-3-030-62522-1_33. arXiv:2003.00054 | 2 | opened |
| S11 | Overeem, M., Spoor, M., Jansen, S. "The Dark Side of Event Sourcing: Managing Data Conversion." IEEE SANER 2017, pp. 193-204, 2017. DOI 10.1109/SANER.2017.7884621 | 2 | abstract only (author slides opened) |
| S12 | Overeem, M., Spoor, M., Jansen, S., Brinkkemper, S. "An Empirical Characterization of Event Sourced Systems and Their Schema Evolution: Lessons from Industry." arXiv:2104.01146, 2021. https://arxiv.org/abs/2104.01146 | 3 | opened |
| S13 | Kleppmann, M. Designing Data-Intensive Applications, chapter 4 "Encoding and Evolution." O'Reilly, 2017. ISBN 9781449373320. https://www.oreilly.com/library/view/designing-data-intensive-applications/9781491903063/ch04.html | 4 | abstract only |
| S14 | Kleppmann, M. "Schema evolution in Avro, Protocol Buffers and Thrift." Author blog, 5 December 2012. https://martin.kleppmann.com/2012/12/05/schema-evolution-in-avro-protocol-buffers-thrift.html | 5 | opened |
| S15 | Apache Software Foundation. "Apache Avro 1.11.1 Specification", section Schema Resolution. https://avro.apache.org/docs/1.11.1/specification/ | 5 | opened |
| S16 | Google. "Language Guide (proto 3)", section Updating a Message Type. https://protobuf.dev/programming-guides/proto3/ | 5 | opened |
| S17 | Google. "Proto Best Practices: Dos and Don'ts." https://protobuf.dev/best-practices/dos-donts/ | 5 | opened |
| S18 | Confluent. "Schema Evolution and Compatibility for Schema Registry on Confluent Platform." https://docs.confluent.io/platform/current/schema-registry/fundamentals/schema-evolution.html | 5 | opened |
| S19 | Alger, K. W., Coupal, D. "Building with Patterns: The Schema Versioning Pattern." MongoDB blog, 19 April 2019. https://www.mongodb.com/blog/post/building-with-patterns-the-schema-versioning-pattern | 5 | opened |
| S20 | Sato, D. "ParallelChange." martinfowler.com, 13 May 2014. https://martinfowler.com/bliki/ParallelChange.html | 5 | opened |
| S21 | Fowler, M. "TolerantReader." martinfowler.com, 9 May 2011. https://martinfowler.com/bliki/TolerantReader.html | 5 | opened |
| S22 | Young, G. Versioning in an Event Sourced System. Leanpub. https://leanpub.com/esversioning | 4 | abstract only (table of contents opened) |
| S23 | AxonIQ. "Event Versioning", Axon Framework Reference 4.10. https://docs.axoniq.io/axon-framework-reference/4.10/events/event-versioning/ | 5 | opened |
| S24 | Bitol. "Open Data Contract Standard (ODCS)", Fundamentals, v3.2.0. https://bitol-io.github.io/open-data-contract-standard/latest/fundamentals/ | 5 | opened |

Sources: 24. Tier 1, 2 or 3: 12 (S1 to S12). No tier 1 source applies to this topic.
