# Themes

Notation: `[LPG]`, `[RDF]` or `[both]` names the graph variant. `[G-S<n>]`, `[N-S<n>]`, `[R-S<n>]` and `[SYN]` are sources in `sources.md`. "PDF" adds the section and page the guidance was read from. `(inference)` marks a statement that no source states.

## TH1. Model from the questions

- **Idea.** Write the questions first. Nouns become nodes, verbs become relationships, and a value that queries filter or group on becomes a node or a relationship. Test each candidate model with the real queries.
- **Benefit.** Traversals touch only the data the question needs. A refactor is a set of Cypher or SPARQL updates.
- **Without it.** Range filters and value filters scan properties. The problem stays hidden on small test data and grows with the data. Source: [G-S22][G-S23][G-S24].

## TH2. Specific relationship types and controlled density

- **Idea.** Name each relationship type for 1 meaning (`ACTED_IN`, not `CONNECTED_TO`). Fan out a node that gains 1 edge per event.
- **Benefit.** The engine follows only the relevant edges. Neo4j calls relationship design one of the most critical factors in graph performance.
- **Without it.** Each traversal reads and filters unrelated edges, and dense hub nodes slow every query that passes through them. Source: [G-S21][G-S23].

## TH3. Facts about relations get their own structure

- **Idea.** When a relation needs its own data, context or more than 2 participants, promote it to a node (LPG) or use reification, named graphs or RDF-star (RDF).
- **Benefit.** Time, provenance and confidence can be added later without a change to the neighbours.
- **Without it.** The model cannot hold the extra participant, repeated values spread over many edges, and queries read unasserted statements as facts. Source: [G-S21][G-S5][G-S19].

## TH4. Stable identity with explicit key modes

- **Idea.** Give each referenced entity a key, and state its mode: EXCLUSIVE, MANDATORY, SINGLETON, or all 3 (IDENTIFIER). In RDF, mint global IRIs and link them to external ones.
- **Benefit.** Imports and merges can decide which nodes are the same, and a split keeps a join condition.
- **Without it.** Entity resolution merges 2 customers into 1, or keeps 2 nodes for 1 real customer. Orders without a customer enter the graph. Source: [G-S2] PDF §1 p. 2424; [G-S5] PDF §3.2.1 p. 17.

## TH5. Type hierarchies through labels

- **Idea.** Put shared properties, keys and edges on a parent label, and let subtypes imply it (`(:University => :Organization)`).
- **Benefit.** A new subtype joins the parent queries with no change, and a removed subtype leaves the parent queries intact.
- **Without it.** Each new kind needs its own copies of edges, keys and queries. A multi-label hierarchy without a schema cannot check that each subtype carries the right labels. Source: [G-S29]; [G-S1] PDF §5.2 p. 198:19.

## TH6. Graduated schema strictness

- **Idea.** Choose strictness per part: closed or OPEN element types, STRICT or LOOSE graph types, descriptive (follows the data) or prescriptive (constrains the data). New parts start loose and mature parts lock.
- **Benefit.** New features ship without a schema change, and the core keeps its guarantees.
- **Without it.** A fully open graph collects typos, drift and invalid records in parts where errors cost money. A fully closed graph blocks each new property until a schema change ships. Source: [G-S1] PDF §4.1 p. 198:9–11; [G-S6] PDF §1 p. 2–3.

## TH7. Shared meaning and validation are separate layers (RDF)

- **Idea.** RDFS and OWL define meaning and drive inference under the open-world assumption. SHACL or ShEx shapes validate the parts that applications need complete. Version the vocabulary with version IRIs.
- **Benefit.** New terms do not break old data, and applications still get guarantees where they need them.
- **Without it.** A missing fact reads as "false", inference changes which nodes a shape targets, and importers of a vocabulary break without warning. Source: [G-S5] PDF §3.1 p. 12–15; [G-S9][G-S11].

## TH8. Each change is a planned rewrite

- **Idea.** Classify each change as expansive (add, merge) or restrictive (delete, clone). Compute its effect on the data before it runs, choose an answer for each resolution point, and order the steps.
- **Benefit.** Additions are safe by construction, and deletions, splits and merges have a reviewed result.
- **Without it.** A tool default deletes subtypes with their parent, a merge retypes nodes the change did not touch, and a split duplicates every instance into both new types. Source: [G-S6] PDF §5.2 p. 12–13; [G-S13] PDF §3 p. 10; [G-S7] PDF §4.1 p. 4.

## TH9. Tenant selectors from the first release

- **Idea.** Pick the tenant model (silo, pool, hybrid) and, in a pool, 1 tenant selector on every element: a property, a label or a named graph.
- **Benefit.** 1 tenant can be exported, moved to its own cluster, or deleted with 1 selector.
- **Without it.** Queries leak data across tenants, and a tenant deletion becomes a graph search. Source: [G-S28].

## TH10. Mappings that preserve information when a graph meets relational data

- **Idea.** When the graph sits beside or replaces a relational system, choose a mapping by what it preserves: information, semantics and queries.
- **Benefit.** The relational source can be retired, and the graph answers the same questions.
- **Without it.** Join tables and aggregations change the graph shape, and analytics such as density give different results than the source data. Source: [G-S15]; [G-S17] PDF §1 p. 2–3.
