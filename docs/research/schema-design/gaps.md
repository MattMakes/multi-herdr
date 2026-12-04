# Gaps in the database and schema design toolset

This report names the needs of real projects that the schema design toolset of this repo does not serve yet.
It ranks each gap and recommends 1 action for it. It does not fill any gap.

Citation format: `[B<n>]` is a source in the Bibliography of this file.
A toolset citation names the file and the line or the statement id, for example `guidance/nosql.md D56`.
All toolset paths are relative to `docs/research/schema-design/` unless they start with `skills/`.

Rank rule: **high** means many projects have the need and a wrong model is expensive to change later.
**Medium** means many projects have the need but the change is cheap, or few projects have it but the change is expensive.
**Low** means few projects have it and the change is cheap, or other skills of the repo already cover most of it.

## Summary

1. **G1, high.** No part of the toolset helps choose between database types when 1 system needs several, or designs the border between 2 stores (outbox, change capture, derived copies).
2. **G2, high.** Privacy and deletion duty (GDPR) and per-tenant access control are covered in 4 statements across 3 files, with no shared method and no NoSQL or graph access-control rule.
3. **G3, high.** Game developers get client save files from other skills, but no guidance for server-side player data: profiles, inventory, currency, leaderboards and their migrations across client versions.
4. **G4, high.** Embedded and on-device stores (SQLite on a phone, console or desktop, SQLite as a save or document file) are absent from the 3 guidance files.
5. **G5, high.** The skills start at the logical schema. No step finds aggregates and bounded contexts first, although the NoSQL guidance makes the aggregate boundary the unit of atomicity.
6. 11 further gaps rank medium and 9 rank low. 13 candidates are not gaps. Section "Recommended next work" lists 14 work units in rank order.

## What the toolset covers today

| Part | What it covers | What it leaves out |
|---|---|---|
| 5 reports (`relational-design.md`, `relational-evolution.md`, `nosql-design.md`, `nosql-evolution.md`, `graph.md`) | Design and evolution of 1 store of 1 paradigm: normal forms, keys, temporal data, tenants, expand-migrate-contract, schema versions, graph schema languages | Choice across paradigms on 1 workload (README.md G7), other store types (time series, search, vector, analytics, embedded, distributed SQL), privacy, access control, game data |
| Synthesis `README.md` | 12 cross-paradigm principles, a decision table, change playbooks, disputes X1 to X11, gaps G1 to G7 | A method for a system with several stores; the decision table is "not measured" (README.md G7) |
| `guidance/relational.md` | Fit check F1 to F6, 12 questions, decision statements D1 to D53, today and tomorrow, warning signs, 14 open choices | Engines other than PostgreSQL and MySQL (0 hits for SQLite, SQL Server, Oracle, Spanner, CockroachDB); index design beyond key locality and JSON keys; dimensional design detail (D4 only routes to it) |
| `guidance/nosql.md` | Document, key-value, wide-column and event logs; 72 statements; GDPR in an event log (D56) | Per-tenant layout rests on inference (D16 and D17, lines 286 to 298); no Cosmos DB, Couchbase or ScyllaDB; no access control per tenant or user |
| `guidance/graph.md` | LPG and RDF; schema strictness; keys; tenants; test with production-sized data (D4) | Neptune, Memgraph and TigerGraph modeling rules (graph.md lines 229 to 230); expand-contract for graph renames has no source (graph.md line 147) |
| `skills/schema-design-relational/`, `-nosql/`, `-graph/` | Interview, fit check, decisions, model for today, test against 3 likely changes, data model record | 1 skill per type; Step 1 stops when another type fits better, but nothing designs a 2-store system; no game data; Step 5 asks for indexes with no index guidance |
| `database-dojo` teammate (ticket 18) | Carries the 3 skills; may write 1 model per type "and the border between them" | No source for that border; `available_skills` lists `data-migrations`, `system-design`, `api-contracts` but no save or game data skill |
| `skills/data-migrations/` | Expand/contract order, online-safe DDL, batched backfills, SQLite 12-step rebuild, non-database formats | Model design; it starts after the model exists |
| `skills/system-design/` | Options, data flow, failure modes, rollout order for a change that adds a store | No store-type choice rules and no data model method |
| `skills/api-contracts/` | Contract evolution of HTTP, RPC, queue and GraphQL boundaries | The coupling between the contract and the stored schema |
| Game data skills: `godot-save-load`, `godot-save-security`, `godot-feature-seams-and-saves`, `ue-serialization-savegames`, `ue-data-assets-tables`, `godot-resource-pattern`, `godot-inventory-system`, `godot-economy-system`, `ue-mass-entity` | Client save formats, save versions and migration tests, tamper evidence, designer data tables and resources, client inventories and economies, Mass ECS | Server-side player data, leaderboards, on-device SQL stores, replay and mod data formats; none is linked from the schema design toolset |

## Gaps

### G1. Choice between database types, and the border between stores in 1 system

