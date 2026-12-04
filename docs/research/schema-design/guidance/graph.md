# Design guidance: graph databases

This file turns `graph.md` (the research report) and its source PDFs into decisions for a new project.
It covers labeled property graphs (LPG: Neo4j, Neptune openCypher and Gremlin, GQL) and RDF triple stores (RDFS, OWL, SHACL, ShEx).

## How to use this file

1. Run the stop checks in "When this database type fits, and when it does not". If 1 of them sends the engineer to another type, stop there.
2. Ask the requirement questions in order. Each answer names decision statements (`D<n>`).
3. Read each named statement. Offer its options with the benefit and the cost of each. Say which option the sources favor, if they do.
4. Use "Design for today" (`DT<n>`) and "Design for tomorrow" (`DF<n>`) to check the model before it ships.
5. Give the team the "Warning signs" list, so it knows when to read a statement again.
6. Each statement has a variant tag: `[LPG]`, `[RDF]` or `[both]`.
7. Citations: `graph.md [S<n>]` is a source in the bibliography of `graph.md`. "PDF" adds the section and page that the guidance was read from. `(inference)` marks a statement that no source states.

## When this database type fits, and when it does not

- **F1.** If most requests read or write 1 cluster of data at a time (an order with its lines), and seldom follow links out of it, then consider a document store. Or consider a relational schema. A graph adds a hop for each property that could stay inside the aggregate. Source: README.md decision table; nosql-design.md [S15][S23].
- **F2.** If the main queries slice the same data in many ways with aggregates (reports, ad hoc analytics), then consider a relational schema. Or consider a graph only for the part with traversals of variable depth. Source: README.md decision table; relational-design.md [S3][S4].
- **F3.** If the queries are few, known and stable, and need low latency at very high volume, then consider a wide-column store with 1 table per query. Or consider DynamoDB single-table design. Source: README.md decision table; nosql-design.md [S2][S20].
- **F4.** If facts need answers "as of time t" with full audit history, then consider relational temporal tables or Anchor Modeling. Or consider a graph with time on intermediate nodes (D14), if traversals also dominate. Source: README.md decision table; relational-design.md [S5][S7]; the graph option is (inference).
- **F5.** If the main queries follow relationships to a depth that is not known in advance (reachability, paths, recommendations, fraud rings), and there are many relationship types, then consider a labeled property graph. Source: README.md decision table; graph.md [S21][S23]; graph.md [S5] PDF §2.2.3 p. 11 (path expressions).
- **F6.** If the data comes from many sources whose structure is not known in advance, and the multiplicity of attributes keeps changing (0 to n names, venues, dates), then consider a graph. A relational schema here needs repeated remodelling, reloading and reindexing. Source: graph.md [S5] PDF §2 p. 5 (the tourism board example).
- **F7.** If several organisations share the meaning of terms, link to external data, or need inference over classes, then consider RDF with RDFS or OWL. Or consider a labeled property graph if the data stays inside 1 application. Source: README.md decision table; graph.md [S5] PDF §3.1.1 p. 12–13.
- **F8.** If the choice between LPG and RDF is still open, then let the available tools and query languages decide. Hogan et al. state that property graphs and directed edge-labelled graphs can be translated into each other without loss of information. Source: graph.md [S5] PDF §2.1.3 p. 7.
- **F9.** If the data is mostly lookups of 1 value by key, then consider a key-value store. Source: README.md decision table; nosql-design.md [S30].

## Themes

### TH1. Model from the questions

- **Idea.** Write the questions first. Nouns become nodes, verbs become relationships, and a value that queries filter or group on becomes a node or a relationship. Test each candidate model with the real queries.
- **Benefit.** Traversals touch only the data the question needs. A refactor is a set of Cypher or SPARQL updates.
- **Without it.** Range filters and value filters scan properties. The problem stays hidden on small test data and grows with the data. Source: graph.md [S22][S23][S24].

### TH2. Specific relationship types and controlled density

- **Idea.** Name each relationship type for 1 meaning (`ACTED_IN`, not `CONNECTED_TO`). Fan out a node that gains 1 edge per event.
- **Benefit.** The engine follows only the relevant edges. Neo4j calls relationship design one of the most critical factors in graph performance.
- **Without it.** Each traversal reads and filters unrelated edges, and dense hub nodes slow every query that passes through them. Source: graph.md [S21][S23].

### TH3. Facts about relations get their own structure

- **Idea.** When a relation needs its own data, context or more than 2 participants, promote it to a node (LPG) or use reification, named graphs or RDF-star (RDF).
- **Benefit.** Time, provenance and confidence can be added later without a change to the neighbours.
- **Without it.** The model cannot hold the extra participant, repeated values spread over many edges, and queries read unasserted statements as facts. Source: graph.md [S21][S5][S19].

### TH4. Stable identity with explicit key modes

- **Idea.** Give each referenced entity a key, and state its mode: EXCLUSIVE, MANDATORY, SINGLETON, or all 3 (IDENTIFIER). In RDF, mint global IRIs and link them to external ones.
- **Benefit.** Imports and merges can decide which nodes are the same, and a split keeps a join condition.
- **Without it.** Entity resolution merges 2 customers into 1, or keeps 2 nodes for 1 real customer. Orders without a customer enter the graph. Source: graph.md [S2] PDF §1 p. 2424; graph.md [S5] PDF §3.2.1 p. 17.

### TH5. Type hierarchies through labels

- **Idea.** Put shared properties, keys and edges on a parent label, and let subtypes imply it (`(:University => :Organization)`).
- **Benefit.** A new subtype joins the parent queries with no change, and a removed subtype leaves the parent queries intact.
- **Without it.** Each new kind needs its own copies of edges, keys and queries. A multi-label hierarchy without a schema cannot check that each subtype carries the right labels. Source: graph.md [S29]; graph.md [S1] PDF §5.2 p. 198:19.

### TH6. Graduated schema strictness

- **Idea.** Choose strictness per part: closed or OPEN element types, STRICT or LOOSE graph types, descriptive (follows the data) or prescriptive (constrains the data). New parts start loose and mature parts lock.
- **Benefit.** New features ship without a schema change, and the core keeps its guarantees.
- **Without it.** A fully open graph collects typos, drift and invalid records in parts where errors cost money. A fully closed graph blocks each new property until a schema change ships. Source: graph.md [S1] PDF §4.1 p. 198:9–11; graph.md [S6] PDF §1 p. 2–3.

### TH7. Shared meaning and validation are separate layers (RDF)

- **Idea.** RDFS and OWL define meaning and drive inference under the open-world assumption. SHACL or ShEx shapes validate the parts that applications need complete. Version the vocabulary with version IRIs.
- **Benefit.** New terms do not break old data, and applications still get guarantees where they need them.
- **Without it.** A missing fact reads as "false", inference changes which nodes a shape targets, and importers of a vocabulary break without warning. Source: graph.md [S5] PDF §3.1 p. 12–15; graph.md [S9][S11].

### TH8. Each change is a planned rewrite

- **Idea.** Classify each change as expansive (add, merge) or restrictive (delete, clone). Compute its effect on the data before it runs, choose an answer for each resolution point, and order the steps.
- **Benefit.** Additions are safe by construction, and deletions, splits and merges have a reviewed result.
- **Without it.** A tool default deletes subtypes with their parent, a merge retypes nodes the change did not touch, and a split duplicates every instance into both new types. Source: graph.md [S6] PDF §5.2 p. 12–13; graph.md [S13] PDF §3 p. 10; graph.md [S7] PDF §4.1 p. 4.

### TH9. Tenant selectors from the first release

- **Idea.** Pick the tenant model (silo, pool, hybrid) and, in a pool, 1 tenant selector on every element: a property, a label or a named graph.
- **Benefit.** 1 tenant can be exported, moved to its own cluster, or deleted with 1 selector.
- **Without it.** Queries leak data across tenants, and a tenant deletion becomes a graph search. Source: graph.md [S28].

### TH10. Mappings that preserve information when a graph meets relational data

- **Idea.** When the graph sits beside or replaces a relational system, choose a mapping by what it preserves: information, semantics and queries.
- **Benefit.** The relational source can be retired, and the graph answers the same questions.
- **Without it.** Join tables and aggregations change the graph shape, and analytics such as density give different results than the source data. Source: graph.md [S15]; graph.md [S17] PDF §1 p. 2–3.

## Requirement questions

Ordered from the most to the least effect on the model.

### Q1. Traversal shape

