# Design for today and design for tomorrow

Notation: `[LPG]`, `[RDF]` or `[both]` names the graph variant. `[G-S<n>]`, `[N-S<n>]`, `[R-S<n>]` and `[SYN]` are sources in `sources.md`. "PDF" adds the section and page the guidance was read from. `(inference)` marks a statement that no source states.

## Design for today

These statements check correctness, performance and scale at the current size.

**DT1. [LPG]** If the first release has entities that other systems reference, then consider (A) key constraints on them now, even if the graph type stays LOOSE or OPEN. Or consider (B) adding keys later.
- A benefit: duplicates are blocked from the first import, and keys apply in loose graph types too.
- A cost: imports with missing or shared values fail until the source is cleaned.
- B benefit: a faster first import.
- B cost: duplicates enter, and adding the key later fails until they are merged.
- Source: [G-S1] PDF §4.4 p. 198:17; [G-S2] PDF §1 p. 2424; [G-S26]. See D18–D21.

**DT2. [both]** If the same pattern queries move between Cypher and SPARQL, or 1 pattern has 2 variables of the same kind, then consider (A) explicit inequality filters between those variables. Or consider (B) tests that compare result counts on both engines.
- A benefit: results do not depend on the engine's matching semantics.
- A cost: longer queries.
- B benefit: finds differences without changing queries.
- B cost: only finds differences that the test data contains.
- SPARQL uses homomorphism semantics, where 2 variables can map to 1 node; Cypher uses isomorphism semantics on edges.
- Source: [G-S5] PDF §2.2.1 p. 9.

**DT3. [both]** If a query uses a path of open length over data with cycles (`bus*`), then consider (A) a bound on the depth, or shortest-path semantics. Or consider (B) the engine's default path semantics.
- A benefit: the cost of the query stays known as the graph grows.
- A cost: paths longer than the bound are missed.
- B benefit: no change.
- B cost: engines differ: Cypher returns paths without repeated edges, and SPARQL returns the pairs of connected nodes, not the paths.
- Source: [G-S5] PDF §2.2.3 p. 11.

**DT4. [both]** If a query joins several patterns and reports counts, then consider (A) set semantics (`DISTINCT`) where each answer counts once. Or consider (B) bag semantics where multiplicity has meaning.
- A benefit: counts match the number of distinct answers.
- A cost: a deduplication step.
- B benefit: no extra step.
- B cost: the same answer can appear several times, as in Hogan et al.'s example where a pair appears twice in reverse order.
- Source: [G-S5] PDF §2.2.2 p. 10.

**DT5. [LPG]** If the first data load comes from a relational source with nullable foreign keys, then consider (A) a participation constraint or a pre-load check that rejects orphan records. Or consider (B) loading as is and cleaning later.
- A benefit: no orphan nodes reach analytics or recommendations.
- A cost: rejected rows are fixed in the source first.
- B benefit: the load completes.
- B cost: orphan orders skew analytics and recommendations, and cleaning them later costs more.
- Source: [G-S2] PDF §1 Example 1.2 p. 2424. See D25.

**DT6. [LPG]** If a node type will hold a large share of all relationships (a popular product, a common tag), then consider (A) measuring the degree of the largest nodes on production-sized data before launch. Or consider (B) watching degree in production.
- A benefit: dense nodes are fanned out (D8) before queries depend on them.
- A cost: a load test with realistic degree distribution.
- B benefit: no test effort.
- B cost: the refactor happens on live data.
- Source: [G-S21][G-S22]; the measurement step is (inference).

## Design for tomorrow

These statements cover how to add, change and remove fields, entities and relations, and how to keep each choice reversible.

**DF1. [both]** If a property is added, then consider (A) an optional property (or an OPEN type), a batched backfill, then MANDATORY when all data has it. Or consider (B) MANDATORY at once.
- A benefit: old data and old writers keep working during the backfill.
- A cost: 3 steps.
- B benefit: 1 step.
- B cost: on a populated Neo4j database the change fails on the first node without the value.
- RDF: add the property shape at `sh:Warning`, then raise it to `sh:Violation`.
- Reversible: an optional property can be dropped with no effect on readers that ignore it.
- Source: [G-S1][G-S29][G-S24][G-S2][G-S26][G-S9].