- **Need.** Most production systems hold more than 1 store: a relational system of record, a cache, a search index, an analytics copy, an event log. Web services, SaaS products and online games all have this shape. The design question is which data lives where, which store is the source of truth, and how copies stay current.
- **Evidence from the toolset.**
  - Each guidance file has a fit check that sends the engineer to another type (`guidance/relational.md` F1 to F6, `guidance/nosql.md` D1 to D7, `guidance/graph.md` F1 to F9). No file covers a system that needs 2 types at once.
  - Several statements name a second store without a method for the border: `guidance/nosql.md` D1 ("a NoSQL store for the transactions plus a separate analytics copy fed by a change stream"), D10, D64; `guidance/relational.md` F1 ("a document store with a relational reporting copy"); `guidance/graph.md` TH10 (C option "2 copies and a sync job" is inference, line 727).
  - README.md gap G7: "No report compares the 3 paradigms on the same workload."
  - Ticket 18 tells `database-dojo` to write "1 model per type and the border between them". No source supports that step.
  - The words outbox, polyglot and change data capture appear 0 times in the 3 guidance files.
- **Rank: high.** Almost every system past a prototype has 2 or more stores. A wrong border (dual writes without an outbox, an unclear source of truth) causes silent divergence that is expensive to repair [B2][B6].
- **Action.** The border crosses all 3 skills, so no single skill is its home. Write a new guidance file `docs/research/schema-design/guidance/multi-store.md`, then a 4th skill `skills/schema-design-multi-store/`, and add it to `database-dojo` `available_skills:` (its `skills:` list is at the limit of 3), with a body line that loads it when the dojo body step "the border between them" applies. The file covers: source of truth per fact, derived stores, transactional outbox, log-based change capture, idempotent consumers, data on the inside against data on the outside.
- **First sources.** [B1] Fowler, polyglot persistence and its costs. [B2] Richardson, transactional outbox. [B3] Debezium outbox event router. [B6] Kleppmann, derived data from a log. [B4][B5] Helland, data on the inside and outside. [B36] Fowler, CQRS and when not to use it. Toolset: `nosql-evolution.md` (change streams, idempotent consumers), `relational-evolution.md` (gh-ost binlog capture, X5).

### G2. Privacy, deletion duty and access control across all 3 database types

- **Need.** Any product that stores personal data of EU residents must erase it on request and must collect only what each purpose needs [B8][B9]. Multi-tenant SaaS must stop 1 tenant from reading another tenant's rows. Online games store player identities and payment links.
- **Evidence from the toolset.**
  - Relational: Q11 asks about retention and erasure; D40 offers "vacuuming" of history. Row-level security appears in the tenant statement D48, but the MySQL options are inference (`guidance/relational.md` line 774).
  - NoSQL: Q11 and D56 cover personal data in an immutable event log. The worked example's privacy layout is inference (`guidance/nosql.md` line 826). No statement covers access control per tenant or per user. "Encrypt" appears only as a shared table property (D26, line 376).
  - Graph: D32 names GDPR as a reason for a prescriptive schema, and Q10 routes to D32 and D47. No statement covers erasure across copies, edges and inferred triples.
  - No file covers data minimization, pseudonymization, per-subject encryption keys, deletion of personal data in backups, or the duty to inform other controllers that hold copies (Art. 17(2)) [B8].
- **Rank: high.** The duty applies to most products with users. A model that scatters personal data across copies and logs is expensive to change after launch. Shastri et al. report that Redis, PostgreSQL and a commercial database, retrofitted for compliance, performed poorly on GDPR workloads and scaled poorly with the volume of personal data [B7].
- **Action.** A new guidance section "Personal data and access control" in each of the 3 guidance files, written from 1 shared reference file `docs/research/schema-design/guidance/privacy-and-access.md`. Then 1 new reference file `references/privacy-and-access.md` in each of the 3 skills, and 1 new interview question in each `questions.md`. Content: inventory of personal fields, a separate personal-data store, forgettable payloads or crypto-shredding with the legal dispute stated [B10], erasure in copies and backups, row-level security and `FORCE ROW LEVEL SECURITY`, DynamoDB `LeadingKeys` [B11], graph tenant selectors.
- **First sources.** [B8] GDPR Art. 17. [B9] GDPR Art. 25. [B7] Shastri et al., GDPR impact on database systems. [B10] Verraes, crypto-shredding, with the dispute on whether key deletion is erasure. [B11] DynamoDB fine-grained access control. [B17] Spanner gaming guidance on regional configuration for data locality. Toolset: `guidance/nosql.md` D56, `guidance/relational.md` D40.

### G3. Live-service game player data on a server

- **Need.** Online and live-service games keep player profiles, inventories, currencies, entitlements, friends and leaderboards on a server. Each client version that is still in the field reads and writes that data. A duplication bug in a trade or a purchase is a direct economic loss [B17].
- **Evidence from the toolset.**
  - The 3 guidance files and the 3 skills contain no game example. The words game, player and save match 0 to 3 lines in each guidance file, and none is about game data.
  - The repo's game skills cover the client side: `godot-save-load`, `godot-feature-seams-and-saves` and `ue-serialization-savegames` (save formats and versions), `godot-inventory-system` and `godot-economy-system` (in-memory inventories, a client ledger). `godot-dedicated-server` covers host operations, not stored player data.
  - The word leaderboard appears only in `godot-save-security`, `addictive-game-design-review`, `landing-page` and `ue-gameplay-framework`, none of which designs a leaderboard store.
  - No skill names Nakama, PlayFab, or a server database for player data in a model design role.