- **Ask.** "List the 5 most important questions the application answers. For each, how many relationships does it follow, and is the depth fixed or open?"
- **Why it matters.** Traversal depth decides if a graph fits at all, and the questions decide what becomes a node.
- **Listen for.**
  - "1 record and its parts, no links out" → F1.
  - "Reports and totals over many attributes" → F2.
  - "Any depth: reachability, paths, chains, rings" → F5, D3, D6.
  - "Filter by a value or a date range, then traverse" → D1, D2.
  - "We show the attribute but do not search by it" → D5.
- **Follow-up for a vague answer.** "Show me 1 screen or report and the steps a person takes to fill it."

### Q2. Shared meaning and outside data

- **Ask.** "Does data or vocabulary cross team or company lines? Do you link to external datasets or standards?"
- **Why it matters.** It decides LPG or RDF, and how identity works.
- **Listen for.**
  - "Only our application uses it" → F7 (LPG), F8.
  - "Partners import our terms" or "we publish linked data" → F7 (RDF), D38, D43.
  - "We merge external sources about the same things" → D22, D23.
- **Follow-up.** "If a partner renames 1 of your terms, whose code changes?"

### Q3. Identity

- **Ask.** "Which entities do other systems reference? Where does each identifier come from, and can 1 entity have 0, 1 or several of them?"
- **Why it matters.** A key is the most expensive part of a model to change, and it is the join condition for later merges and splits.
- **Listen for.**
  - "Our HR or CRM id" → D18.
  - "Email or a social handle, which some records lack" → D19, D20.
  - "A name that is unique only inside a parent (city in a country)" → D21.
  - "Several kinds share 1 id space" → D24.
  - "Records reference a parent that may be missing in the source" → D25.
- **Follow-up.** "What happens today when the same customer arrives from 2 systems?"

### Q4. Data on relationships

- **Ask.** "Which relationships carry their own data, such as dates, roles, amounts, provenance or confidence? Do any involve more than 2 things?"
- **Why it matters.** It decides relationship properties, intermediate nodes or reification, and it is hard to undo after queries depend on it.
- **Listen for.**
  - "A few attributes on a 2-party link" → D11, D17.
  - "Employment: person, company, role, place" → D12.
  - "Several validity periods for 1 fact" → D14.
  - "We record where each fact came from" → D13, D16.
  - "We keep retracted or disputed claims" → D15.
  - "The same 2 things can link many times" → D9.
- **Follow-up.** "If you had to show the history of 1 link, what columns would the table have?"

### Q5. Stability and the cost of bad data

- **Ask.** "Which parts of the model are settled, and which are still changing? What does 1 bad record cost: a support ticket, a wrong invoice, a regulator?"
- **Why it matters.** It decides strictness per part (open or closed, loose or strict, descriptive or prescriptive).
- **Listen for.**
  - "Core is stable, new features change weekly" → D31.
  - "Regulated data, money, health" → D32.
  - "Prototype, no fixed shape yet" → D33.
  - "Data is already loaded, we want a schema now" → D34.
  - "Many feeds with inconsistent labels" → D36, D37.
  - "RDF: every event needs a name and start date" → D39, D40, D41.
- **Follow-up.** "Which 3 properties would cause an incident if they were missing?"

### Q6. Tenants

- **Ask.** "How many customers share the system? How large is the largest? Does any contract or regulation require isolation?"
- **Why it matters.** The tenant selector is on every element, so it is costly to add late.
- **Listen for.**
  - "Many small tenants" → D55, D58.
  - "A few large or regulated tenants" → D56.
  - "Plan tiers" → D56.
  - "RDF store" → D57.
- **Follow-up.** "If 1 customer leaves tomorrow, what do you export and delete, and how fast?"

### Q7. Volume, growth and hubs

- **Ask.** "How many nodes and relationships now and in 2 years? Does any single thing collect a relationship for each event, such as each email, payment or click?"
- **Why it matters.** Dense nodes and small test sets hide performance problems until production.
- **Listen for.**
  - "1 node per account, 1 edge per transaction" → D8.
  - "Millions of events per year, filtered by date" → D2, D8.
  - "Our test data is a small sample" → D4.
  - "Variants per year or per version" → D7.
- **Follow-up.** "What is the largest number of links 1 node has today?"

### Q8. Change rate and ownership

- **Ask.** "How often do new kinds of things or links appear? Who changes the model: the application team or a data team? Who approves a removal?"
- **Why it matters.** It decides how changes are classified, ordered, logged and reversed.
- **Listen for.**
  - "Mostly additions" → D46.
  - "We will split or merge kinds" → D47, D48, D49.
  - "We rename things often" → D53, D54.
  - "We need to undo changes" → D51.
  - "Several changes ship together" → D50.
  - "A list attribute keeps growing" → D52.
  - "New subtypes appear often" → D29, D30.
  - "We use Neo4j graph types" → D35.
- **Follow-up.** "Describe the last 3 model changes and how long each took."

### Q9. Existing relational system

- **Ask.** "Does a relational database hold this data today? Will it stay the system of record?"
- **Why it matters.** It decides between a virtual mapping, a copy and a migration, and what each preserves.
- **Listen for.**
  - "It stays, the graph is a new view" → D59.
  - "We move off it" → D60.
  - "Its foreign keys are nullable" → D25.
- **Follow-up.** "Which relational queries need to give the same answer on the graph?"

### Q10. Regulation, retention and deletion

- **Ask.** "Are you required to delete or export 1 person's or 1 tenant's data on request? How long do you keep history?"
- **Why it matters.** Deletion needs a selector and a known effect on connected data.
- **Listen for.**
  - "GDPR or similar" → D32, D47.
  - "Delete 1 tenant" → D55, D57.
  - "Remove a term from a published vocabulary" → D44.
- **Follow-up.** "When you delete 1 person, what happens to the links other people have to them?"

### Q11. Roles and kinds

- **Ask.** "Can 1 thing play several roles, such as a person who is a customer and an employee? Do kinds share most of their attributes?"
- **Why it matters.** It decides labels, parent types and discriminators, which later splits and merges depend on.
- **Listen for.**
  - "1 person, several roles" → D26.
  - "Post and Comment are both messages" → D27.
  - "2 kinds use the same attribute name with different types" → D28.
  - "1 link starts from several kinds (tags on posts and comments)" → D10.
- **Follow-up.** "Which queries ask for all kinds at once?"

### Q12. Meaning of terms (RDF)

- **Ask.** "Does the meaning of a term depend on its links, such as 'Jaguar eats Person'? Do teams use inference such as subclass or domain rules?"
- **Why it matters.** Deleting a linked term can change the meaning of another, and inference changes validation results.
- **Listen for.**
  - "Yes, meaning comes from relations" → D45.
  - "We infer types" → D41.
  - "Shapes refer to each other with negation" → D42.
- **Follow-up.** "If you delete 1 class, which other classes lose their meaning?"

## Decision statements

Each option has 1 line for its benefit and 1 line for its cost. "Favor" says which option the sources prefer, and when.

### TH1. Model from the questions

**D1. [both]** If queries filter or group many entities by a shared value (a language, a genre, a city), then consider (A) a node for each value, connected by a relationship. Or consider (B) a property on each entity, as a value or a list. Or consider (C) a label for each value.
- A benefit: the value is stored once, and queries start at the value node and traverse.
- A cost: 1 more hop and 1 more node for each distinct value.
- B benefit: the simplest write, and no hop when the value is only displayed.
- B cost: the value is duplicated on each entity, and a filter scans properties.
- C benefit: a label match narrows the start set without a property scan (inference).
- C cost: the label count grows with the values, and a label cannot hold properties (inference).
- Favor: A when queries filter on the value. The Neo4j refactoring tutorial moves a `languages` list to `Language` nodes for this reason.
- Source: graph.md [S24][S22]; C is (inference).

**D2. [LPG]** If queries filter by a date or time range, then consider (A) a separate node or relationship for the date. Or consider (B) the date in the relationship type (`ACTED_IN_1995`). Or consider (C) a date property with a range index.
- A benefit: range queries traverse to the dates instead of scanning properties.
- A cost: more nodes and 1 more hop for each query that reads the date.
- B benefit: a traversal for 1 year reads only that year's edges.
- B cost: 1 new relationship type each year, and queries over a range name many types.
- C benefit: no change to the graph shape.
- C cost: the sources do not measure it; it depends on the engine's index support (inference).
- Favor: A in the Neo4j modeling tips. The tutorial shows B, which the report lists as a dispute (see Open choices).
- Source: graph.md [S22][S24]; C is (inference).

