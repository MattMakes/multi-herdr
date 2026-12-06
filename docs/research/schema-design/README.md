# Schema design for change: a cross-paradigm guide

This guide combines 5 research reports on relational, NoSQL and graph schemas.
Its question: how do you design a schema that grows and contracts with the product, without downtime or data loss?
"Growth" means adding entities, attributes, relations, access patterns or tenants.
"Contraction" means deprecating, removing, merging or splitting them.

Citation format: `<report file> [S<n>]`. The source `S<n>` is in the bibliography of that report.

## Summary

1. Every paradigm changes a live schema the same way: expand, migrate, contract. Add the new shape, move all readers and writers, then remove the old shape (P1).
2. Removal is the dangerous step. Make it a separate release, and remove only after logs, a loud failure or a data scan prove that nothing uses the old shape (P2).
3. Most change is additive. Design so that new facts become new columns, tables, versions or types, not edits of old ones (P3).
4. Choose identity and partition keys first and carefully. A key is the most expensive thing to change in all 3 paradigms (P4, P5).
5. Turn enforcement on in stages: validate new writes first, old data later, and loosen rules before a contraction (P6).
6. Mark the version of data and schemas explicitly, and keep a final sweep for lazily migrated data (P7, P8).
7. Duplicate a fact only where its update path is known. Otherwise store it once and reference it (P9).
8. Choose relational for data that many queries slice in many ways, NoSQL aggregates for known, stable access patterns at scale, and graph for traversals of variable depth (decision table below).
9. The reports do not settle the default for migration timing (lazy or eager), the place of compatibility logic (database or application), or the use of foreign keys (Gaps and disputes).

## Principles that hold across all 3 paradigms

### P1. Change by expand, migrate, contract

A change that a running reader or writer can see is split into 3 phases.
Expand adds the new structure next to the old one.
Migrate moves every client and every record.
Contract removes the old structure.

- Relational: Sato's parallel change, applied to most database refactorings: relational-design.md [S27][S26]; relational-evolution.md [S15][S14]. Stripe ran it with dual writes, backfill, read switch and write switch at full availability: relational-design.md [S25]; relational-evolution.md [S16].
- NoSQL: the same 3 phases for records and for encodings: nosql-evolution.md [S20]. Expand-contract is a deployment strategy for event store conversion: nosql-evolution.md [S11]. The NoSQL design playbook writes both fields for 1 release, migrates, then stops the old field: nosql-design.md [S7][S22].
- Graph: the Neo4j refactoring tutorial moves a `languages` property to `Language` nodes in the same order: graph.md [S24]. graph.md states that no graph source names the pattern itself.

A purely additive change needs only the expand phase, because old code ignores it: relational-evolution.md [S14].
If the contract phase never runs, the schema ends worse than before: relational-evolution.md [S15].

### P2. Prove disuse before removal, and remove in a separate release

- Relational: GitLab ignores a column in release M and drops it in release M+1, never in the same release: relational-evolution.md [S26]. Stripe made access to a deprecated field raise a hard error to find hidden users: relational-evolution.md [S16]. Removal is safe only as the last step, after every reader has moved: relational-design.md [S25][S27].
- NoSQL: scan the store to confirm that no record holds the field before the read fallback goes: nosql-evolution.md [S6][S9]. Schema inference shows when the last record of an old version is gone: nosql-design.md [S12]. Consumers stop reading a field before producers stop writing it (BACKWARD mode): nosql-evolution.md [S18].
- Graph: emergent schema discovery shows types that no data uses as empty or shrinking clusters: graph.md [S8]. `owl:deprecated` marks a term before a later, incompatible version removes it: graph.md [S11].

### P3. Design so that growth is additive

Additions dominate schema change in every paradigm.