- **Rank: high.** The users of this toolset include game developers (ticket 19, "The toolset"). Every online game has the need. Item and currency models are expensive to change after launch, because economies and player trust depend on them.
- **Action.** A new reference file `references/game-player-data.md` in `skills/schema-design-nosql/` and in `skills/schema-design-relational/`, each with a worked example (player profile, inventory items, currency with a ledger, leaderboard). Add a "game backend" entry to the `database-dojo` body: it reads these files for a game task. Content: 1 row or item collection per player [B14][B17], 1 row per item with an owner id [B17], conditional or transactional currency updates [B14], optimistic concurrency on player objects [B13], server-only fields [B15], sorted sets for leaderboards [B16], per-title databases [B17].
- **First sources.** [B14] DynamoDB gaming profile schema. [B17] Spanner best practices for a gaming database. [B13] Nakama storage collections. [B15] PlayFab player data. [B16] Redis sorted sets for leaderboards. [B41] TigerBeetle data modeling for a currency ledger.

### G4. Embedded and on-device stores

- **Need.** Mobile apps, desktop tools, single-player games and console titles store data in a local file: SQLite, a Room or Core Data database, or SQLite as the document or save format [B19][B20]. Each app update must migrate the user's data on the device, with no operator present [B22].
- **Evidence from the toolset.**
  - SQLite, DuckDB and "embedded" appear 0 times in `guidance/relational.md` and `guidance/graph.md`. The 6 hits in `guidance/nosql.md` are about embedded documents, not embedded databases.
  - The relational guidance names only PostgreSQL and MySQL (19 and 21 lines). Its online-change rules (D29 to D33, gh-ost, `NOT VALID` constraints) do not apply on a device.
  - `skills/data-migrations/SKILL.md` covers the SQLite 12-step table rebuild. It does not cover the model, the version marker, or migration on devices that skip versions.
  - `skills/swiftdata-pro/` covers SwiftData migrations for Apple platforms only.
- **Rank: high.** Many projects are local-first or have a local cache. A failed migration on a device loses user data with no rollback, and a missing migration path makes Room delete all data if the destructive fallback is on [B22].
- **Action.** A new reference file `skills/schema-design-relational/references/embedded-stores.md`, plus 1 fit statement in `guidance/relational.md` "When this database type fits" for the embedded case. Content: when SQLite fits [B19], SQLite as an application file [B20], `user_version` as the migration marker [B21], a tested migration path from every shipped version [B22], exported schema history [B22], and the link to the game save skills.
- **First sources.** [B19] SQLite, appropriate uses. [B20] SQLite as an application file format. [B21] SQLite `user_version` pragma. [B22] Android Room migrations and migration tests. [B18] Kleppmann et al., local-first software. Repo: `skills/data-migrations/SKILL.md`, `skills/godot-save-load/`.

### G5. The conceptual model before the schema

- **Need.** Before tables or documents, a team finds the entities, the aggregates (the units that change together) and the bounded contexts (the parts of the system where 1 model holds). Every project with more than 1 team or more than 1 subdomain has this need.
- **Evidence from the toolset.**
  - The 3 skills go from the interview straight to "Write the model for today: entities, keys, relations" (`skills/schema-design-relational/SKILL.md` line 73; same step in the 2 sibling skills).
  - `guidance/nosql.md` TH1 says "Design from the access patterns, not from the entities", and D25 makes the aggregate the unit of atomicity. Neither file says how to find the aggregate boundary.
  - Domain-driven design and event storming appear in 0 guidance lines. `nosql-design.md` has 2 hits for domain-driven terms and no method.
- **Rank: high.** A wrong aggregate boundary is the most expensive NoSQL change: a later split "loses the shared atomic write" (`guidance/nosql.md` D5, D25). A wrong context boundary puts 2 meanings of 1 word into 1 table.
- **Action.** A new reference file `references/conceptual-model.md` in each of the 3 skills, and a new Step 1b "find aggregates and contexts" in each `SKILL.md`. Content: aggregates as consistency units [B23], bounded contexts and context maps [B24][B25], event storming as the discovery workshop [B26], immutable data at the context border [B4][B5].
- **First sources.** [B23] Fowler, DDD aggregate. [B24] Fowler, bounded context. [B25] Evans, DDD Reference. [B26] Brandolini, Introducing EventStorming. [B4][B5] Helland. [B42] Fowler, ORM hate (domain model against relational model).

### G6. Index and query design

- **Need.** Every relational and NoSQL model needs indexes that serve its main queries. Wrong or missing indexes are the most common cause of slow queries.
- **Evidence from the toolset.** `guidance/relational.md` covers key locality (D7 to D11) and JSON key indexes (D43), and Q5 says "query shapes decide indexes". No statement covers composite index column order, covering indexes, partial indexes or index cost on writes. The 3 skills tell the engineer to write indexes in Step 5 with no reference for it.
- **Rank: medium.** Every project has the need, but an index is additive and cheap to change compared with a key or an aggregate boundary.
- **Action.** A new reference file `skills/schema-design-relational/references/indexes.md`; a short section in `skills/schema-design-nosql/references/` on secondary index lifecycle.
- **First sources.** [B34] Winand, Use The Index, Luke. [B35] PostgreSQL multicolumn indexes. [B17] Spanner: index write cost and hot indexes. [B37] CockroachDB hash-sharded indexes. Only 4 sources opened; the worker adds MySQL and DynamoDB GSI documentation.

### G7. Analytical models: dimensional design, Data Vault for analytics, lakehouse tables