**D3. [both]** If the set of questions the application answers is known, then consider (A) designing from those questions and testing each candidate model against them. Or consider (B) modeling the domain nouns and verbs first, and refactoring as questions arrive.
- A benefit: the model fits its main traversals from the first release.
- A cost: questions found later can need a refactor, because no single model suits every query.
- B benefit: a fast start when the questions are not yet known.
- B cost: performance problems from a poor fit appear only as the data grows.
- Favor: A. Neo4j advises starting from the questions and testing with real queries.
- Source: graph.md [S22][S23].

**D4. [both]** If the test dataset is much smaller than production, then consider (A) testing the model and queries on a dataset of production size, real or generated. Or consider (B) shipping on small data and planning a refactor window.
- A benefit: problems from the model appear before launch.
- A cost: time to generate data with realistic labels, properties and degrees.
- B benefit: a faster first release.
- B cost: problems from a poor model "can hide" in small sets and grow with the data.
- Source: graph.md [S22]; synthetic node generation from sampled labels and properties: graph.md [S8] PDF §3.1 p. 3656.

**D5. [LPG]** If an attribute is only read with its entity, and no query filters, groups or traverses on it, then consider (A) a property on the node. Or consider (B) a separate node.
- A benefit: no extra hop and no extra node.
- A cost: a later query that filters on it needs a refactor (D1).
- B benefit: ready for future traversals.
- B cost: a hop and a node that no current query uses.
- Favor: A. Neo4j uses a property when the value describes the node and a relationship property when it describes how 2 nodes relate.
- Source: graph.md [S23][S22].

### TH2. Specific relationship types and controlled density

**D6. [LPG]** If queries follow some relationships and ignore others between the same kinds of nodes, then consider (A) a specific relationship type for each meaning. Or consider (B) 1 generic type with a `kind` property.
- A benefit: the engine traverses only the relevant relationships.
- A cost: more types to name, declare and document.
- B benefit: fewer types, and a new kind needs no new type.
- B cost: each traversal reads and filters unrelated relationships, and queries slow as the graph grows.
- Favor: A. Neo4j names relationship design among the most critical factors for graph performance.
- Source: graph.md [S23].

**D7. [LPG]** If a relationship is distinguished by a value with many distinct values (a year, a version, a tenant), then consider (A) a property on the relationship. Or consider (B) an intermediate node that holds the value. Or consider (C) 1 relationship type for each value.
- A benefit: 1 type, and new values need no change.
- A cost: a traversal reads all values and filters them.
- B benefit: the value can carry more data and links later.
- B cost: 1 more hop.
- C benefit: a traversal for 1 value reads only its edges.
- C cost: the number of types grows with the data, and data moves into type names.
- Favor: GQL edge type families let several endpoint pairs share 1 key label, which limits the number of types.
- Source: graph.md [S24][S21][S29].

**D8. [LPG]** If 1 node gains a relationship for each event (a sender with 1 edge per email, an account with 1 edge per payment), then consider (A) fanning out through intermediate nodes (for example per day or per thread). Or consider (B) the event as its own node linked to both ends. Or consider (C) direct edges on the dense node.
- A benefit: each traversal through the node reads 1 bucket, not all events.
- A cost: queries over all events traverse the buckets, and writers choose a bucket.
- B benefit: the event can carry its own data and links (see D11).
- B cost: the dense node still has 1 edge per event.
- C benefit: the simplest model.
- C cost: the node becomes very dense, and each traversal through it slows.
- Favor: A. Neo4j recommends fanning out through intermediate nodes.
- Source: graph.md [S21]; B and its cost are (inference).

**D9. [LPG]** If the same 2 nodes can be linked many times by the same kind of relation (2 purchases of 1 product), then consider (A) 1 relationship for each occurrence. Or consider (B) 1 relationship with a count or a list of dates. Or consider (C) an intermediate node for each occurrence.
- A benefit: each occurrence keeps its own properties.
- A cost: some systems allow only 1 edge of a type between 2 nodes; TigerGraph uses the endpoints as the edge key.
- B benefit: 1 edge per pair, and the count reads fast.
- B cost: the occurrences lose their own properties and links.
- C benefit: works in every system, and the occurrence can link to other nodes.
- C cost: 1 more hop.
- Source: graph.md [S2] PDF §1 p. 2425 (system survey); graph.md [S21]. The simple-graph restriction also appears in graph.md [S6] PDF §3.1 p. 7.

**D10. [LPG]** If 1 relationship connects several pairs of node types (`hasTag` from both Post and Comment to Tag), then consider (A) declaring the edge on a parent label (`(<:Message)-[:hasTag]->(:Tag)`). Or consider (B) a GQL edge type family that shares 1 key label across the endpoint pairs. Or consider (C) 1 relationship type for each pair.
- A benefit: a new subtype of the parent gets the edge with no change.
- A cost: it needs a parent label that all source types carry (TH5).
- B benefit: 1 name for the relation, without a common parent.
- B cost: GQL graph types are new, and engine support differs.
- C benefit: each pair can have its own properties.
- C cost: queries over all pairs name several types, and the type count grows.
- Source: graph.md [S29]; graph.md [S1] PDF §4.1 p. 198:10 (union of endpoint types).

### TH3. Facts about relations get their own structure

**D11. [LPG]** If a relation between exactly 2 nodes needs its own data (role, dates, amount), then consider (A) properties on the relationship. Or consider (B) an intermediate node.
- A benefit: 1 hop, and the shape is easy to read.
- A cost: no other node can connect to the relation, and repeated values spread over many edges.
- B benefit: context, more participants and shared values can be added later.
- B cost: 1 more hop for each query.
- Favor: B when the relation holds a lot of data, when nodes share context, or when a value repeats on many relationships.
- Source: graph.md [S21][S23].

**D12. [both]** If a relation has more than 2 participants (person, company, role, place), then consider (A) an intermediate node in an LPG. Or consider (B) the n-ary relation pattern in RDF, where a node stands for the relation.
- A benefit: each participant is a plain relationship to 1 node.
- A cost: 1 more hop, and the relation is no longer a single edge.
- B benefit: it is standard RDF, with no extension.
- B cost: the original edge becomes a node, so queries change shape.
- No third option: Neo4j does not support relationships between more than 2 nodes.
- Source: graph.md [S21]; graph.md [S5] PDF §3.3.2 p. 21.

**D13. [RDF]** If the application stores provenance, validity time or confidence for individual triples, then consider (A) named graphs. Or consider (B) RDF-star quoted triples. Or consider (C) standard RDF reification. Or consider (D) singleton properties.
- A benefit: the most flexible; 1 named graph gives context to many triples at once.
- A cost: queries name the graph, and each triple needs a graph assignment.
- B benefit: compact; each occurrence of 1 quoted triple denotes the same thing.
- B cost: the least flexible; different groups of context values on 1 edge need an extra node.
- C benefit: it is in the RDF standard, with no extension.
- C cost: 4 extra triples for each reified triple, and 4 extra triple patterns in each query that reads it.
- D benefit: 1 edge label per statement, with no extra node.
- D cost: the edge label no longer names the relation, so queries need the `singleton` link.
- Favor: Hogan et al. favor A for flexibility. The RDF-star report favors B for compactness (see Open choices).
- Source: graph.md [S5] PDF §3.3.2–3.3.3 p. 21–22; graph.md [S19]; graph.md [S18] PDF §1 p. 2.

**D14. [both]** If 1 fact can hold in several separate periods (a president in 2006–2010 and 2014–2018), then consider (A) an intermediate node for each period. Or consider (B) a named graph for each period.
- A benefit: each period is its own node with its own dates.
- A cost: 1 more hop.
- B benefit: several facts can share 1 period.
- B cost: many small named graphs.
- RDF-star alone does not fit, because it cannot pair the start and end values of 2 periods without an extra node.
- Source: graph.md [S5] PDF §3.3.3 p. 22.

**D15. [RDF]** If the graph holds claims that are not true facts (retracted, disputed or reported statements), then consider (A) reification or quoted triples without the base triple. Or consider (B) asserting the base triple as well, where it is true.
- A benefit: a reified edge does not assert the edge it reifies, so a claim can be stored without being stated as true.
- A cost: queries that read the claim as a fact give wrong answers.
- B benefit: plain queries see the true facts.
- B cost: each true fact is stored twice.
- Check the engine: in the older RDF* proposal a nested triple was asserted; in RDF-star a quoted triple is not.
- Source: graph.md [S5] PDF §3.3.2 p. 21; graph.md [S19]; graph.md [S18] PDF p. 1 (obsolescence note).