- Relational: in Wikipedia, ADD COLUMN was 38.7% of all operators and CREATE TABLE 8.9%: relational-evolution.md [S4]. Add Table and Add Column are the most common change types: relational-design.md [S16]. Anchor Modeling and Data Vault turn every change into an extension: relational-design.md [S7][S8].
- NoSQL: additions are the most common change: nosql-evolution.md [S10]; nosql-design.md [S8]. In Cassandra, a new query is a new table, and existing tables do not change: nosql-design.md [S2].
- Graph: an expansive rewrite of the schema (add a type, add a property) needs no data propagation, because existing data still matches: graph.md [S6]. A new subtype under a parent label keeps parent queries working: graph.md [S29].

Corollary: old, central structures are the hardest to remove. Wide relational tables survive and are rarely removed: relational-evolution.md [S8]. Put new concepts in new tables, collections or types.

### P4. Give each entity a stable identity that carries no change-prone meaning

- Relational: use a surrogate key, and keep the natural key as a `UNIQUE` constraint. A merge or split then needs only a remap of ids: relational-design.md [S2][S28].
- NoSQL: a key cannot change in place. A key change is a delete and reinsert of every row: nosql-design.md [S28][S27].
- Graph: PG-Keys modes (EXCLUSIVE, MANDATORY, SINGLETON) and GQL key labels make the key the join condition for a merge or split: graph.md [S2][S29].

### P5. Pick the partition and tenant key before data has to move

- Relational: put the tenant id first in every primary key so tenants can be moved and removed: relational-design.md [S24]. Notion's lesson is to shard earlier, and GitHub grouped tables into domains before it moved them: relational-evolution.md [S24][S25].
- NoSQL: a row key that starts with a timestamp or a sequential id sends all writes to 1 node, and a late key choice leads to "a painful data migration process later": nosql-design.md [S27][S28].
- Graph: a tenant label, tenant property or named graph is the selector that deletes or exports 1 tenant: graph.md [S28].

### P6. Turn enforcement on in stages, and loosen it before a contraction

- Relational: `ADD CONSTRAINT ... NOT VALID` checks new rows at once, and `VALIDATE CONSTRAINT` checks old rows later under a weaker lock: relational-design.md [S19]; relational-evolution.md [S22].
- NoSQL: a MongoDB validator at level `moderate` lets old invalid documents be updated while the rules tighten: nosql-design.md [S25]. A schema registry rejects incompatible schemas by a chosen compatibility mode: nosql-evolution.md [S18].
- Graph: PG-Schema OPEN element types and LOOSE graph types accept data that a migration has not yet reshaped: graph.md [S1]. A SHACL shape goes from `sh:Violation` to `sh:Warning` to deactivated: graph.md [S9].

### P7. Mark versions explicitly

- Relational: each schema version is a set of views over 1 physical schema (pgroll, InVerDa): relational-evolution.md [S19][S10]. Each migration is a numbered, versioned script: relational-design.md [S26].
- NoSQL: each record carries a `schema_version` field, and the application keeps 1 handler per live version: nosql-design.md [S22]; nosql-evolution.md [S1][S19]. MongoDB prefers an explicit field to a version inferred from the fields present: nosql-evolution.md [S19].
- Graph: OWL 2 gives each ontology version a version IRI with `owl:priorVersion`, `owl:backwardCompatibleWith` and `owl:incompatibleWith`: graph.md [S11].

### P8. Lazy migration needs a final eager sweep

Lazy conversion makes a change fast, but it never finishes on data that nobody reads.

- Relational: Stripe migrated rows lazily on update and found the rest with offline jobs on snapshots: relational-evolution.md [S16]. Read-time conversion makes the database more complex and must be cleaned at quiet points: relational-evolution.md [S2].
- NoSQL: lazy migration with no sweep lets migration debt grow, and deprecated fields live forever in cold data: nosql-evolution.md [S3]. A background sweep is needed before an old handler can go: nosql-design.md [S22].

### P9. Duplicate a fact only where its update path is known