- **Need.** Products with reports, KPIs or data science keep an analytics copy. Its model (grain, facts, slowly changing dimensions) differs from an OLTP model.
- **Evidence from the toolset.** `guidance/relational.md` D4 routes to "dimensional data marts on top of a normalized or Data Vault layer" and stops. OC1, OC2 and OC6 discuss Data Vault and Anchor Modeling as history-keeping OLTP models. Grain, fact table types and SCD types appear 0 times. Lakehouse table formats appear 0 times.
- **Rank: medium.** Many products have the need, but the analytics model is a derived copy that can be rebuilt (D4 cost line: "keep it as a derived layer").
- **Action.** A new guidance file `guidance/analytics.md` and a later skill `schema-design-analytics`, or no skill if the operator does not want analytics scope. Content: 4-step dimensional design, grain, fact table types, SCD types 0 to 7 [B27]; lakehouse and open table formats [B28]; schema and partition evolution by field id [B29].
- **First sources.** [B27] Kimball Group, dimensional modeling techniques. [B28] Armbrust et al., Lakehouse. [B29] Apache Iceberg, evolution. Toolset: `relational-design.md` [S8][S9] (Data Vault and dimensional marts). Only 3 opened; the worker adds Linstedt (Data Vault 2.0) and a column-store vendor guide.

### G8. Time-series stores

- **Need.** Metrics, telemetry, IoT and game analytics events arrive as time-stamped points at high write rates.
- **Evidence from the toolset.** `guidance/nosql.md` D34 offers the bucket pattern or a wide-column key of id then time. TimescaleDB and InfluxDB appear 0 times. No statement covers series cardinality, retention by chunk or downsampling.
- **Rank: medium.** The need is common, and a high-cardinality tag design is expensive to fix after data accumulates [B31].
- **Action.** A new section "Time series" in `guidance/nosql.md`, and 1 fit statement in `guidance/relational.md` for a time-partitioned PostgreSQL table [B32].
- **First sources.** [B31] InfluxDB schema design. [B32] TimescaleDB hypertables. Toolset: `guidance/nosql.md` D13, D29, D34. Only 2 opened; the worker adds a Cassandra time-bucket source and a retention source.

### G9. Vector stores and embeddings

- **Need.** Applications with semantic search or retrieval for language models store embeddings next to the source rows.
- **Evidence from the toolset.** "vector" and "embedding" appear 0 times in the guidance with this meaning (1 hit in `guidance/nosql.md` is unrelated).
- **Rank: medium.** The need grows fast. The model choices (dimension count, index type, tenant isolation of an approximate index, re-embedding when the model changes) are expensive to change, because a new embedding model means a full rebuild.
- **Action.** A new reference file `skills/schema-design-relational/references/vectors.md` (pgvector), with a fit statement for a separate vector store.
- **First sources.** [B30] pgvector: types, HNSW against IVFFlat, filtering and tenant caveats. Only 1 opened; the worker adds 2 vendor guides and 1 paper on approximate nearest neighbor indexes.

### G10. Full-text search indexes

- **Need.** Most products with user content need text search, often in a separate search engine fed from the system of record.
- **Evidence from the toolset.** `guidance/nosql.md` D1 names OpenSearch as an analytics copy. No statement covers explicit mappings, mapping explosion or reindexing on a field change.
- **Rank: medium.** Common, and a search index is derived data, so a wrong mapping costs a reindex, not data loss [B33].
- **Action.** Part of G1: the multi-store guidance treats a search index as a derived store, with 1 section on mappings.
- **First sources.** [B33] Elasticsearch mapping. [B6] Kleppmann, derived indexes. Only 2 opened.

### G11. Offline-first sync and CRDTs

- **Need.** Collaborative and mobile apps edit data offline on several devices and merge later.
- **Evidence from the toolset.** CRDT and offline-first appear 0 times in all toolset files and all skills.
- **Rank: medium.** Fewer projects have it than G4, but a merge model added after launch means a new data model [B18].
- **Action.** A section "Sync between devices" in the G4 reference file `embedded-stores.md`.
- **First sources.** [B18] Kleppmann et al., local-first software. The CRDT paper of Shapiro et al. (SSS 2011) did not open in this run; the worker opens it before citing it.

### G12. Distributed SQL (Spanner, CockroachDB, YugabyteDB)

- **Need.** Teams that need SQL and global scale choose a distributed SQL engine.
- **Evidence from the toolset.** These products appear 0 times. `guidance/relational.md` OC4 and D9 favor UUIDv7 for index locality. On Spanner and CockroachDB, a sequential key sends all writes to 1 range, and the vendors advise random keys or hash-sharded indexes [B17][B37]. The guidance gives no condition for this case.
- **Rank: medium.** Few projects use these engines, but the key choice is the most expensive change in every paradigm (README.md P4, P5).
- **Action.** A new decision statement in `guidance/relational.md` TH2 with the condition "distributed SQL engine", and 1 line in OC4.
- **First sources.** [B17] Spanner gaming best practices (UUIDv4, hotspots). [B37] CockroachDB hash-sharded indexes. Only 2 opened.

### G13. Ledgers for money and in-game currency

- **Need.** Payments, wallets, marketplaces and game economies need balances that cannot drift: double-entry transfers that are never edited.
- **Evidence from the toolset.** Ledger and double-entry appear 0 times in the guidance. `skills/godot-economy-system/` keeps a client-side ledger, not a stored one.
- **Rank: medium.** Fewer projects than G3, but a balance stored as 1 mutable number is expensive to repair after a dispute.
- **Action.** A section "Ledgers" in the G3 reference file `game-player-data.md`, and 1 statement in `guidance/relational.md` TH7 (time as data).
- **First sources.** [B41] TigerBeetle data modeling. [B14] DynamoDB conditional currency updates. [B17] Spanner atomic trades. Only 3 opened.