**D16. [RDF]** If context applies to a whole batch of facts (1 import, 1 source, 1 dataset version), then consider (A) a named graph per batch, with metadata in the default graph. Or consider (B) a context property on each fact.
- A benefit: 1 statement records the source or update date of the whole batch.
- A cost: queries that span batches name several graphs.
- B benefit: each fact carries its own context.
- B cost: the context value repeats on every fact.
- Source: graph.md [S5] PDF §2.1.4 p. 7–8.

**D17. [LPG]** If it is not clear at design time that a relation needs its own node, then consider (A) a relationship with properties now, and a refactor to an intermediate node later. Or consider (B) an intermediate node from the start.
- A benefit: the simplest model until the need appears.
- A cost: a later refactor of data and of every query that traverses the relation.
- B benefit: no later refactor.
- B cost: 1 more hop now, which may not pay off.
- Favor: Neo4j notes that the need is rarely obvious at the start and often appears during refactoring, which favors A with a planned refactor.
- Source: graph.md [S21][S24].

### TH4. Stable identity with explicit key modes

**D18. [both]** If other systems reference an entity, or several sources describe it, then consider (A) an opaque identifier with an IDENTIFIER key (exclusive, mandatory, singleton). Or consider (B) a natural attribute (email, name) as the key. Or consider (C) the engine's internal node id.
- A benefit: identity survives renames; Wikidata's id for Eswatini did not change when the country changed its name.
- A cost: people cannot read the id, so the model needs labels for display.
- B benefit: readable, and matches what source systems send.
- B cost: a change to the value is a change of identity.
- C benefit: nothing to generate.
- C cost: other systems cannot rely on it; PG-Keys separates object identity from the ids a system exposes (inference about engine ids).
- Source: graph.md [S2] PDF §2.2 p. 2426, §2.4 p. 2427; graph.md [S5] PDF §3.2.4 p. 19; C is partly (inference).

**D19. [LPG]** If an identifier comes from a source that not every record has (a social handle), then consider (A) an EXCLUSIVE key without MANDATORY. Or consider (B) EXCLUSIVE MANDATORY after a backfill.
- A benefit: records without the value can enter, and no 2 records share a value.
- A cost: records without the value cannot be found by this key.
- B benefit: every record can be found by the key.
- B cost: records without a value are rejected until they get one.
- Source: graph.md [S2] PDF §1 Example 1.1 p. 2424, §2.2 p. 2426.

**D20. [LPG]** If an entity can have several values of 1 kind of identifier (emails, aliases), then consider (A) EXCLUSIVE MANDATORY (each user has 1 or more emails, none shared). Or consider (B) EXCLUSIVE SINGLETON (at most 1 preferred email, none shared). Or consider (C) EXCLUSIVE only (any number of aliases, none shared).
- A benefit: every entity can be referenced by the key.
- A cost: the key is not canonical, so 2 values can point at 1 entity.
- B benefit: the key value is canonical where present.
- B cost: entities without a value cannot be referenced by it.
- C benefit: the weakest constraint, so all sources fit.
- C cost: it neither references every entity nor gives 1 value per entity.
- Source: graph.md [S2] PDF §2.2 p. 2426 (the 4 key types and their order).

**D21. [LPG]** If an entity is unique only inside its parent (a city name inside a country), then consider (A) a key whose descriptor follows a relationship (name plus the country reached through `isPartOf`). Or consider (B) a property that copies the parent key into the child. Or consider (C) an opaque identifier (D18).
- A benefit: the key states the real rule, with no copied data.
- A cost: PG-Keys allows it, but engine support differs; several engines offer only per-label property constraints.
- B benefit: a plain composite property key that engines support.
- B cost: the parent key is duplicated and has to change in 2 places (inference).
- C benefit: no dependency on the parent.
- C cost: duplicates inside 1 parent are not caught.
- Source: graph.md [S2] PDF §2.3 p. 2427, §1 p. 2425; B is (inference).

**D22. [RDF]** If the graph merges data from independent sources about the same things, then consider (A) global IRIs in a namespace you control. Or consider (B) `owl:sameAs` links between local and external IRIs. Or consider (C) matching on identifying properties (coordinates, postal code, founding year).
- A benefit: no naming clash when graphs merge; a local id such as `Santiago` merges 2 cities into 1.
- A cost: 2 sources can still mint 2 IRIs for 1 thing.
- B benefit: data about both IRIs combines under OWL semantics.
- B cost: a wrong link merges 2 different things.
- C benefit: works when no link exists.
- C cost: a heuristic, which can match the wrong entity.
- Source: graph.md [S5] PDF §3.2.1–3.2.2 p. 17–19.

**D23. [RDF]** If some nodes have no natural identity (an unknown venue, list cells), then consider (A) blank nodes. Or consider (B) minted IRIs (skolemisation).
- A benefit: states that something exists without naming it.
- A cost: blank nodes complicate merging and comparing graphs.
- B benefit: every node can be referenced and compared.
- B cost: a minted IRI is indistinguishable from a known entity.
- Source: graph.md [S5] PDF §3.2.5 p. 20.

**D24. [LPG]** If several node types share 1 identifier space (all organisations), then consider (A) 1 key constraint on the parent label. Or consider (B) 1 key per subtype.
- A benefit: new subtypes are covered with no change.
- A cost: in GQL the key properties are NOT NULL in every targeted type, and in Neo4j an implied label cannot also be an identifying label.
- B benefit: each subtype keeps its own rule.
- B cost: 2 subtypes can share a value.
- Source: graph.md [S29][S26].

**D25. [LPG]** If every record needs a parent (each order has a customer), then consider (A) a mandatory participation constraint in the schema. Or consider (B) a check in the application or the import job.
- A benefit: the graph rejects orphan records from every writer.
- A cost: PG-Keys and PG-Schema express it, but engine support differs, and PG-Schema reports that GQL v1 has no key constraints.
- B benefit: works in every engine.
- B cost: a nullable foreign key in a relational source creates orders without customers, and the cleaning cost comes later.
- Source: graph.md [S2] PDF §1 Example 1.2 p. 2424; graph.md [S1] PDF §4.4 p. 198:16, §5.2 p. 198:20.

### TH5. Type hierarchies through labels

**D26. [LPG]** If 1 entity plays several roles (a person who is also a customer and an employee), then consider (A) several labels on 1 node. Or consider (B) a separate role node for each role, linked to the person. Or consider (C) 1 label and a role property.
- A benefit: 1 node, and queries match by role label.
- A cost: without a declared schema, nothing checks that each subtype carries the right labels.
- B benefit: each role can hold its own dates and links, such as a start and end of employment (inference).
- B cost: 1 more hop to reach the person (inference).
- C benefit: no label management.
- C cost: a role filter scans a property, and a later split needs a controlled rewrite (D48).
- Favor: A with a schema (PG-Schema `&`, GQL implied labels) that checks the label combinations.
- Source: graph.md [S1] PDF §4.1 p. 198:10, §5.2 p. 198:19; B is (inference).

**D27. [both]** If several kinds share most properties and some queries ask for all of them (Message with Post and Comment), then consider (A) a parent label or abstract type that each kind implies. Or consider (B) 1 label with a discriminator property (`type: post`). Or consider (C) separate, unrelated labels.
- A benefit: queries on the parent match all kinds, and shared edges are declared once.
- A cost: all properties with 1 name have 1 value type across the graph type (GQL).
- B benefit: the descriptive start; a new kind is a new value, with no schema change.
- B cost: a later split into types needs a controlled rewrite by the discriminator (D48).
- C benefit: each kind changes on its own.
- C cost: each query over all kinds names every label, and shared edges repeat.
- Favor: Bonifati et al. describe B as the early, ad hoc stage and A as its prescriptive outcome.
- Source: graph.md [S29]; graph.md [S1] PDF §4.1 p. 198:11–13; graph.md [S6] PDF §6.2 p. 15–16.

**D28. [LPG]** If 2 node types use the same property name with different value types, then consider (A) renaming 1 of the properties. Or consider (B) aligning both to 1 value type.
- A benefit: each type keeps its value type.
- A cost: a rename of live data (DF4).
- B benefit: queries treat the property the same everywhere.
- B cost: a value conversion of 1 type's data.
- No option keeps both: GQL rejects such a graph type, and in PG-Schema an inherited property with 2 types makes the type impossible to instantiate.
- Source: graph.md [S29]; graph.md [S1] PDF §4.1 p. 198:12.