- Relational: a repeated fact causes update anomalies and inconsistent copies: relational-design.md [S3].
- NoSQL: duplicate immutable or rarely changed fields, and reference data that changes often: nosql-design.md [S23]. The right level of denormalization depends on the update weight: nosql-design.md [S3].
- Graph: repeated values stored as properties (a `languages` list on each movie) are duplicated data; refactor them into nodes: graph.md [S24].

### P10. Describe each change as a small, declarative operation

A named operation makes information loss visible before the change runs.

- Relational: Schema Modification Operators (ADD COLUMN, MERGE TABLE, DECOMPOSE TABLE). PRISM shows which operators lose information: relational-design.md [S15]; relational-evolution.md [S4][S5].
- NoSQL: 5 operations (add, delete, rename, move, copy), each with an optional `where`: nosql-evolution.md [S1]; nosql-design.md [S7]. Declarative operations can be composed into 1 step: nosql-evolution.md [S2].
- Graph: each change is a restrictive or expansive graph rewrite with a computed effect on data: graph.md [S6]. Composite ontology changes state intent, such as "create a common superconcept": graph.md [S13].

### P11. Readers tolerate change they do not need to see

- Relational: never use `SELECT *`, and keep database access in 1 layer: relational-evolution.md [S12][S14].
- NoSQL: a tolerant reader reads only the fields it needs and ignores the rest: nosql-evolution.md [S21]. Proto3 parsers keep unknown fields: nosql-evolution.md [S16].
- Graph: under the open-world assumption, new properties and classes do not break existing data: graph.md [S5].

### P12. Plan the result of each contraction before you run it

A delete, merge or split can have several consistent results.

- Graph: each branch point is a resolution point, for example what happens to orphan subconcepts. An evolution strategy fixes 1 answer for each: graph.md [S13].
- Relational: SMOs show which steps are invertible and which lose information: relational-design.md [S15]. Adding a UNIQUE index through a shadow table silently lost rows at Shopify: relational-evolution.md [S27].
- NoSQL: an add followed by a delete composes to nothing, so the planned chain decides what is written: nosql-evolution.md [S2]. Custom, untested lazy-migration code can corrupt entities: nosql-evolution.md [S1].

## Choosing a paradigm and a layout

Read the table row by row. Pick the row that matches the dominant access pattern, then check change rate and consistency need.

| Access pattern | Change rate | Consistency need | Paradigm and layout | Evidence |
|---|---|---|---|---|
| Ad hoc queries that slice the same data in many ways | Moderate, mostly additive | Strong, multi-entity | Relational, normalized to BCNF or 4NF, surrogate keys | relational-design.md [S3][S4]; nosql-design.md [S15] |
| Read and write 1 cluster of data at a time (an order with its lines) | High, per aggregate | Atomic inside the aggregate only | Document store, aggregate-oriented, embed by T5 rules | nosql-design.md [S15][S23] |
| Known, stable set of queries, low latency at scale | Low for queries, high for attributes | Per partition | Wide-column, 1 table per query (Chebotko), or DynamoDB single-table | nosql-design.md [S2][S20] |
| Known queries, but entities rarely read together, or a young product | High | Per item | DynamoDB multi-table | nosql-design.md [S18][S20] |
| Lookup by key, simple values, expiry | Any | Per key | Key-value, `object-type:id` keys with TTL | nosql-design.md [S30] |
| Traversals of variable depth, many relation types | High for relations | Per transaction | Labeled property graph, specific relationship types, intermediate nodes for rich relations | graph.md [S21][S23] |
| Shared meaning across sources and teams | Slow, versioned | Open world | RDF with RDFS/OWL, plus SHACL for application rules | graph.md [S5][S9] |
| Facts must be answerable "as of time t" | Attributes change at different times | Full history, audit | Relational temporal tables, 6NF, Anchor Modeling or Data Vault | relational-design.md [S5][S7][S11] |
| Sparse, numerous, volatile attributes (clinical data) | Very high | Weak typing acceptable | EAV with a metadata layer, or a JSON column for an atomic datum | relational-design.md [S13][S18] |
| Immutable event log | Event shapes change often | Append only | Event store with versioned events and upcasters | nosql-evolution.md [S12][S23] |
| Messages between services that deploy at different times | Frequent | Backward and forward | Avro or Protobuf with a schema registry, TRANSITIVE mode for retained data | nosql-evolution.md [S14][S18] |