### G14. Test, review and reverse engineering of a model

- **Need.** Before launch a team tests the model with data of production size. A team that inherits a system reviews an existing schema, often reconstructed from a live database.
- **Evidence from the toolset.** `guidance/graph.md` D4 covers a production-sized test dataset. The relational and NoSQL guidance have no such statement. The 3 skills list "a review of a model" as a trigger and read the current schema in Step 2, but give no review checklist and no method to recover a schema from a live database. `guidance/nosql.md` OC8 covers schema inference for NoSQL stores only.
- **Rank: medium.** Many projects need it. Spanner warns that synthetic load tests can miss hotspots [B17], so the method matters.
- **Action.** A new reference file `references/review-and-test.md` in each of the 3 skills.
- **First sources.** [B17] Spanner: test at 2 times production load, synthetic tests miss hotspots. [B22] Room migration tests from exported schemas. Toolset: `guidance/graph.md` D4; `nosql-design.md` [S12] (schema inference). No source found for a live-database reverse-engineering method: the Atlas inspect page returned no content.

### G15. Weak points inside the 3 guidance files

- **Need.** The skills copy each `(inference)` mark and each open choice. Engineers act on them.
- **Evidence from the toolset.**
  - `(inference)` counts: 22 in `guidance/relational.md`, 35 in `guidance/nosql.md`, 30 in `guidance/graph.md`.
  - Inference on important choices: NoSQL tenant layout (D16: tenant attribute and table per tenant, lines 289 to 292, all inference; README.md G4); relational F4 and F6 alternatives; graph F4 (time on intermediate nodes); graph D52 option B; relational MySQL row security (line 774).
  - "No source found": graph expand-contract for a property or relation rename (graph.md lines 147 and 150; README.md G1); reverse refactor from node to property (graph.md line 56); measured cost of defensive code and missing foreign keys (relational-evolution.md lines 117 and 135; README.md G3).
  - Disputes with no condition: README.md X2 (how often schemas change) states that the studies measure different units and gives no rule.
  - Products not covered: SQL Server, Oracle, SQLite, Spanner, CockroachDB (relational); Cosmos DB, Couchbase, ScyllaDB (NoSQL, 0 hits); Neptune, Memgraph, TigerGraph (graph.md lines 229 to 230; README.md G2).
- **Rank: medium.** Each item is narrow, but the tenant inference sits on a key choice, which README.md P5 names as expensive.
- **Action.** 1 follow-up research ticket per paradigm that targets these items, then a revision of each guidance file. Highest first: NoSQL per-tenant layout, then graph rename procedure, then product coverage.
- **First sources.** [B11] DynamoDB `LeadingKeys` (tenant isolation by partition key). Toolset: README.md G1 to G6, E4. The worker searches vendor guides for Cosmos DB partitioning and Neptune modeling.

### G16. Event sourcing and CQRS as a design choice

- **Need.** Some domains need the full history of changes as the source of truth.
- **Evidence from the toolset.** `guidance/nosql.md` D6, D54 to D56, OC6 and OC7 cover event logs and their evolution. `guidance/relational.md` F6 has an inferred relational option. No file says when not to use the pattern.
- **Rank: low.** Coverage exists, and Fowler reports that most CQRS attempts go poorly, so few projects should start there [B36].
- **Action.** 1 warning line in `guidance/nosql.md` D6 with the CQRS caution [B36].
- **First sources.** [B36] Fowler, CQRS.

### G17. ORM and query-builder effects on the schema

- **Need.** Most application code reaches the schema through an ORM, which shapes table design and query patterns [B42].
- **Evidence from the toolset.** `guidance/relational.md` D25 (ORM schema cache), D53 (ORM loads every column). No statement covers inheritance mapping or N+1 query shapes.
- **Rank: low.** The guidance covers the 2 effects that break migrations. The rest is framework-specific.
- **Action.** No action now. Revisit if `database-dojo` records show ORM-caused rework.
- **First sources.** [B42] Fowler, ORM hate.

### G18. Coupling between an API contract and the stored schema

- **Need.** A REST, GraphQL or protobuf contract that mirrors the tables makes every schema change a contract change.
- **Evidence from the toolset.** `skills/api-contracts/` covers contract evolution. The schema skills do not mention the contract. GraphQL appears 3 times in `guidance/nosql.md`, all about DynamoDB table choice.
- **Rank: low.** `api-contracts` covers the contract side, and GraphQL practice avoids versioned breaking changes [B43].
- **Action.** 1 line in each schema skill `SKILL.md` that names `api-contracts` for the contract side. Add `api-contracts` to the Step 6 change test.
- **First sources.** [B43] GraphQL schema design. [B4][B5] Helland.

### G19. Backup and restore as a model input

- **Need.** The restore unit (cluster, database, tenant) depends on the layout.
- **Evidence from the toolset.** `guidance/nosql.md` D26 and D70 name shared backups as a cost. `skills/data-migrations/` requires a tested backup before a destructive step. No statement sets a restore objective per tenant.
- **Rank: low.** Partly covered, and restore tooling is an operations concern.
- **Action.** 1 interview question in each `questions.md`: "Which unit must you restore alone?"
- **First sources.** [B39] PostgreSQL continuous archiving and point-in-time recovery. [B17] Spanner: per-tenant databases simplify backup and restore.