**D29. [LPG]** If new subtypes appear often (new kinds of documents or devices), then consider (A) declaring keys, properties and edges on the parent label, so each subtype inherits them. Or consider (B) declaring them on each subtype.
- A benefit: a new subtype is an expansive change with no data propagation, and parent queries cover it.
- A cost: a parent rule applies to every subtype, including ones it does not suit.
- B benefit: each subtype has exactly its own rules.
- B cost: each new subtype repeats the declarations and the queries.
- Source: graph.md [S29]; graph.md [S6] PDF §5.2 p. 12.

**D30. [both]** If a type has only 1 subtype, or more than about a dozen subtypes, then consider (A) merging the single subtype into its parent. Or consider (B) adding an intermediate layer under a parent with many subtypes. Or consider (C) keeping the hierarchy as it is.
- A benefit: removes a level that classifies nothing.
- A cost: a merge rewrite and query changes (D49).
- B benefit: groups subtypes so queries and rules can target a group.
- B cost: a new label on existing nodes.
- C benefit: no change.
- C cost: the hierarchy stays harder to read and to change.
- Source: graph.md [S13] PDF §2.3 p. 8–9 (refinement heuristics for ontologies; their use on LPG is (inference)).

### TH6. Graduated schema strictness

**D31. [LPG]** If part of the model is stable and part still changes, then consider (A) a LOOSE graph type with closed element types for the stable core. Or consider (B) a STRICT graph type with OPEN element types for the parts that change. Or consider (C) no declared graph type, plus emergent schema discovery.
- A benefit: elements of unknown types are accepted, and declared types are checked in full.
- A cost: a loose graph type cannot require that any given type is present.
- B benefit: every element has a declared type, and open types accept extra labels or properties.
- B cost: each new kind of node is rejected until its type is declared.
- C benefit: no schema work while the model is young.
- C cost: no guarantees, and drift is found only by audit.
- Keys still apply in a LOOSE graph type, so identity can be strict while types are loose.
- Favor: Bonifati et al. describe a product catalogue that needs prescriptive article numbers and prices next to descriptive, changing properties, which fits A or B per part.
- Source: graph.md [S1] PDF §4.1 p. 198:9–11, §4.4 p. 198:17; graph.md [S6] PDF §1 p. 3; graph.md [S8].

**D32. [both]** If bad data has a high financial or regulatory cost (insurance, pharmaceuticals, GDPR), then consider (A) a prescriptive schema for those parts. Or consider (B) a descriptive schema with regular audits.
- A benefit: invalid writes are rejected before they spread.
- A cost: each change to those parts goes through the schema first.
- B benefit: fast change.
- B cost: errors are found after they are stored and used.
- Favor: A. Bonifati et al. report that Neo4j insurance, pharmaceutical and GDPR customers need fully specified schemas.
- Source: graph.md [S6] PDF §1 p. 2.

**D33. [LPG]** If the application is a prototype with no settled shape, then consider (A) a descriptive schema, and generate a graph type from the data when the shape settles. Or consider (B) a declared graph type from the first release.
- A benefit: the model follows the data, and "new kinds of objects and relationships can emerge naturally".
- A cost: a generated schema has 1 anonymous type per label and property combination, so a person reviews it before it becomes prescriptive.
- B benefit: errors are caught from day 1.
- B cost: each change of shape is a schema change.
- Source: graph.md [S1] PDF §2.1 p. 198:6, §4.3 p. 198:15; graph.md [S6] PDF §1 p. 2.

**D34. [LPG]** If a graph type is added to a database that already holds data, then consider (A) cleaning the data first, then setting the graph type. Or consider (B) starting with OPEN types or a LOOSE graph type and tightening in steps.
- A benefit: the final schema is in force at once.
- A cost: in Neo4j the command fails if any existing data conflicts.
- B benefit: no failure on old data, and each step is small.
- B cost: guarantees arrive later, and each step is 1 more change.
- Source: graph.md [S26]; graph.md [S1] PDF §4.1 p. 198:11.

**D35. [LPG]** If the team changes a Neo4j graph type, then consider (A) `ALTER` with the full definition of each changed element type. Or consider (B) `SET` with the complete graph type.
- A benefit: other element types and constraints stay as they are.
- A cost: an omitted property or implied label silently stops being enforced.
- B benefit: the whole schema is stated in 1 place.
- B cost: it replaces all earlier graph types and constraints.
- Source: graph.md [S25][S26].

**D36. [LPG]** If data arrives from many feeds with typos and inconsistent labels, then consider (A) schema discovery that normalises labels and clusters nodes into types. Or consider (B) closed types at ingest that reject unknown labels.
- A benefit: the team sees the real types and the drift before it declares them.
- A cost: the result is a statistical estimate that needs review.
- B benefit: bad labels stay out of the graph.
- B cost: valid new kinds are rejected with the typos.
- Source: graph.md [S8] PDF §2.2 p. 3655; graph.md [S1] PDF §4.1 p. 198:9.

**D37. [LPG]** If schema discovery runs on a graph that changes in batches, then consider (A) incremental discovery that assigns new nodes to existing clusters. Or consider (B) recomputation of the changed clusters.
- A benefit: cluster quality stays stable across updates.
- A cost: more iterations before it converges.
- B benefit: converges faster, with the lowest run times in the DiscoPG demo.
- B cost: types can shift between runs.
- DiscoPG triggers a full recomputation when updates exceed a set share of a cluster's size.
- Source: graph.md [S8] PDF §2.1.2 p. 3655, §3.2 p. 3656.

### TH7. Shared meaning and validation are separate layers (RDF)

**D38. [RDF]** If several teams or organisations share the vocabulary and need inference (subclass, subproperty, domain, range), then consider (A) an RDFS or OWL semantic schema. Or consider (B) validating shapes only.
- A benefit: new data inherits meaning; a `Food Festival` is also an `Event` with no extra edge.
- A cost: under the open-world assumption a missing edge means "unknown", so the system cannot answer "no" with certainty.
- B benefit: clear checks of what the data contains.
- B cost: no inference, and each team writes its own rules.
- Source: graph.md [S5] PDF §3.1.1 p. 12–13.

**D39. [RDF]** If applications need some data to be complete (every event has a name, a venue, a start and an end), then consider (A) SHACL or ShEx shapes that target those nodes. Or consider (B) the Local Closed World Assumption for those parts. Or consider (C) checks in the application.
- A benefit: a standard report of each violation.
- A cost: shapes are maintained beside the ontology.
- B benefit: the system can answer "no" for the parts known to be complete.
- B cost: the team decides and documents which parts are complete.
- C benefit: no new tooling.
- C cost: each application repeats the rules.
- Source: graph.md [S5] PDF §3.1.1–3.1.2 p. 13–15; graph.md [S9][S10].

**D40. [RDF]** If new properties appear often on validated nodes, then consider (A) open shapes. Or consider (B) closed shapes (`sh:closed`, ShEx `CLOSED`) with `sh:ignoredProperties`.
- A benefit: new properties pass validation with no shape change.
- A cost: typos in property names pass too.
- B benefit: unknown properties are reported.
- B cost: each new property fails until the shape lists it.
- Source: graph.md [S5] PDF §3.1.2 p. 14–15; graph.md [S9][S10].

**D41. [RDF]** If shapes target classes and the application also uses subclass inference, then consider (A) validating the data with entailments materialised. Or consider (B) validating the raw data, with targets that list each subclass.
- A benefit: shapes see the same types the application sees.
- A cost: inferred types can add targets, so shapes may need relaxed cardinality on `type`.
- B benefit: results do not depend on the inference setup.
- B cost: each new subclass needs a target change.
- SHACL does not require RDFS inference, so results differ between the 2 setups.
- Source: graph.md [S5] PDF §3.1.2 p. 15; graph.md [S9].

**D42. [RDF]** If shapes refer to each other recursively and use negation, then consider (A) removing the negation from the recursive part. Or consider (B) a validator that documents its semantics for this case (stratification, partial assignments or stable models).
- A benefit: no paradox, and the same result in each validator.
- A cost: some rules become harder to state.
- B benefit: keeps the rules as written.
- B cost: results can differ between validators.
- Source: graph.md [S5] PDF §3.1.2 p. 15.

**D43. [RDF]** If other teams import the ontology, then consider (A) a version IRI for each release, with `owl:priorVersion` and a compatibility annotation. Or consider (B) 1 unversioned IRI.
- A benefit: importers can pin a version, and an import closure can detect incompatible versions.
- A cost: the annotations are declarations; nothing checks that "backward compatible" is true.
- B benefit: no version management.
- B cost: importers get each change at once, including removals.
- Source: graph.md [S11]; graph.md [S12].