Tenant layout, by tenant size and isolation need:

| Tenants | Relational | NoSQL | Graph |
|---|---|---|---|
| Many and small | Shared tables, tenant id first in the key, row-level security: relational-design.md [S22][S24] | Tenant key prefix: nosql-design.md [S30][S27] | Pool, with a tenant property or label: graph.md [S28] |
| Few, large or regulated | Database per tenant: relational-design.md [S24] | No report gives a per-tenant store rule | Silo, cluster per tenant: graph.md [S28] |
| Mixed | Hybrid that moves a tenant between shared and dedicated: relational-design.md [S24] | No report gives a rule | Hybrid by plan tier; RDF uses 1 named graph per tenant: graph.md [S28] |

## Change playbooks

Each step runs only after the step before it is deployed everywhere.

### Relational

| Change | Steps | Tools | Risk |
|---|---|---|---|
| Add field | 1. Add the column nullable or with a non-volatile default. 2. Deploy writers. 3. Backfill in batches or lazily. 4. If required: `CHECK (col IS NOT NULL) NOT VALID`, `VALIDATE CONSTRAINT`, `SET NOT NULL`. 5. Deploy readers. relational-evolution.md [S22][S16]; relational-design.md [S19] | PostgreSQL `ALTER TABLE`; MySQL `ALGORITHM=INSTANT`; gh-ost or pt-osc on large tables: relational-evolution.md [S21][S17][S18] | NOT NULL without a default fails writes during an online migration: relational-evolution.md [S27]. A constraint scan under an exclusive lock blocks writes: relational-design.md [S19] |
| Rename field | 1. Add the new column. 2. Keep both in sync with dual writes or triggers. 3. Backfill. 4. Compare old and new reads. 5. Switch reads, then writes. 6. Remove the old column (row below). relational-evolution.md [S15][S13][S16] | pgroll views keep the old name for old clients; GitHub Scientist for read comparison: relational-evolution.md [S19][S16] | An in-place rename breaks old readers: relational-evolution.md [S28]. A MySQL type change copies the table and blocks DML: relational-evolution.md [S21] |
| Remove field | 1. Remove code references and mark the column ignored in the ORM (release M). 2. Make leftover access fail loudly. 3. Drop the column after the transition period (release M+1). 4. Remove the ignore rule (release M+2). relational-evolution.md [S26][S16][S13] | ORM ignore rules; query logs; post-deploy migrations: relational-evolution.md [S26] | A drop in the same release as the code change breaks instances with a cached schema: relational-evolution.md [S26]. `DROP COLUMN` does not free space at once: relational-design.md [S19] |
| Split entity | 1. Create the target tables. 2. Dual write. 3. Backfill and verify with sampled comparison and dark reads. 4. Switch reads, then writes. 5. Keep a view under the old name for slow readers. 6. Drop the old table and view. relational-evolution.md [S16][S24]; relational-design.md [S26][S28] | Dual-write code; Vitess or shadow-table tools; views: relational-evolution.md [S20] | Write cost doubles during the migration, and the switch can need a short maintenance window (Notion: 5 minutes): relational-evolution.md [S24] |
| Merge entities | Same steps as a split, into 1 target table. Remap surrogate ids; no business key changes. relational-design.md [S28]; relational-evolution.md [S15] | SMO `MERGE TABLE` as the review vocabulary: relational-evolution.md [S4] | Duplicates across the sources: a UNIQUE index added through a shadow table silently loses rows: relational-evolution.md [S27]. Information loss is visible only if each step is named: relational-design.md [S15] |
| Add relation | 1. Add the foreign key column nullable and backfill it. 2. Add the foreign key `NOT VALID`, then validate. 3. Use a link table for many-to-many, or when the cardinality may change. 4. In a sharded schema, keep the relation inside 1 domain. relational-evolution.md [S22][S23]; relational-design.md [S8] | PostgreSQL `NOT VALID` constraints; link tables | The database cannot enforce a foreign key across shards: relational-evolution.md [S23] |
| Remove relation | 1. Remove code that follows the relation. 2. Drop the foreign key constraint in its own migration. 3. Drop the column or link table as in "Remove field". relational-evolution.md [S26] | As for "Remove field" | As for "Remove field" |