**DF2. [LPG]** If an entity type is added, then consider (A) a key with a mode, a parent label where 1 fits, and an `ADD` of the type. Or consider (B) a new standalone label with no declaration.
- A benefit: an expansive change, so existing data still matches, and parent queries include the new type.
- A cost: schema work before the first write.
- B benefit: no schema work.
- B cost: no key, so duplicates can enter from the first write.
- Reversible: a type with no data and no dependent edges can be dropped.
- Source: [G-S2][G-S29][G-S25][G-S6].

**DF3. [LPG]** If a relation is added, then consider (A) a specific type declared with its endpoint types, or joined to an edge type family. Or consider (B) an intermediate node, if it has its own data or more than 2 ends (D11, D12).
- A benefit: queries on other types are not affected.
- A cost: 1 more type in the graph type.
- B benefit: room for context later.
- B cost: 1 more hop.
- Source: [G-S23][G-S21][G-S29].

**DF4. [both]** If a property or relationship type changes name, type or unit, then consider (A) expand, migrate, contract (D54, D53). Or consider (B) a change in place during a maintenance window.
- A benefit: each phase can roll back by moving readers back.
- A cost: double writes during the change.
- B benefit: 1 step.
- B cost: a roll back is a second migration.
- Source: [G-S24]; [SYN] P1; the roll-back benefit is (inference).

**DF5. [both]** If a property is removed, then consider (A) deprecate (`owl:deprecated`), loosen its constraint or lower its shape to `sh:Warning`, remove reads, then writes, then delete values in batches, then `ALTER` the type with its full new definition. Or consider (B) deleting the values and the declaration in 1 step.
- A benefit: each step can be undone until the values are deleted.
- A cost: several releases.
- B benefit: 1 release.
- B cost: readers fail at once, and the deleted values cannot be restored without a backup.
- Source: [G-S11][G-S9][G-S25].

**DF6. [LPG]** If an entity type is removed, then consider (A) an evolution strategy for its instances, subtypes and incoming edges (D47), a LOOSE graph type or OPEN type during the move, an explicit delete of the instances, then `DROP`. Or consider (B) `DROP` alone.
- A benefit: the data and the schema agree at the end.
- A cost: a planned migration.
- B benefit: 1 command.
- B cost: Neo4j keeps the existing data after a `DROP`, so unenforced nodes stay in the graph.
- Source: [G-S13][G-S1][G-S25].

**DF7. [LPG]** If a relation is removed, then consider (A) confirming no query uses it, deleting edges in batches, dropping the edge type, and deleting intermediate nodes that only served it. Or consider (B) dropping the edge type only.
- A benefit: no orphan intermediate nodes or hidden edges remain.
- A cost: a query audit.
- B benefit: fast.
- B cost: the edges stay, because `DROP` stops enforcement and keeps data.
- Source: [G-S21][G-S25].

**DF8. [LPG]** If an entity type is split or merged, then consider (A) keeping the shared parent label during and after the change (D48, D49). Or consider (B) replacing the labels outright.
- A benefit: queries on the parent work at each step, which keeps the change reversible.
- A cost: 1 more label on each node.
- B benefit: a simpler final label set.
- B cost: each query that named the old label breaks at once.
- Source: [G-S29]; [G-S6] PDF §4 p. 9.

**DF9. [both]** If a change is to stay reversible, then consider (A) recording it as an elementary or composite change in an evolution log, with the strategy chosen at each resolution point. Or consider (B) recording only the final schema.
- A benefit: the log can replay or reverse the sequence, including the effects on subtypes and instances.
- A cost: a log to keep.
- B benefit: less to maintain.
- B cost: a reverse change cannot restore subconcepts that a deletion moved or removed.
- Source: [G-S13] PDF §2.1 p. 4–5, §2.2 p. 8.