### G20. Capacity estimates

- **Need.** The model depends on row counts, item sizes and request rates.
- **Evidence from the toolset.** `guidance/relational.md` Q4 and `guidance/nosql.md` D61 ask for volume and traffic. No method turns answers into storage and throughput numbers.
- **Rank: low.** The questions exist. A rough estimate is enough for a model choice.
- **Action.** No action. The questions already ask for the numbers.
- **First sources.** [B17] Spanner sizing: 65% CPU target, buffer for launch. No other source searched.

### G21. Observability of schema drift and data quality

- **Need.** Stored data drifts from the declared or implied schema over time.
- **Evidence from the toolset.** `guidance/graph.md` D36 and D37 (schema discovery) and `guidance/nosql.md` TH9 cover inference of real shapes. "Data quality" appears 0 times.
- **Rank: low.** Partly covered by schema inference and staged enforcement (README.md P6).
- **Action.** No action now.
- **First sources.** No source found in this run.

### G22. Object storage layouts

- **Need.** Large binary assets, exports and data lake files live in object storage, with a key layout that affects request rates.
- **Evidence from the toolset.** S3 appears only as an analytics target (`guidance/nosql.md` D1). Key prefix layout appears 0 times.
- **Rank: low.** S3 now scales per prefix automatically [B40]. The layout rarely limits a design.
- **Action.** No action.
- **First sources.** [B40] Amazon S3 performance guidance.

### G23. Replay data formats

- **Need.** Games with replays store input logs or state snapshots, which must load in later builds.
- **Evidence from the toolset.** `godot-multiplayer-sync` covers rollback determinism. No skill covers a versioned replay file.
- **Rank: low.** Few games keep replays across versions. Most discard them on a version change.
- **Action.** No action now. The save version method of `godot-feature-seams-and-saves` applies.
- **First sources.** No source found in this run.

### G24. Mod data

- **Need.** Moddable games load content defined by third parties, which must survive game updates.
- **Evidence from the toolset.** No skill covers a mod data contract.
- **Rank: low.** Few games, and the need is a content contract, not a database schema.
- **Action.** No action.
- **First sources.** No source found in this run.

### G25. Game data skills are not reachable from the toolset

- **Need.** A game task that reshapes a save or a data table needs the game skills, and the `database-dojo` entry point is where the orchestrator sends data model work (ticket 18 step 10 includes "a save format").
- **Evidence from the toolset.** Ticket 18 gives `database-dojo` `available_skills: [data-migrations, system-design, api-contracts]`. No save, resource or data table skill is listed, and the 3 schema skills name none.
- **Rank: medium.** Cheap to fix, and without it a game save task gets a database interview that does not fit.
- **Action.** A change to the `database-dojo` teammate: add `godot-save-load`, `godot-feature-seams-and-saves`, `ue-serialization-savegames` and `ue-data-assets-tables` to `available_skills`, and 1 body line that routes save formats and designer data to them. Check the list against `horch teammates --check` limits.
- **First sources.** Repo skills named above. No outside source needed.

## Recommended next work

1. **Multi-store guidance (G1, G10).** Output: `docs/research/schema-design/guidance/multi-store.md`. Inputs: [B1] to [B6], [B33], [B36]; README.md decision table; the 3 fit sections. Size: large.
2. **Multi-store skill (G1).** Output: `skills/schema-design-multi-store/` and a `database-dojo` change. Inputs: item 1. Size: medium.
3. **Privacy and access control (G2).** Output: `docs/research/schema-design/guidance/privacy-and-access.md`, then `references/privacy-and-access.md` in the 3 skills. Inputs: [B7] to [B11], [B17]; `guidance/nosql.md` D56; `guidance/relational.md` D40, D48. Size: large.
4. **Game player data (G3, G13).** Output: `references/game-player-data.md` in `skills/schema-design-nosql/` and `skills/schema-design-relational/`, and 1 `database-dojo` body line. Inputs: [B13] to [B17], [B41]. Size: medium.
5. **Embedded stores and sync (G4, G11).** Output: `skills/schema-design-relational/references/embedded-stores.md`, 1 fit statement in `guidance/relational.md`. Inputs: [B18] to [B22]; `skills/data-migrations/SKILL.md`. Size: medium.
6. **Conceptual model step (G5).** Output: `references/conceptual-model.md` in the 3 skills and Step 1b in each `SKILL.md`. Inputs: [B4], [B5], [B23] to [B26]. Size: medium.
7. **Route game data skills from the dojo (G25).** Output: `teammates/database-dojo.md`. Inputs: the 4 game skills, ticket 18. Size: small.
8. **NoSQL tenant layout research (G15).** Output: a revision of `guidance/nosql.md` TH2 tenant statements with sources. Inputs: [B11]; README.md G4; vendor guides for DynamoDB, Cosmos DB and MongoDB. Size: medium.
9. **Index design (G6).** Output: `skills/schema-design-relational/references/indexes.md` and a NoSQL index section. Inputs: [B34], [B35], [B17], [B37]. Size: medium.
10. **Review and test of a model (G14).** Output: `references/review-and-test.md` in the 3 skills. Inputs: [B17], [B22]; `guidance/graph.md` D4. Size: medium.
11. **Distributed SQL keys (G12).** Output: 1 statement in `guidance/relational.md` TH2 and 1 line in OC4. Inputs: [B17], [B37]. Size: small.
12. **Analytics guidance (G7).** Output: `docs/research/schema-design/guidance/analytics.md`. Inputs: [B27] to [B29]; `relational-design.md` [S8][S9]. Size: large.
13. **Time series and vectors (G8, G9).** Output: a "Time series" section in `guidance/nosql.md` and `skills/schema-design-relational/references/vectors.md`. Inputs: [B30] to [B32]. Size: medium.
14. **Small guidance fixes (G15 graph and products, G16, G18, G19).** Output: edits to the 3 guidance files and the 3 `questions.md` files. Inputs: [B36], [B39], [B43]; graph.md lines 147, 229 to 230. Size: small.