**D44. [RDF]** If a term in a published vocabulary is to be removed, then consider (A) `owl:deprecated true` first, and removal in a later version marked `owl:incompatibleWith`. Or consider (B) removal in the next version.
- A benefit: importers get a release in which to move.
- A cost: the term stays in the vocabulary for 1 or more releases.
- B benefit: the vocabulary is smaller at once.
- B cost: importers break, and Noy and Klein note that the author does not know all of them.
- Source: graph.md [S11]; graph.md [S12].

**D45. [RDF]** If the meaning of a term comes from its relations ("Jaguar eats Person" says Jaguar is an animal), and 1 of those relations or terms is to be deleted, then consider (A) adding a superconcept (`Animal`) before the deletion. Or consider (B) adding metadata on essential properties, or documentation, to the term.
- A benefit: the meaning is kept in the model and can be checked.
- A cost: 1 more class.
- B benefit: no change to the hierarchy.
- B cost: documentation cannot be used for formal checks.
- Source: graph.md [S13] PDF §2.1 p. 5–6.

### TH8. Each change is a planned rewrite

**D46. [LPG]** If a change only adds (a type, a property, an edge type), then consider (A) applying it as an expansive schema change, alone. Or consider (B) grouping it with other changes in a versioned release.
- A benefit: existing data still matches, so nothing propagates to the data.
- A cost: many small schema versions.
- B benefit: fewer releases to track.
- B cost: a group that also deletes loses the "safe by construction" property.
- Source: graph.md [S6] PDF §5.2 p. 12; B cost is (inference).

**D47. [both]** If a change deletes a type or a concept, then consider (A) an evolution strategy that answers each resolution point: orphan subtypes, properties whose domain or range is the type, inherited properties, instances, and links from other instances. Or consider (B) the tool's default.
- A benefit: the result is chosen and reviewed before it runs.
- A cost: the team designs and documents the strategies.
- B benefit: no design work.
- B cost: most tools offer 1 result, usually the simplest, such as deleting all subconcepts with the concept.
- Source: graph.md [S13] PDF §3 p. 9–10.

**D48. [LPG]** If a type will be split into subtypes (Message into Post and Comment), then consider (A) adding and backfilling a discriminator property first, and splitting by a query on it (controlled propagation). Or consider (B) a canonical split of the schema.
- A benefit: each node goes to 1 new type.
- A cost: a node without the discriminator is cloned into both types, so the backfill comes first.
- B benefit: no preparation.
- B cost: every instance is duplicated as both a Post and a Comment.
- Source: graph.md [S6] PDF §5.2 p. 13, §6.2 p. 16.

**D49. [LPG]** If 2 types will merge (Post and Comment into Message), then consider (A) adding the common parent label first, moving queries to it, and then removing the old labels. Or consider (B) relabelling in 1 step.
- A benefit: queries work during the move, and the old labels go in a separate step.
- A cost: 2 or more releases.
- B benefit: 1 change.
- B cost: propagating a merge retypes all nodes of both types, including ones the change did not touch.
- Source: graph.md [S6] PDF §4 p. 9, §5.2 p. 13; graph.md [S29].

**D50. [LPG]** If 1 change has several steps on edges and on the node types they connect, then consider (A) ordering the steps so that edges move before their endpoint type is renamed or removed. Or consider (B) applying the steps in any order.
- A benefit: each step is valid on the schema the previous step left.
- A cost: someone plans the order.
- B benefit: no planning.
- B cost: a step can refer to a type that no longer exists, so the sequence is invalid.
- Source: graph.md [S7] PDF §4.1 Example 1 p. 4.

**D51. [both]** If the team may need to undo model changes, then consider (A) an evolution log with the description, cause, author and time of each change. Or consider (B) database backups only.
- A benefit: the team can reconstruct and reverse the sequence of changes.
- A cost: each change is recorded.
- B benefit: no process.
- B cost: a restore loses data written since the backup, and a reverse change is not the same as an undo: a deleted concept's subconcepts were moved or deleted too.
- Source: graph.md [S13] PDF §2.2 p. 7–8; B cost on restores is (inference).

**D52. [LPG]** If a repeated value stored as a property list now needs its own queries, then consider (A) `UNWIND` the values, `MERGE` 1 node per value, connect them, rewrite the queries, then remove the old property. Or consider (B) keeping the list and adding a full-text or list index (inference).
- A benefit: the value is stored once, and queries traverse to it.
- A cost: a data migration and a rewrite of each query that reads the list.
- B benefit: no data migration.
- B cost: duplicated values remain.
- Source: graph.md [S24]; B is (inference).

**D53. [both]** If the unit or encoding of a value changes (km to miles), then consider (A) a new property next to the old one, filled by a conversion. Or consider (B) a rewrite in place.
- A benefit: old readers keep working until they move.
- A cost: 2 properties for a while, and a later removal.
- B benefit: 1 property.
- B cost: a reader that expects the old unit reads wrong values with no error.
- GRAFT treats a unit change as a value rewrite at the data level, not a schema change.
- Source: graph.md [S7] PDF §4.2.1 p. 4; the A and B trade-off is (inference).

**D54. [both]** If a property or relationship type with live readers is renamed, then consider (A) expand, migrate, contract: write both, backfill, move reads, then remove the old name. Or consider (B) a rename in 1 migration during a maintenance window.
- A benefit: no downtime, and each step can stop or roll back.
- A cost: several releases and double writes for a while.
- B benefit: 1 step.
- B cost: readers break between the migration and their own deploy.
- No graph source names A as a procedure; the Neo4j refactoring tutorial follows its order.
- Source: graph.md [S24]; README.md P1 and gap G1.

### TH9. Tenant selectors from the first release

**D55. [LPG]** If many small tenants share 1 property graph (pool), then consider (A) a tenant-id property on every node and edge, with Gremlin `PartitionStrategy`. Or consider (B) an extra tenant label on every node. Or consider (C) a tenant prefix on every label.
- A benefit: Gremlin adds the filter for you, and 1 selector deletes or exports a tenant.
- A cost: in openCypher no library adds the filter, so each query adds it.
- B benefit: label matches select 1 tenant quickly (inference).
- B cost: the filter is still in each query.
- C benefit: labels are unique per tenant.
- C cost: the label count multiplies with the tenant count.
- Source: graph.md [S28].

**D56. [both]** If some tenants need isolation for compliance or noisy-neighbour reasons, then consider (A) a silo: 1 cluster per tenant. Or consider (B) a hybrid: silos for those tenants and a pool for the rest, by plan tier.
- A benefit: full isolation, and deleting a tenant deletes its cluster.
- A cost: infrastructure for each tenant.
- B benefit: isolation only where it is paid for.
- B cost: 2 operating models, and a move from pool to silo when a tenant grows.
- Source: graph.md [S28].

**D57. [RDF]** If an RDF store serves several tenants, then consider (A) 1 named graph per tenant, with queries that name the graph. Or consider (B) a silo per tenant.
- A benefit: 1 named graph selects, exports or deletes 1 tenant.
- A cost: in Neptune a query on the default graph returns triples of all named graphs, and named graphs do not stop edges between tenants.
- B benefit: no cross-tenant query is possible.
- B cost: infrastructure for each tenant.
- Source: graph.md [S28].

**D58. [LPG]** If openCypher is the query language in a pool, then consider (A) 1 query layer that adds the tenant filter to every query. Or consider (B) a silo for each tenant (D56).
- A benefit: the filter is written once.
- A cost: a query that bypasses the layer can read all tenants.
- B benefit: no filter needed.
- B cost: infrastructure for each tenant.
- Source: graph.md [S28]; A is (inference).

### TH10. Mappings that preserve information when a graph meets relational data

**D59. [RDF]** If a graph is added beside a relational system that stays the system of record, then consider (A) an R2RML mapping that exposes the relational data as RDF without a copy. Or consider (B) the W3C Direct Mapping. Or consider (C) a materialised copy kept current by a pipeline.
- A benefit: no copy, and new graph access patterns need no data move.
- A cost: the mapping is maintained beside both schemas.
- B benefit: no mapping to write.
- B cost: the RDF mirrors the database schema and cannot be customised.
- C benefit: graph queries run on graph storage.
- C cost: 2 copies and a sync job (inference).
- Source: graph.md [S15]; C is (inference).