### NoSQL (document, key-value, wide-column, encoded messages)

| Change | Steps | Tools | Risk |
|---|---|---|---|
| Add field | 1. Add the field as optional in the validator, with an Avro default or a new Protobuf tag. 2. Increase `schema_version`; readers accept the field absent. 3. Deploy writers. 4. Backfill lazily or with a sweep. 5. Make the field required only when no old version is left. nosql-design.md [S24][S22][S12]; nosql-evolution.md [S15][S16][S18] | MongoDB `$jsonSchema`; schema registry in FORWARD or FULL mode: nosql-evolution.md [S18] | A required field at the schema level fails old records and old writers: nosql-evolution.md [S17][S14] |
| Rename field | 1. Add the new field. 2. Write both for 1 release. 3. Readers fall back to the old name. 4. Migrate old records. 5. Confirm by inference that no record holds only the old field. 6. Stop writing the old field and remove it. 7. A key rename is a copy into a new table, a switch and a drop. nosql-evolution.md [S1][S15]; nosql-design.md [S7][S28] | Objectify `@AlsoLoad`; Avro aliases; declarative `rename`: nosql-evolution.md [S1][S15] | Renames cannot be detected from code history: nosql-design.md [S8]. A JSON hop drops unknown fields: nosql-evolution.md [S16]. An indexed field can need 2 indexes during the move: nosql-design.md [S22] |
| Remove field | 1. Mark it deprecated in the data contract. 2. Remove reads (consumers first under BACKWARD). 3. Stop writes; remove it from `required`. 4. Reserve its Protobuf number and name; in Avro, remove only a field with a default. 5. Delete stored values by versioned delete, drop-on-save or retention. 6. Delete denormalized copies. 7. Scan to confirm. nosql-evolution.md [S24][S18][S16][S14][S1]; nosql-design.md [S25][S23] | ODCS `deprecated` status; Objectify `@IgnoreSave`; Bigtable garbage collection: nosql-evolution.md [S24][S1]; nosql-design.md [S27] | Reuse of a deleted Protobuf tag decodes old data into the wrong field: nosql-evolution.md [S17]. A non-transitive registry mode passes a schema that cannot read old data: nosql-evolution.md [S18] |
| Split entity | 1. Write the new shape to a new collection, table or key prefix. 2. Dual write, or derive it from a change stream. 3. Backfill with `move` and `copy`, or copy-and-transform. 4. Rewrite queries that must see both shapes. 5. Switch readers, stop old writes, archive, delete. nosql-design.md [S7][S31]; nosql-evolution.md [S12][S4] | Darwin query rewriting; copy-and-transform for event stores: nosql-evolution.md [S4][S12] | The aggregate is the unit of atomicity, so the new shapes lose a shared atomic write: nosql-design.md [S14]. In-place rewrite of an event store loses immutability: nosql-evolution.md [S12] |
| Merge entities | Same steps as a split, with `move` and `copy` into 1 shape. Embed only if the result stays bounded. nosql-evolution.md [S1]; nosql-design.md [S23] | Declarative `move`, `copy`: nosql-evolution.md [S1] | Unbounded embedded arrays grow past size limits: nosql-design.md [S23][S29]. Move and copy compute joins, and wide-column stores cannot move a property between families easily: nosql-design.md [S7] |
| Add relation | 1. Decide embed or reference. 2. Wide-column: add 1 table per new query that follows the relation. 3. DynamoDB: add an adjacency-list item or an index. 4. Backfill. nosql-design.md [S23][S2][S19] | MongoDB references or `$lookup`; Firestore subcollections; DynamoDB secondary indexes: nosql-design.md [S23][S29][S19] | Every duplicated value must be written to every table that holds it, and Cassandra docs do not say how to keep copies in sync: nosql-design.md [S26] |
| Remove relation | 1. Remove readers that follow it. 2. Delete reference fields, embedded copies, and tables or indexes that only served it. 3. Delete adjacency items by key prefix. 4. Check references by scan, because the store does not enforce them. nosql-design.md [S2][S30]; nosql-evolution.md [S10] | Redis `SCAN` (not `KEYS`); Firestore explicit subcollection delete: nosql-design.md [S30][S29] | `KEYS` blocks the server: nosql-design.md [S30]. Deleting a Firestore parent leaves its subcollections: nosql-design.md [S29] |