## Not gaps

| Candidate | Reason |
|---|---|
| Save-file formats and their versions | `godot-save-load` (version-migration reference), `godot-feature-seams-and-saves` (save-version migration tested with a real old save) and `ue-serialization-savegames` (`FCustomVersion`) cover it. The open part is routing, which is G25. |
| Content pipelines (data tables, resources) | `ue-data-assets-tables`, `godot-resource-pattern` and `godot-balance-model-data` cover designer-authored data. Routing is G25. |
| Player inventory and economy data on the client | `godot-inventory-system` (serialization reference) and `godot-economy-system` (integer currencies, transaction ledger) cover it. The server side is G3. |
| Leaderboards as a separate candidate | Merged into G3, because the leaderboard shares the player key and the backend. |
| Entity-component-system data layout | ECS layout is in-memory chunk storage, not a persisted schema [B44]. `ue-mass-entity` covers Unreal Mass. A save of ECS state goes through the save skills. |
| Live-service player data migrations as a separate candidate | Merged into G3; the migration method itself is in `data-migrations` and the NoSQL guidance (TH5 to TH7). |
| Local stores on a console or a phone as a separate candidate | Merged into G4. |
| Caches | `guidance/nosql.md` D7 covers key-value with expiry, and G1 treats a cache as derived data [B6]. |
| Change data capture as a separate candidate | Merged into G1; the relational side is covered by OC10 (triggers or binlog capture). |
| Encryption per row or tenant as a separate candidate | Merged into G2. |
| Audit | `guidance/relational.md` TH7 and D34 to D40 (temporal tables, history), `guidance/nosql.md` D6 and D54 (event logs) cover audit history. |
| Data Vault for analytics as a separate candidate | Merged into G7; `guidance/relational.md` OC6 already compares Data Vault and Anchor Modeling. |
| DuckDB as an embedded store | DuckDB is an analytical engine. It falls under G7 when used for analytics and needs no model guidance of its own. |

## Bibliography