**D60. [LPG]** If relational data moves into a property graph, then consider (A) a mapping that preserves information, semantics and queries (each tuple to a node, foreign keys to edges). Or consider (B) a mapping that turns join-table rows into edges. Or consider (C) a mapping that aggregates several tuples into 1 node to speed traversals.
- A benefit: the relational source can be retired, and SQL queries have Cypher equivalents.
- A cost: join tables stay as nodes, so some traversals take 1 more hop.
- B benefit: fewer nodes and shorter paths.
- B cost: the relational structure is not preserved, and analytics such as graph density can be skewed.
- C benefit: faster traversals.
- C cost: the mapping does not preserve information, and some analytical results change.
- Source: graph.md [S17] PDF §1 p. 2–3, which also reviews the aggregation mapping of De Virgilio et al. (graph.md [S16]).

## Design for today

These statements check correctness, performance and scale at the current size.

**DT1. [LPG]** If the first release has entities that other systems reference, then consider (A) key constraints on them now, even if the graph type stays LOOSE or OPEN. Or consider (B) adding keys later.
- A benefit: duplicates are blocked from the first import, and keys apply in loose graph types too.
- A cost: imports with missing or shared values fail until the source is cleaned.
- B benefit: a faster first import.
- B cost: duplicates enter, and adding the key later fails until they are merged.
- Source: graph.md [S1] PDF §4.4 p. 198:17; graph.md [S2] PDF §1 p. 2424; graph.md [S26]. See D18–D21.

**DT2. [both]** If the same pattern queries move between Cypher and SPARQL, or 1 pattern has 2 variables of the same kind, then consider (A) explicit inequality filters between those variables. Or consider (B) tests that compare result counts on both engines.
- A benefit: results do not depend on the engine's matching semantics.
- A cost: longer queries.
- B benefit: finds differences without changing queries.
- B cost: only finds differences that the test data contains.
- SPARQL uses homomorphism semantics, where 2 variables can map to 1 node; Cypher uses isomorphism semantics on edges.
- Source: graph.md [S5] PDF §2.2.1 p. 9.

**DT3. [both]** If a query uses a path of open length over data with cycles (`bus*`), then consider (A) a bound on the depth, or shortest-path semantics. Or consider (B) the engine's default path semantics.
- A benefit: the cost of the query stays known as the graph grows.
- A cost: paths longer than the bound are missed.
- B benefit: no change.
- B cost: engines differ: Cypher returns paths without repeated edges, and SPARQL returns the pairs of connected nodes, not the paths.
- Source: graph.md [S5] PDF §2.2.3 p. 11.

**DT4. [both]** If a query joins several patterns and reports counts, then consider (A) set semantics (`DISTINCT`) where each answer counts once. Or consider (B) bag semantics where multiplicity has meaning.
- A benefit: counts match the number of distinct answers.
- A cost: a deduplication step.
- B benefit: no extra step.
- B cost: the same answer can appear several times, as in Hogan et al.'s example where a pair appears twice in reverse order.
- Source: graph.md [S5] PDF §2.2.2 p. 10.

**DT5. [LPG]** If the first data load comes from a relational source with nullable foreign keys, then consider (A) a participation constraint or a pre-load check that rejects orphan records. Or consider (B) loading as is and cleaning later.
- A benefit: no orphan nodes reach analytics or recommendations.
- A cost: rejected rows are fixed in the source first.
- B benefit: the load completes.
- B cost: orphan orders skew analytics and recommendations, and cleaning them later costs more.
- Source: graph.md [S2] PDF §1 Example 1.2 p. 2424. See D25.

**DT6. [LPG]** If a node type will hold a large share of all relationships (a popular product, a common tag), then consider (A) measuring the degree of the largest nodes on production-sized data before launch. Or consider (B) watching degree in production.
- A benefit: dense nodes are fanned out (D8) before queries depend on them.
- A cost: a load test with realistic degree distribution.
- B benefit: no test effort.
- B cost: the refactor happens on live data.
- Source: graph.md [S21][S22]; the measurement step is (inference).

## Design for tomorrow

These statements cover how to add, change and remove fields, entities and relations, and how to keep each choice reversible.

**DF1. [both]** If a property is added, then consider (A) an optional property (or an OPEN type), a batched backfill, then MANDATORY when all data has it. Or consider (B) MANDATORY at once.
- A benefit: old data and old writers keep working during the backfill.
- A cost: 3 steps.
- B benefit: 1 step.
- B cost: on a populated Neo4j database the change fails on the first node without the value.
- RDF: add the property shape at `sh:Warning`, then raise it to `sh:Violation`.
- Reversible: an optional property can be dropped with no effect on readers that ignore it.
- Source: graph.md [S1][S29][S24][S2][S26][S9].

**DF2. [LPG]** If an entity type is added, then consider (A) a key with a mode, a parent label where 1 fits, and an `ADD` of the type. Or consider (B) a new standalone label with no declaration.
- A benefit: an expansive change, so existing data still matches, and parent queries include the new type.
- A cost: schema work before the first write.
- B benefit: no schema work.
- B cost: no key, so duplicates can enter from the first write.
- Reversible: a type with no data and no dependent edges can be dropped.
- Source: graph.md [S2][S29][S25][S6].

**DF3. [LPG]** If a relation is added, then consider (A) a specific type declared with its endpoint types, or joined to an edge type family. Or consider (B) an intermediate node, if it has its own data or more than 2 ends (D11, D12).
- A benefit: queries on other types are not affected.
- A cost: 1 more type in the graph type.
- B benefit: room for context later.
- B cost: 1 more hop.
- Source: graph.md [S23][S21][S29].

**DF4. [both]** If a property or relationship type changes name, type or unit, then consider (A) expand, migrate, contract (D54, D53). Or consider (B) a change in place during a maintenance window.
- A benefit: each phase can roll back by moving readers back.
- A cost: double writes during the change.
- B benefit: 1 step.
- B cost: a roll back is a second migration.
- Source: graph.md [S24]; README.md P1; the roll-back benefit is (inference).

**DF5. [both]** If a property is removed, then consider (A) deprecate (`owl:deprecated`), loosen its constraint or lower its shape to `sh:Warning`, remove reads, then writes, then delete values in batches, then `ALTER` the type with its full new definition. Or consider (B) deleting the values and the declaration in 1 step.
- A benefit: each step can be undone until the values are deleted.
- A cost: several releases.
- B benefit: 1 release.
- B cost: readers fail at once, and the deleted values cannot be restored without a backup.
- Source: graph.md [S11][S9][S25].

**DF6. [LPG]** If an entity type is removed, then consider (A) an evolution strategy for its instances, subtypes and incoming edges (D47), a LOOSE graph type or OPEN type during the move, an explicit delete of the instances, then `DROP`. Or consider (B) `DROP` alone.
- A benefit: the data and the schema agree at the end.
- A cost: a planned migration.
- B benefit: 1 command.
- B cost: Neo4j keeps the existing data after a `DROP`, so unenforced nodes stay in the graph.
- Source: graph.md [S13][S1][S25].

**DF7. [LPG]** If a relation is removed, then consider (A) confirming no query uses it, deleting edges in batches, dropping the edge type, and deleting intermediate nodes that only served it. Or consider (B) dropping the edge type only.
- A benefit: no orphan intermediate nodes or hidden edges remain.
- A cost: a query audit.
- B benefit: fast.
- B cost: the edges stay, because `DROP` stops enforcement and keeps data.
- Source: graph.md [S21][S25].

**DF8. [LPG]** If an entity type is split or merged, then consider (A) keeping the shared parent label during and after the change (D48, D49). Or consider (B) replacing the labels outright.
- A benefit: queries on the parent work at each step, which keeps the change reversible.
- A cost: 1 more label on each node.
- B benefit: a simpler final label set.
- B cost: each query that named the old label breaks at once.
- Source: graph.md [S29]; graph.md [S6] PDF §4 p. 9.

**DF9. [both]** If a change is to stay reversible, then consider (A) recording it as an elementary or composite change in an evolution log, with the strategy chosen at each resolution point. Or consider (B) recording only the final schema.
- A benefit: the log can replay or reverse the sequence, including the effects on subtypes and instances.
- A cost: a log to keep.
- B benefit: less to maintain.
- B cost: a reverse change cannot restore subconcepts that a deletion moved or removed.
- Source: graph.md [S13] PDF §2.1 p. 4–5, §2.2 p. 8.

## Warning signs