### Graph (labeled property graph and RDF)

| Change | Steps | Tools | Risk |
|---|---|---|---|
| Add field | 1. Add the property as optional, or rely on an OPEN type. 2. Backfill with batched Cypher or SPARQL updates. 3. Make it NOT NULL or MANDATORY when all data has it. 4. RDF: add a property shape at `sh:Warning`, then raise it to `sh:Violation`. graph.md [S1][S29][S24][S2][S9] | Neo4j `ALTER CURRENT GRAPH TYPE`; SHACL: graph.md [S25][S9] | A strict graph type on a populated database fails on the first conflicting element: graph.md [S26] |
| Rename field | 1. Write the new property next to the old one. 2. Backfill. 3. Move reads. 4. Remove the old property. graph.md [S24] follows this shape; graph.md states that no source names it as a procedure. | Batched Cypher `MATCH ... SET` | GQL rejects a graph type in which 1 property name has 2 value types: graph.md [S29] |
| Remove field | 1. Mark it deprecated (`owl:deprecated`). 2. Make its constraint optional, or lower the shape to `sh:Warning`. 3. Remove reads, then writes. 4. Delete values in batches. 5. `ALTER` the type and restate its full definition. graph.md [S11][S9][S25] | Neo4j `ALTER`; SHACL severities; OWL deprecation | An `ALTER` that omits a property or implied label silently stops enforcing it: graph.md [S25] |
| Split entity | 1. Confirm a stable key across the split. 2. Pick an evolution strategy for instances, edges and subtypes. 3. Apply the change as a rewrite and review its propagated effect. 4. Keep the shared parent label so parent queries still work. graph.md [S2][S13][S6][S29] | PG-Keys; GQL implied labels (`=>`); ReGraph and GRAFT (research): graph.md [S6][S7] | A restrictive schema rewrite deletes or clones data: graph.md [S6]. Most tools offer only 1 resolution, such as cascading deletes: graph.md [S13] |
| Merge entities | 1. Use the key as the join condition. 2. Add a common parent label (Union/Join, for example Post and Comment become Message). 3. Move instances under it. 4. Remove the old labels. graph.md [S2][S6][S29] | GQL abstract node types and implied labels: graph.md [S29] | A merge in the data can change the type of nodes that the rewrite did not touch: graph.md [S6] |
| Add relation | 1. Use a specific relationship type. 2. Use an intermediate node if the relation has its own data or more than 2 ends. 3. Declare the edge type with its endpoints, or join an edge type family. graph.md [S23][S21][S29] | Cypher; GQL edge type families; RDF-star or named graphs for edge context: graph.md [S19][S5] | Generic types (`CONNECTED_TO`) slow every traversal: graph.md [S23]. A hub node with 1 edge per event becomes very dense: graph.md [S21] |
| Remove relation | 1. Confirm no query depends on it. 2. Delete edges in batches. 3. Drop the edge type. 4. Delete intermediate nodes that only served it. graph.md [S21][S25] | Cypher batched deletes; Neo4j `DROP` | Neo4j `DROP` stops enforcement but keeps the data, so the edges must be deleted explicitly: graph.md [S25] |