| Id | Citation | URL or DOI | Status |
|---|---|---|---|
| B1 | M. Fowler, "PolyglotPersistence", martinfowler.com bliki, 16 Nov 2011 | https://martinfowler.com/bliki/PolyglotPersistence.html | opened |
| B2 | C. Richardson, "Pattern: Transactional outbox", microservices.io | https://microservices.io/patterns/data/transactional-outbox.html | opened |
| B3 | Debezium project, "Outbox Event Router", Debezium reference documentation (stable) | https://debezium.io/documentation/reference/stable/transformations/outbox-event-router.html | opened |
| B4 | P. Helland, "Data on the Outside versus Data on the Inside", CIDR 2005, Asilomar, keynote paper | https://www.cidrdb.org/cidr2005/papers/P12.pdf | abstract only (PDF not downloaded; read through B5) |
| B5 | A. Colyer, "Data on the outside versus data on the inside", The Morning Paper (summary of B4) | https://blog.acolyer.org/?p=2828 | opened |
| B6 | M. Kleppmann, "Turning the database inside-out with Apache Samza", 4 Mar 2015 (Strange Loop 2014 talk) | https://martin.kleppmann.com/2015/03/04/turning-the-database-inside-out.html | opened |
| B7 | S. Shastri, V. Banakar, M. Wasserman, A. Kumar, V. Chidambaram, "Understanding and Benchmarking the Impact of GDPR on Database Systems", PVLDB 13(7):1064–1077, 2020 | https://doi.org/10.14778/3384345.3384354 ; https://arxiv.org/abs/1910.00728 | abstract only |
| B8 | Regulation (EU) 2016/679 (GDPR), Art. 17 "Right to erasure", as published on gdpr-info.eu | https://gdpr-info.eu/art-17-gdpr/ | opened |
| B9 | Regulation (EU) 2016/679 (GDPR), Art. 25 "Data protection by design and by default", as published on gdpr-info.eu | https://gdpr-info.eu/art-25-gdpr/ | opened |
| B10 | M. Verraes, "Eventsourcing Patterns: Crypto-Shredding", 13 May 2019 | https://verraes.net/2019/05/eventsourcing-patterns-throw-away-the-key/ | opened |
| B11 | Amazon Web Services, "Using IAM policy conditions for fine-grained access control", Amazon DynamoDB Developer Guide | https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/specifying-conditions.html | opened |
| B13 | Heroic Labs, "Collections", Nakama storage engine documentation | https://heroiclabs.com/docs/nakama/concepts/storage/collections/ | opened (first 100,000 of 104,829 characters) |
| B14 | Amazon Web Services, "Gaming profile schema design in DynamoDB", Amazon DynamoDB Developer Guide | https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/data-modeling-schema-gaming-profile.html | opened |
| B15 | Microsoft, "Player Data - PlayFab", Microsoft Learn (archived page; current docs on docs.xbox.com) | https://learn.microsoft.com/en-us/gaming/playfab/player-progression/player-data/ | opened |
| B16 | Redis Ltd., "Redis sorted sets", Redis documentation | https://redis.io/docs/latest/develop/data-types/sorted-sets/ | opened |
| B17 | Google Cloud, "Best practices for using Spanner as a gaming database", Spanner documentation | https://docs.cloud.google.com/spanner/docs/best-practices-gaming-database | opened |
| B18 | M. Kleppmann, A. Wiggins, P. van Hardenberg, M. McGranaghan, "Local-first software: You own your data, in spite of the cloud", Onward! 2019 (Ink & Switch web version) | https://www.inkandswitch.com/essay/local-first/ | opened |
| B19 | SQLite project, "Appropriate Uses For SQLite" | https://www.sqlite.org/whentouse.html | opened |
| B20 | SQLite project, "SQLite As An Application File Format" | https://www.sqlite.org/appfileformat.html | opened |
| B21 | SQLite project, "Pragma statements: user_version" | https://www.sqlite.org/pragma.html#pragma_user_version | opened |
| B22 | Google, "Migrate your Room database", Android Developers | https://developer.android.com/training/data-storage/room/migrating-db-versions | opened |
| B23 | M. Fowler, "DDD_Aggregate", martinfowler.com bliki, 23 Apr 2013 | https://martinfowler.com/bliki/DDD_Aggregate.html | opened |
| B24 | M. Fowler, "BoundedContext", martinfowler.com bliki, 15 Jan 2014 | https://martinfowler.com/bliki/BoundedContext.html | opened |
| B25 | E. Evans, "Domain-Driven Design Reference: Definitions and Pattern Summaries", Domain Language, 2015 | https://www.domainlanguage.com/ddd/reference/ | abstract only (landing page; PDF not downloaded) |
| B26 | A. Brandolini, "Introducing EventStorming", Leanpub (in progress) | https://leanpub.com/introducing_eventstorming | abstract only (book page and contents) |
| B27 | Kimball Group, "Dimensional Modeling Techniques" | https://www.kimballgroup.com/data-warehouse-business-intelligence-resources/kimball-techniques/dimensional-modeling-techniques/ | opened |
| B28 | M. Armbrust, A. Ghodsi, R. Xin, M. Zaharia, "Lakehouse: A New Generation of Open Platforms that Unify Data Warehousing and Advanced Analytics", CIDR 2021 | https://vldb.org/cidrdb/2021/lakehouse-a-new-generation-of-open-platforms-that-unify-data-warehousing-and-advanced-analytics.html | abstract only |
| B29 | Apache Software Foundation, "Evolution", Apache Iceberg documentation | https://iceberg.apache.org/docs/latest/evolution/ | opened |
| B30 | pgvector project, "pgvector" README | https://github.com/pgvector/pgvector | opened |
| B31 | InfluxData, "InfluxDB schema design", InfluxDB v2 documentation | https://docs.influxdata.com/influxdb/v2/write-data/best-practices/schema-design/ | opened |
| B32 | Tiger Data (Timescale), "Hypertables", TimescaleDB documentation | https://www.tigerdata.com/docs/use-timescale/latest/hypertables | opened |
| B33 | Elastic, "Mapping", Elasticsearch reference | https://www.elastic.co/guide/en/elasticsearch/reference/current/mapping.html | opened |
| B34 | M. Winand, "Use The Index, Luke: A Guide to Database Performance for Developers" (web edition of *SQL Performance Explained*) | https://use-the-index-luke.com/ | opened (contents page) |
| B35 | PostgreSQL Global Development Group, "Multicolumn Indexes", PostgreSQL documentation (current) | https://www.postgresql.org/docs/current/indexes-multicolumn.html | opened |
| B36 | M. Fowler, "CQRS", martinfowler.com bliki, 14 Jul 2011 | https://martinfowler.com/bliki/CQRS.html | opened |
| B37 | Cockroach Labs, "Hash-sharded Indexes", CockroachDB documentation (stable) | https://docs.cockroachlabs.com/docs/stable/hash-sharded-indexes | opened |
| B39 | PostgreSQL Global Development Group, "Continuous Archiving and Point-in-Time Recovery (PITR)", PostgreSQL documentation (current) | https://www.postgresql.org/docs/current/continuous-archiving.html | opened |
| B40 | Amazon Web Services, "Best practices design patterns: optimizing Amazon S3 performance", Amazon S3 User Guide | https://docs.aws.amazon.com/AmazonS3/latest/userguide/optimizing-performance.html | opened |
| B41 | TigerBeetle, "Data Modeling", TigerBeetle documentation | https://docs.tigerbeetle.com/coding/data-modeling/ | opened |
| B42 | M. Fowler, "OrmHate", martinfowler.com bliki, 8 May 2012 | https://martinfowler.com/bliki/OrmHate.html | opened |
| B43 | GraphQL Foundation, "Schema Design", graphql.org | https://graphql.org/learn/schema-design/ | opened |
| B44 | Unity Technologies, "Archetypes concepts", Entities package 1.3 manual | https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/concepts-archetypes.html | opened |

B12 and B38 are not used: the AWS row-level security blog body did not load, and the CRDT paper page did not open.
