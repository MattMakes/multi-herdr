# Open choices

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

**OC1. DynamoDB: 1 table or 1 table per entity.**
- Side A: 1 table per service, because item collections give 1-request reads and overloaded indexes serve many patterns. [ND-S17][ND-S19]
- Side B: multi-table is "good and sufficient" when entities are not read together, and fits young products and GraphQL. [ND-S18][ND-S20]
- Condition: high access correlation and stable patterns favor A. Low correlation, a young product, or per-entity backups favor B.

**OC2. Hashed or readable row keys.**
- Side A: salt, hash or reverse keys to spread writes. [ND-S28]
- Side B: keep keys readable, because hashing removes sort order and makes Key Visualizer harder to use. [ND-S27]
- Condition: few distinct leading values with heavy sequential writes favor A. Range reads and a high-cardinality leading value favor B.

**OC3. How much to copy.**
- Side A: copy data per query, because a copy beats a join. [ND-S2][ND-S26]
- Side B: the right level depends on update weight. The advisor beat an expert on reads but lost at 100 times the write weight. [ND-S3] p10; [ND-S23]
- Condition: read-heavy work on stable values favors A. Write-heavy work or often-changed values favor B.

**OC4. Eager or lazy migration.**
- Side A: lazy is cheaper, because only data that is read gets migrated. MongoDB lists "migrate on access" and "no migration" as valid options. [ND-S9]; [NE-S19]
- Side B: eager gives 1 shape, simple code and simple validators. Lazy migration is "little understood" and risky on production data. [NE-S1] p2; [ND-S8]
- Condition: skewed access, large data and per-request billing favor A. Small data, even access, strict latency or queries over all records favor B. Hybrid strategies sit between, and no single strategy wins on every metric. [NE-S3] p7

**OC5. Required fields.**
- Side A: do not add required fields in Protobuf. [NE-S17]
- Side B: Confluent allows a new required field under FORWARD. [NE-S18]
- Condition: old readers only favor B. Old writers or old stored data favor A.

**OC6. Immutable or editable event store.**
- Side A: keep the log immutable with upcasting and copy-and-transform. [NE-S12][NE-S23]
- Side B: rewrite events in place for fixes and for privacy law. 8 of 19 systems allowed changed events. [NE-S12] p7
- Condition: audit or legal proof favors A. Ad hoc fixes with no audit need favor B. Privacy law favors a separate personal-data store over either (D56).

**OC7. First technique in an event-sourced system.**
- Side A: start with versioned events and weak schema. [NE-S12] p15
- Side B: in practice, upcasting is among the most used techniques (12 of 25 engineers) and versioned events the least used (2 of 25). Axon treats upcasting as the standard path. [NE-S12][NE-S23]
- Condition: a small team that wants the simplest start favors A. A framework with upcaster support, or domain code that is kept free of version branches, favors B.

**OC8. Explicit version or inferred schema.**
- Side A: store an explicit version in each record. [NE-S1][NE-S19]
- Side B: reconstruct versions from the data with inference tools. [NE-S6][NE-S9]
- Condition: a new store favors A. An existing store with no recorded version needs B first, then A.

**OC9. Column family count.**
- Side A: Bigtable supports about 100 families per table. [ND-S27]
- Side B: HBase degrades above 2 or 3 families. [ND-S28]
- Condition: the store decides. Port a Bigtable design to HBase with few families.

**OC10. Tolerance or enforcement.**
- Side A: tolerant readers accept what they can and ignore the rest. [NE-S21]
- Side B: a registry and a data contract reject non-conforming schemas at write time. [NE-S18][NE-S24]
- Condition: consumers owned by other teams favor A at the consumer. Shared, long-retained data favors B at the producer. Most systems combine both.