## Top 10 reading list

1. D. Sato, "ParallelChange" (relational-design.md [S27]; relational-evolution.md [S15]; nosql-evolution.md [S20]). The 3-phase pattern that every report builds on.
2. P. Sadalage, M. Fowler, "Evolutionary Database Design" (relational-evolution.md [S14]). Small versioned migrations, transition periods and a single access layer.
3. J. Xu, "Online migrations at scale", Stripe (relational-evolution.md [S16]). A worked 4-step dual-write migration with lazy and offline backfill and read comparison.
4. GitLab, "Avoiding downtime in migrations" (relational-evolution.md [S26]). An exact release-by-release procedure for removing columns and tables.
5. P. Vassiliadis et al., "Gravitating to Rigidity" (relational-evolution.md [S8]). Evidence that old central tables almost never go away, which shapes first-version design.
6. S. Scherzinger, M. Klettke, U. Störl, "Managing Schema Evolution in NoSQL Data Stores" (nosql-evolution.md [S1]). The version field, the 5 declarative operations, and the lazy-versus-eager trade-off.
7. M. Kleppmann, "Schema evolution in Avro, Protocol Buffers and Thrift" (nosql-evolution.md [S14]). The compatibility rules for fields in encoded data.
8. A. Chebotko et al., "A Big Data Modeling Methodology for Apache Cassandra" (nosql-design.md [S2]). A repeatable query-first method where a new query is a new table.
9. R. Angles et al., "PG-Schema" (graph.md [S1]). Open and closed types, loose and strict graphs: graduated enforcement for property graphs.
10. A. Bonifati et al., "Schema Validation and Evolution for Graph Databases" (graph.md [S6]). Descriptive-to-prescriptive maturity and schema change as graph rewriting with computed propagation.

## Gaps and disputes

### Disputes the reports do not settle

| ID | Question | Positions |
|---|---|---|
| X1 | How far to normalize or denormalize | Normalize to BCNF or 4NF by default: relational-design.md [S3][S4]. Duplicate data per query: nosql-design.md [S2][S26]. The right level depends on the update weight: nosql-design.md [S3]. A high degree of normalization can be faster through table elimination: relational-design.md [S7]. Traditional normal-form design leads to decay: relational-evolution.md [S12] (abstract only). |
| X2 | How often schemas change | NoSQL: 2.8% to over 30% of commits, against under 2% in a relational study: nosql-design.md [S8]. Relational schemas "evolve frequently": relational-design.md [S16]; relational-evolution.md [S7]. Most tables are rigid or quiet: relational-evolution.md [S8]. The numbers measure different units (commits, releases, tables). |
| X3 | Lazy or eager data migration | Lazy is cheaper and avoids downtime: nosql-evolution.md [S19]; nosql-design.md [S9]. Lazy is "little understood" and risky on production data: nosql-evolution.md [S1]. No single strategy wins on all criteria: nosql-evolution.md [S3]. Stripe used both in 1 migration: relational-evolution.md [S16]. |
| X4 | Compatibility in the database or in the application | Views and triggers keep old versions alive in the database: relational-evolution.md [S10][S19][S14]. Dual writes and ORM ignore rules keep it in application code: relational-evolution.md [S16][S24][S26]. NoSQL and graph reports have no database-level option outside research systems (Darwin, ReGraph). |
| X5 | Triggers or log-based change capture | Triggers: relational-evolution.md [S13][S18][S19]. Triggers caused outages at GitHub, which built gh-ost on the binlog: relational-evolution.md [S17]. |
| X6 | Declared referential integrity | PostgreSQL offers staged, low-lock foreign keys: relational-design.md [S19][S20]. Foreign keys are rarely used in 10 open-source applications: relational-design.md [S16]. Sharded relational stores and NoSQL stores cannot enforce them: relational-evolution.md [S23]; nosql-evolution.md [S10]. No report measures whether their absence causes defects. |
| X7 | Length of a transition period | Several quarters or years for shared databases: relational-evolution.md [S13]. 1 release at GitLab: relational-evolution.md [S26]. |
| X8 | Required fields | Never add a required field: nosql-evolution.md [S17]. The Confluent table allows it under FORWARD: nosql-evolution.md [S18]. The relational playbooks add NOT NULL after backfill: relational-evolution.md [S22]. The rule depends on who reads old data. |
| X9 | Is an explicit schema needed for schemaless and graph stores | "No explicit schema" is a key LPG feature: graph.md [S28]. Production graphs need prescriptive schemas: graph.md [S6]. Every application has an implicit schema in code: nosql-design.md [S14][S7]. |
| X10 | Key layout | Hash or salt row keys to spread writes: nosql-design.md [S28]. Keep keys human-readable: nosql-design.md [S27]. UUIDv7 for index locality, UUIDv4 for any security use: relational-design.md [S17][S30]. Natural or surrogate key: relational-design.md [S2][S28], with no measured evidence. |
| X11 | DynamoDB single-table or multi-table | Single table per service: nosql-design.md [S17][S19]. Multi-table is "good and sufficient" when entities are not read together: nosql-design.md [S18][S20]. |