| Signal in the running system | What it suggests | Read again |
|---|---|---|
| Traversal latency grows faster than the data | Generic relationship types, value filters on properties, or dense nodes | D1, D2, D6, D8 |
| 1 node has orders of magnitude more relationships than its peers | A hub that gains 1 edge per event | D8, DT6 |
| The number of relationship types grows with time (`ACTED_IN_1995`, `ACTED_IN_1996`) | Data is stored in type names | D7, D2 |
| The same real entity appears as 2 nodes after an import, or 2 entities merged into 1 | Weak or missing keys | D18, D19, D20, D22, DT1 |
| Orders or other child records without a parent | No participation constraint | D25, DT5 |
| A graph type change fails on existing data | Data was not cleaned, or a strict type was set too early | D34, D35 |
| Schema discovery shows clusters that the declared schema does not have | Descriptive parts have outgrown the schema | D31, D33, D36 |
| A type has no instances, or its cluster shrinks over several runs | A candidate for removal | D47, DF6 |
| A type has only 1 subtype, or more than about a dozen | The hierarchy needs a merge or a new layer | D30 |
| A type has many instances and a property that splits them into groups | A candidate for a split | D48, D27 |
| A concept has not been read by any query for a long time | A candidate for deprecation | D44, D47 |
| Queries return retracted or disputed claims as facts | Reified data is read as asserted | D15 |
| A tenant sees another tenant's data | A missing tenant filter or a default-graph query | D55, D57, D58 |
| SHACL results change when inference is turned on or off | Shapes target inferred types | D41 |
| A validator gives different results from another on the same data | Recursive shapes with negation | D42 |
| Importers of the vocabulary break after a release | Removal without deprecation or version annotations | D43, D44 |
| Many queries repeat 4 reification triple patterns | Standard reification is used for context | D13 |
| An `ALTER` silently stops enforcing a property | A partial type definition | D35, DF5 |

Sources for the signals: unused, single-subtype, many-subtype, large and unread types come from the ontology refinement heuristics in graph.md [S13] PDF §2.3 p. 8–9. Shrinking clusters come from graph.md [S8]. The other signals restate the failure of the statement they point to.

## Worked example

A training company builds a course-recommendation application for its client companies.

### Interview answers

| Question | Answer | Statements triggered |
|---|---|---|
| Q1 | "We recommend courses that fill a learner's missing skills, and follow prerequisite chains to any depth. Managers ask which teams lack a skill." | F5, D3, D6 |
| Q4 | "An enrolment has a start date, a status and a score. A learner can retake a course." | D11, D9 |
| Q3 | "Employees arrive with an HR id. Contractors have only an email address." | D18, D19 |
| Q5 and Q11 | "The course catalogue is stable. The skills taxonomy changes each month, and its 3 kinds of skill share most fields." | D31, D27, D29 |
| Q6 | "We have 40 client companies. Most are small. 1 bank requires its own environment." | D55, D56, D58 |
| Q7 | "200,000 learners, 2,000 courses, 5 million enrolments over 3 years. Managers filter enrolments by quarter." | D2, D8, DT6 |

### Choices

1. F5: prerequisite chains of open depth and skill gaps fit a labeled property graph.
2. D6: specific types `REQUIRES`, `TEACHES`, `HAS_SKILL`, `ENROLLED`, not a generic `RELATED_TO`.
3. D11 and D9 (option C): an `Enrolment` node for each attempt, so a retake is a second node with its own status and score.
4. D18 and D19: an opaque `personId` as IDENTIFIER. `hrId` is EXCLUSIVE only, because contractors do not have one. `email` is EXCLUSIVE MANDATORY.
5. D31 (option A), D27 and D29: a LOOSE graph type. The course types are closed. The skill types are OPEN under 1 parent `Skill` label that holds the key and the `TEACHES` edge, so a new kind of skill is an expansive change.
6. D2 (option A): a `Quarter` node per quarter, so a manager's filter starts at 1 quarter and traverses to its enrolments. D8: an average course has about 2,500 enrolments. That is not a hub yet, so the model keeps direct `IN_COURSE` edges, and DT6 checks the largest courses before launch.
7. D55 (option A), D56 (option B) and D58: a pool with a `tenantId` property on every node and edge, filtered in 1 query layer. The bank gets a silo with the same graph type.

### Resulting model

PG-Schema style sketch (graph.md [S1] PDF §4.1, §4.4):

```
CREATE GRAPH TYPE learningGraph LOOSE {
  (personType: Person {personId STRING, email STRING, OPTIONAL hrId STRING,
                       name STRING, tenantId STRING}),
  (courseType: Course {courseId STRING, title STRING, tenantId STRING}),
  ABSTRACT (skillType: Skill OPEN {skillId STRING, name STRING, tenantId STRING, OPEN}),
  (technicalType: skillType & Technical),
  (softType: skillType & Soft),
  (complianceType: skillType & Compliance),
  (enrolmentType: Enrolment {status STRING, OPTIONAL score INT, tenantId STRING}),
  (quarterType: Quarter {year INT, quarter INT}),

  (:personType)-[enrolledType: ENROLLED]->(:enrolmentType),
  (:enrolmentType)-[inCourseType: IN_COURSE]->(:courseType),
  (:enrolmentType)-[startedType: STARTED_IN]->(:quarterType),
  (:courseType)-[requiresType: REQUIRES]->(:courseType),
  (:courseType)-[teachesType: TEACHES]->(:skillType),
  (:personType)-[hasSkillType: HAS_SKILL {level INT}]->(:skillType),

  FOR (x:personType) EXCLUSIVE MANDATORY SINGLETON x.personId,
  FOR (x:personType) EXCLUSIVE MANDATORY x.email,
  FOR (x:personType) EXCLUSIVE x.hrId,
  FOR (x:courseType) EXCLUSIVE MANDATORY SINGLETON x.courseId,
  FOR (x:skillType)  EXCLUSIVE MANDATORY SINGLETON x.skillId,
  FOR (x:enrolmentType) MANDATORY y WITHIN (y:personType)-[:enrolledType]->(x)
}
```

What the model leaves open: tenant ids are not part of the keys, so 2 tenants can share a `courseId` only in separate silos. If shared catalogue courses appear, read D21 and D24 again (inference).

## Open choices

| Id | Point | Side A, and the condition that favors it | Side B, and the condition that favors it |
|---|---|---|---|
| O1 | Is a declared schema needed for a property graph? | No: AWS presents "no explicit schema" as a key strength of LPGs (graph.md [S28]). Favored for a single application in its prototype stage. | Yes: PG-Schema lists unmet schema requirements, Bonifati et al. report production needs in insurance, pharmaceuticals and GDPR, and Neo4j now ships graph types (graph.md [S1][S6][S26]). Favored when bad data has a high cost or the model is mature. |
| O2 | Open or closed world | Open world: missing data is unknown (graph.md [S5] PDF §3.1.1 p. 13). Favored for incomplete data shared across sources. | Closed shapes: SHACL `sh:closed` and ShEx `CLOSED` reject unlisted properties (graph.md [S9][S10]). Favored where an application needs complete records. The Local Closed World Assumption sits between them. |
| O3 | Context on an edge in RDF | Named graphs are the most flexible (graph.md [S5] PDF §3.3.3 p. 22). Favored for context on batches of triples or several context groups on 1 triple. | RDF-star is more compact, and each occurrence of 1 quoted triple denotes the same thing (graph.md [S19][S18]). Favored for 1 annotation set per triple. |
| O4 | Is a quoted (embedded) triple asserted? | RDF*: yes, an embedded triple is asserted (graph.md [S18], the obsolete version). Applies to engines built on the 2014 proposal. | RDF-star: no, unless the triple also appears alone (graph.md [S19]; graph.md [S18] PDF p. 1). Applies to engines that follow the 2021 report. |
| O5 | A date that queries filter on | A separate node or relationship (graph.md [S22]). Favored for range queries across many periods. | The date in the relationship type, `ACTED_IN_1995` (graph.md [S24]). Favored only for queries on 1 period with few periods in total (inference). |
| O6 | Who owns schema change | A dedicated team, as in relational practice. Favored for a vocabulary shared by several teams (inference). | The application team: in graph projects the schema follows the application (graph.md [S6] PDF §1 p. 3). Favored for a graph that serves 1 application. |
| O7 | Is ontology evolution a kind of schema evolution? | Yes: database work separates versioning from evolution in place. Favored when all consumers are known and deploy together (inference). | No: ontologies have explicit semantics and unknown importers, so evolution is harder (graph.md [S12]). Favored for a published vocabulary; use D43 and D44. |