### Gaps

| ID | Gap |
|---|---|
| G1 | No graph source states expand-migrate-contract for a property rename or a relationship type change. The graph playbook rows rest on 1 tutorial: graph.md [S24]. |
| G2 | No report has a Couchbase, TigerGraph, Memgraph or Neptune modeling source (nosql-design.md scope note; graph.md coverage notes). |
| G3 | No report measures the cost of defensive code, of over-designed early tables, or of the absence of foreign keys (relational-evolution.md T10, T12; X6). |
| G4 | No report has a source on per-tenant layout for document or wide-column stores, beyond key prefixes. |
| G5 | Data contracts have no peer-reviewed source on outcomes: nosql-evolution.md [S24]. |
| G6 | Automatic query rewriting across schema versions exists only in research systems (PRISM, Darwin, InVerDa): relational-evolution.md [S5]; nosql-evolution.md [S4]. No production tool was found for NoSQL or graph stores. |
| G7 | No report compares the 3 paradigms on the same workload. The decision table above combines per-paradigm guidance and is not measured. |

### Errors and inconsistencies in the reports

| ID | Report | Issue |
|---|---|---|
| E1 | nosql-design.md [S7] and nosql-evolution.md [S1] | The same paper (Scherzinger, Klettke, Störl, arXiv:1308.0514) is tier 3 with "venue not checked" in nosql-design.md, and tier 2 as DBPL 2013 in nosql-evolution.md. |
| E2 | nosql-design.md [S3][S4] | The ticket for that report named NoSE as "VLDB 2017". The report found ICDE 2016 and IEEE TKDE 2017 and no VLDB version (its dispute D7). |
| E3 | graph.md [S7] | GRAFT is an arXiv preprint marked "to appear in PVLDB 19(13)" and read as abstract only. The venue is not confirmed. |
| E4 | nosql-design.md [S12], [S9]; relational-evolution.md [S12] | Claims rest on abstract-only sources: wrong field combinations from union-based inference, the lazy and eager blend, and Stonebraker's "defensive schemas". Treat them as unverified. |
| E5 | relational-design.md [S29] | Polymorphic associations (AP10) and the EAV antipattern cite a book read as table of contents only. |
| E6 | graph.md [S20] | Robinson et al., *Graph Databases*, is listed but not read; graph.md states that no claim rests on it. |

## Reports

- [Relational schema design](relational-design.md)
- [Relational schema evolution and migration](relational-evolution.md)
- [NoSQL schema design](nosql-design.md)
- [NoSQL schema evolution and data versioning](nosql-evolution.md)
- [Graph schema design and evolution](graph.md)
