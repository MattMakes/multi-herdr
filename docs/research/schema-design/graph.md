# Schema design and evolution for graph databases

Scope: labeled property graphs (Neo4j, Neptune, TigerGraph, Memgraph) and RDF triple stores.
"Growth" means adding entities, attributes, relations, access patterns or tenants.
"Contraction" means deprecating, removing, merging or splitting them without downtime or data loss.

## Summary

1. **Graduated schema strictness.** Declare a graph type, but choose per part how strict it is: open or closed element types, and loose or strict validation of the whole graph [S1][S25][S26][S27]. This is the main tool for growth without breakage.
2. **Descriptive-to-prescriptive maturity with propagated rewrites.** Let new parts of the model follow the data, and lock mature parts. Express each change as a graph rewrite that the system propagates between schema and data [S6][S7].
3. **Keys with explicit modes.** Use PG-Keys modes (EXCLUSIVE, MANDATORY, SINGLETON) and GQL key labels so identity survives merges, splits and imports [S2][S1][S29].
4. **Intermediate nodes and reification for facts about relations.** Promote a relation to a node when it needs its own properties, context or more than 2 participants [S21][S5][S19].
5. **Versioned vocabularies with explicit change strategies.** Version ontologies with version IRIs and compatibility annotations, deprecate before removal, and pick a documented strategy for each change that has more than one consistent result [S11][S13][S12].

## Techniques

Each technique has 5 parts: what it is, when to use it, growth, contraction and costs.

### T1. Graph types with open/closed element types and loose/strict validation

- **What it is.** A graph type lists node types, edge types and constraints. PG-Schema separates 2 controls. An element type is *closed* by default or *OPEN* (allows extra labels and properties; OPEN applies to labels and properties independently). A graph type is *STRICT* (every node and edge must match at least 1 declared type) or *LOOSE* (validation types as many elements as it can and accepts the rest) [S1, §4.1]. PG-Schema states requirement R7: "Schemas must allow defining node, edge, and content types with a finely-grained degree of flexibility in the face of evolving data" [S1, §2]. GQL (ISO/IEC 39075:2024) defines graph types with node types, edge types and key labels [S3][S29]. Neo4j implements open graph types with `ALTER CURRENT GRAPH TYPE` [S25][S26]. An earlier Neo4j design note describes "sealed" graph types (closed, as in SQL) and unsealed "open graphs" that can be extended [S27].
- **When to use it.** Use it when part of the model is stable and part still changes. PG-Schema targets "the full range between schema-first and schema-later" [S1, §2].
- **Growth.** A new property on an OPEN type, or a new label on a LOOSE graph, needs no schema change. The schema can then catch up by declaring the new element formally.
- **Contraction.** Make a type OPEN or the graph LOOSE first, so data that no longer matches still validates during the migration. Then remove the old type. In Neo4j, `DROP` stops enforcement and keeps the existing data [S25].
- **Costs.** Open and loose types catch fewer errors. A loose graph type cannot require that a given element type is present [S1, §4.1]. In Neo4j, setting a graph type on a populated database fails if any existing data conflicts, so data must be cleaned first [S26]. `SET` replaces all earlier graph types and constraints [S26]. GQL v1 has limited schema support, and PG-Schema is a proposal for a later GQL version [S1, abstract].

### T2. Descriptive-to-prescriptive schema maturity

- **What it is.** A *descriptive* schema reflects the data and changes when the data changes. A *prescriptive* schema constrains the data. Bonifati et al. argue that these are 2 ends of a spectrum, that different parts of one schema mature at different rates, and that mature node and edge types can be marked final [S6, §1, §4].
- **When to use it.** Use it in a product where a new feature (their example: a beta recommendation system) sits next to a stable core (shopping cart and orders) [S6, §1].
- **Growth.** New features start descriptive: the team writes data, and the schema is derived from it. Emergent-schema discovery (T12) helps here.
- **Contraction.** Prescriptive parts change "from schema to data": the user changes the schema and the system propagates the change to the instances [S6, §4].
- **Costs.** Someone must decide when a part becomes prescriptive. Two-way propagation is "the challenging part for a system" [S6, §4]. Few products automate it. Neo4j graph types (T1) give the prescriptive end only.

### T3. Keys with explicit modes

- **What it is.** PG-Keys defines a key by a scope (which nodes or edges), a key expression and a mode. EXCLUSIVE: no 2 objects share a key value. MANDATORY: each object has a key value. SINGLETON: each object has at most 1 key value. All 3 together are IDENTIFIER [S2]. Keys apply to nodes, edges and properties [S2, abstract]. GQL uses a *key label* that identifies each node type, and key constraints (`REQUIRE n.id IS KEY`) that can target a whole type hierarchy [S29].
- **When to use it.** Use it for every entity that other systems reference, that is merged from many sources, or that may be split or merged later.
- **Growth.** A weaker mode lets a new source join before its data is complete. For example, EXCLUSIVE without MANDATORY lets new nodes arrive without the key [S2]. A key on a parent label covers new subtypes with no change [S29].
- **Contraction.** A stable key is the join condition for a merge or split. Without it, the merge cannot decide which nodes are the same.
- **Costs.** Key properties must be NOT NULL in every targeted type in GQL [S29]. System support differs: some systems offer unique, mandatory and single-valued as separate constraints [S2].

### T4. Type hierarchies with multiple labels, implied labels and abstract types

- **What it is.** A node can carry several labels. GQL and Neo4j use `=>` to say that one label implies others, for example `(:University => :Organization)` [S29][S25]. GQL allows ABSTRACT node types that hold shared properties, and edge type families that share a key label across different endpoint types [S29]. PG-Schema supports multi-inheritance with `&` [S1, §4.1].
- **When to use it.** Use it when one entity plays several roles, or when a generic concept has specific kinds.
- **Growth.** Add a subtype under an existing parent label. Queries on the parent label still match all subtypes. Edges declared on the parent (`(<:Message)-[:hasTag]->(:Tag)`) cover the new subtype [S29].
- **Contraction.** A label can be removed from some nodes while the parent label stays, so queries on the parent keep working. Bonifati et al. name *Union/Join* (for example Post and Comment become Message) and *Partitioning/Split* as the matching schema operations [S6, §4].
- **Costs.** In GQL, all properties with the same name in a graph type must have the same value type, except for nullability [S29]. In Neo4j, an implied label cannot also be an identifying label [S26].

### T5. Query-driven choice of node, relationship or property

- **What it is.** Nouns become nodes and verbs become relationships. Use a relationship property when you need to know *how* 2 nodes relate [S23]. Start from the questions the model must answer, and test each candidate model with real queries [S22]. Neo4j's main example: a date that queries filter by range should not stay "a property on a node", but become a separate node or relationship [S22].
- **When to use it.** Use it for each new access pattern.
- **Growth.** A new access pattern can need a property promoted to a node, or a new relationship. Neo4j calls the model "flexible and easy to change" and refactors it with Cypher updates [S22].
- **Contraction.** The reverse refactor (a node back to a property) uses the same Cypher tools. No source documents it as a procedure (no source found).
- **Costs.** No single model suits every query [S22]. Performance problems from a poor model grow with the data and can hide in small test sets [S22].

### T6. Intermediate nodes, reification and edge context

- **What it is.** Neo4j does not support relationships between more than 2 nodes, so an intermediary node stands in for them [S21]. In RDF, Hogan et al. compare standard reification, n-ary relations, singleton properties, named graphs, property-graph edge attributes and RDF-star [S5, §3.3]. RDF-star adds quoted triples and an annotation syntax [S19].
- **When to use it.** Use it when a relation needs a lot of its own data (an employment with role, company and dates), when nodes share context, or when a value would repeat on many relationships [S21]. Neo4j notes that the need is "rarely obvious at the start" and often appears during refactoring [S21].
- **Growth.** Context (time, provenance, confidence) can be added to an intermediate node without changing its neighbours.
- **Contraction.** An intermediate node that is no longer needed can be collapsed back into a relationship with properties.
- **Costs.** Each query traverses 1 more hop. Hogan et al. call named graphs the most flexible option and RDF-star the least, because RDF-star cannot attach different groups of context values to one edge without an extra node [S5, §3.3.3]. A reified edge does not assert the edge it reifies [S5, §3.3.2]. A quoted triple is not asserted unless it also appears alone [S19].

### T7. Specific relationship types

- **What it is.** Use specific relationship types (`ACTED_IN`, `DIRECTED`) instead of a generic `CONNECTED_TO`, so the database traverses only relevant relationships [S23]. Neo4j calls relationship design "arguably the most critical factors in graph performance" [S23].
- **When to use it.** Use it for every relationship that queries filter on.
- **Growth.** A new relationship type does not affect queries on existing types.
- **Contraction.** A type can be renamed or split with a Cypher `MATCH ... CREATE ... DELETE`. During the change, queries must read both the old and the new type (see the playbook).
- **Costs.** Very fine types (`ACTED_IN_1995` [S24]) multiply the number of types and push data into type names. GQL edge type families allow 1 key label across several endpoint pairs, which limits the number of types [S29].

### T8. Change as graph rewriting with propagation

- **What it is.** Bonifati et al. model each schema change as a graph rewriting rule. A *restrictive* rule deletes or clones. An *expansive* rule adds or merges [S6, §5]. An expansive rewrite of the schema, or a restrictive rewrite of the data, needs no propagation. A restrictive rewrite of the schema propagates to the data: nodes mapped to a deleted schema node are deleted, and nodes mapped to a cloned schema node are cloned. An expansive rewrite of the data propagates to the schema [S6, §5.2]. GRAFT (to appear in PVLDB 2026) builds reusable meta-transformations from atomic edits and searches a meta-graph of schemas for a transformation sequence to a target schema [S7]. Neo4j's refactoring tutorial applies such changes as Cypher statements: turn a repeated `languages` list into `Language` nodes, then remove the old property [S24].
- **When to use it.** Use it for each change to a mature (prescriptive) part of the schema.
- **Growth.** Expansive schema changes (add a type, add a property) are safe by construction: existing data still matches [S6, §5.2].
- **Contraction.** Restrictive schema changes (delete, split) have a computed, canonical effect on the data, so the team can review the impact before it runs [S6, §5.2].
- **Costs.** GRAFT reaches the exact target schema "on most datasets", not all [S7, abstract]. The ReGraph prototype is research code [S6]. A merge in the data can change the type of nodes that the rewrite did not touch [S6, §5.2].

### T9. Semantic schema plus validating shapes (RDF)

- **What it is.** A *semantic* schema (RDFS, OWL) defines meaning through subclass, subproperty, domain and range, and usually works under the Open World Assumption: a missing edge does not mean that the fact is false [S5, §3.1.1]. A *validating* schema uses shapes (SHACL, ShEx) to check data [S5, §3.1.2]. SHACL has closed shapes (`sh:closed`, with `sh:ignoredProperties`), severities (`sh:Violation`, `sh:Warning`, `sh:Info`) and `sh:deactivated` [S9]. ShEx has `CLOSED` and `EXTRA` [S10].
- **When to use it.** Use RDFS/OWL for shared meaning and inference across sources. Use shapes for application data-quality rules. Hogan et al. describe the Local Closed World Assumption as a compromise in which only some parts are assumed complete [S5, §3.1.1].
- **Growth.** Under the open-world assumption, new properties and classes do not break existing data. Open shapes accept extra properties.
- **Contraction.** Lower a shape's severity to `sh:Warning` during a migration, then deactivate it, then delete it [S9]. Severity does not change validation, it only labels the results [S9].
- **Costs.** Closed shapes reject every new property until the shape is updated. Recursion with negation in shapes can cause paradoxes, and several semantics exist [S5, §3.1.2]. SHACL does not require RDFS inference, so validation results depend on whether entailments are present [S9].

### T10. Ontology versioning metadata

- **What it is.** OWL 2 gives each ontology version its own version IRI. The ontology IRI resolves to the current version [S11, §3.1, §3.3]. Annotations `owl:priorVersion`, `owl:backwardCompatibleWith` and `owl:incompatibleWith` link versions. `owl:deprecated true` marks a term as deprecated [S11, §3.5, §5.5].
- **When to use it.** Use it for any vocabulary that other teams or systems import.
- **Growth.** A new version that only adds terms declares `owl:backwardCompatibleWith` the prior version.
- **Contraction.** Deprecate a term first, then remove it in a later version marked `owl:incompatibleWith`. An import closure should not contain an ontology that is marked incompatible with another version in it [S11, §3.4].
- **Costs.** These annotations are declarations. Nothing checks that "backward compatible" is true. Noy and Klein argue that ontology evolution is harder than schema evolution, because ontologies have explicit semantics and are reused by parties that the author does not know [S12, abstract].

### T11. Explicit evolution strategies and change logs

- **What it is.** Stojanovic et al. define an ontology evolution process with phases for change representation, semantics of change, change propagation, change implementation and validation [S13, §2]. Elementary changes (add concept, delete subconcept relation) combine into composite changes that state intent, for example "create a common superconcept" [S13, §2.1]. A change can have several consistent results. Each branch point is a *resolution point*. For a concept deletion, the resolution points include what to do with orphan subconcepts (attach to the parent, attach to the root, or delete), with properties whose domain or range is the concept, and with its instances [S13, §3.1]. An *evolution strategy* fixes 1 answer for each resolution point [S13, §3]. Zablith et al. survey ontology evolution as a process and review methods for each stage [S14, abstract].
- **When to use it.** Use it for every contraction (delete, merge, split), because these are the changes with several possible results.
- **Growth.** Composite changes keep the intent of an addition, so the change log reads as the domain change, not a list of edits.
- **Contraction.** The chosen strategy makes deletion predictable. Most tools offer only 1 resolution, usually the simplest, such as deleting all subconcepts with the concept [S13, §3].
- **Costs.** The team must design and document strategies. The cited process was built for ontologies, and no source found applies it to property-graph products directly.

### T12. Emergent schema discovery

- **What it is.** An *emergent* schema is extracted from the data, often as a quotient graph [S5, §3.1.3]. DiscoPG clusters nodes by labels and properties to find the typing hierarchy of a property graph, and shows which schema parts change when the graph changes [S8].
- **When to use it.** Use it on descriptive parts of the schema (T2), and to audit drift between the declared schema and the data.
- **Growth.** New kinds of nodes appear as new clusters, so the team sees them before it declares them.
- **Contraction.** Types that no data uses any more show up as empty or shrinking clusters, which marks them for removal.
- **Costs.** The result is a statistical estimate. It needs human review before it becomes prescriptive.

### T13. Tenant partitioning inside one graph

- **What it is.** Owens et al. (AWS) list silo (cluster per tenant), pool (shared cluster) and hybrid models for Neptune. For property graphs in a pool they give 3 options: a tenant-ID property on every node and edge (Gremlin `PartitionStrategy`), a tenant prefix on labels, or an extra tenant label on every node. For RDF they recommend 1 named graph per tenant [S28].
- **When to use it.** Use a pool for many small tenants and a silo for compliance or noisy-neighbour needs. Use hybrid for tiered plans [S28].
- **Growth.** A new tenant in a pool needs no new infrastructure. A tenant can move from pool to silo when it grows.
- **Contraction.** A named graph or a tenant label gives a clean selector for deleting or exporting 1 tenant.
- **Costs.** In openCypher there is no partition library, so each query must add the tenant filter [S28]. In Neptune, a query on the RDF default graph returns triples from all named graphs, and named graphs do not stop edges across tenants [S28]. Label prefixes multiply the label count.

### T14. Relational-to-graph mapping

- **What it is.** R2RML maps relational tables to RDF with triples maps. Each triples map has 1 logical table (a table, a view, or an SQL query), 1 subject map and predicate-object maps. Foreign keys become referencing object maps with join conditions [S15]. The Direct Mapping produces RDF that mirrors the database schema and cannot be customised [S15]. For property graphs, De Virgilio et al. use the source schema and integrity constraints to build the graph and to translate conjunctive queries [S16]. Boudaoud et al. propose a direct mapping that preserves information, semantics and queries [S17].
- **When to use it.** Use it when a graph is added beside, or replaces, a relational system.
- **Growth.** An R2RML mapping can expose the relational data virtually, so new graph access patterns do not need a copy [S15].
- **Contraction.** A mapping that preserves information lets the team retire the relational source after it moves the data [S17, abstract].
- **Costs.** A direct mapping copies relational design choices (join tables, surrogate keys) into the graph. Customised mappings must be maintained beside both schemas.

## Evolution playbook

The steps combine T1 to T11. Each step names the sources it rests on. Where no source states the step, it says so.

### Add

| Item | Steps |
|---|---|
| Field (property) | 1. Add it as optional, or rely on an OPEN type [S1][S29]. 2. Backfill with batched Cypher or SPARQL updates [S22][S24]. 3. When all data has it, make it NOT NULL or MANDATORY [S2][S26]. 4. In RDF, add a property shape with `sh:Warning`, then raise it to `sh:Violation` [S9]. |
| Entity (node type) | 1. Choose a key label and a key with a mode [S2][S29]. 2. Put it under an existing parent label if one fits [S29]. 3. Add it with `ADD` (Neo4j) or as a new node type; this is an expansive change that needs no data propagation [S25][S6]. 4. In RDF, publish a new ontology version that is `owl:backwardCompatibleWith` the prior one [S11]. |
| Relation | 1. Use a specific relationship type [S23]. 2. If it needs its own data or more than 2 ends, use an intermediate node [S21]. 3. Declare the edge type with its endpoint types, or join an edge type family [S29]. |

### Change

| Item | Steps |
|---|---|
| Field | 1. Write the new field next to the old one. 2. Backfill the new field from the old one. 3. Move reads to the new field. 4. Remove the old field (see Remove). No source states this expand-and-contract order for graphs (no source found); the Neo4j refactoring tutorial follows the same shape for `languages` [S24]. |
| Field to entity | 1. `UNWIND` the values, `MERGE` a node for each, and connect it [S24]. 2. Rewrite the queries to traverse the new relationship [S24]. 3. Remove the old property [S24]. |
| Entity split or merge | 1. Confirm a stable key that works across the split [S2]. 2. Pick an evolution strategy for each resolution point (instances, edges, subtypes) [S13]. 3. Apply the change as a rewrite and review the propagated effect on the data [S6][S7]. 4. Keep the shared parent label so that queries on the parent still work [S29]. |
| Relation | 1. Create the new type next to the old one. 2. Copy with `MATCH ... CREATE`. 3. Move queries. 4. Delete the old type. No source gives this as a procedure (no source found). |

### Remove

| Item | Steps |
|---|---|
| Field | 1. Mark it deprecated (`owl:deprecated` in RDF) [S11]. 2. Make its constraint optional, or lower the shape to `sh:Warning` [S9]. 3. Remove reads, then writes. 4. Delete the values in batches. 5. Remove it from the graph type with `ALTER`, and restate the full definition [S25]. |
| Entity | 1. Choose what happens to its instances, subtypes and the edges that point to it [S13]. 2. Make the graph type LOOSE or the type OPEN during the move [S1]. 3. Move or delete the instances. 4. `DROP` the element type; Neo4j keeps existing data after a drop, so delete it explicitly [S25]. 5. In RDF, publish a version marked `owl:incompatibleWith` the prior one [S11]. |
| Relation | 1. Confirm no query depends on it. 2. Delete edges in batches. 3. Drop the edge type. 4. If an intermediate node only served this relation, delete it too [S21]. |
| Tenant | Delete its named graph, tenant label or tenant-property subgraph, or its silo cluster [S28]. |

## Anti-patterns

| Anti-pattern | Failure it causes | Source |
|---|---|---|
| Generic relationship types such as `CONNECTED_TO` | The database must traverse unrelated relationships, so queries slow down as the graph grows. | [S23] |
| Repeated values stored as properties (a `languages` list on each movie) | Duplicated data and property scans for queries that filter on the value. | [S24] |
| A hub node that gains a relationship for every event (a sender with 1 edge per email) | The node becomes very dense. Neo4j recommends fanning out through intermediate nodes. | [S21] |
| A date kept as a property when queries filter by range | Range queries must scan properties. Model it as a node or relationship. | [S22] |
| Setting a strict graph type on a populated database before cleaning the data | The command fails on the first conflicting element. | [S26] |
| `ALTER` of an element type without restating all of it | Omitted properties and implied labels silently stop being enforced. | [S25] |
| `SET` of a graph type to make a small change | It replaces all earlier graph types and constraints. | [S26] |
| One fixed resolution for deletion (always cascade to subconcepts) | Data and subtypes that should survive are deleted. | [S13] |
| Reading a reified edge or quoted triple as asserted | Queries return facts that the data does not assert. | [S5][S19] |
| Multi-tenant RDF that queries the default graph | In Neptune, the default graph returns all tenants' triples. | [S28] |
| The same property name with different value types in 2 node types | GQL rejects the graph type as invalid. | [S29] |
| Testing a model only on a small dataset | Performance problems from a poor model stay hidden until the data grows. | [S22] |

## Disputes

| Topic | Side A | Side B |
|---|---|---|
| Is a schema needed for property graphs? | AWS presents "no explicit schema" as a key differentiator of LPGs [S28]. | PG-Schema lists schema requirements that it says systems and GQL v1 do not yet meet [S1, §2]. Bonifati et al. say production systems need prescriptive schemas, and cite insurance, pharmaceutical and GDPR cases [S6, §1]. Neo4j now ships graph types [S26]. |
| Open or closed world | RDFS and OWL use the open-world assumption: missing data is unknown, not false [S5, §3.1.1]. | Shapes validate a closed view of the data: SHACL closed shapes and ShEx `CLOSED` reject unlisted properties [S9][S10]. Hogan et al. offer the Local Closed World Assumption between the two [S5, §3.1.1]. |
| Best way to attach context to an edge | Hogan et al. call named graphs the most flexible and RDF-star the least [S5, §3.3.3]. | The RDF-star report presents quoted triples as more compact than reification, and unique: the same quoted triple always denotes the same thing [S19]. Hartig and Thompson give RDF* as a fix for the usability shortcomings of standard reification [S18]. |
| Is ontology evolution a kind of schema evolution? | Database work separates versioning (keep old versions) from evolution (change in place). | Noy and Klein say that this distinction does not apply to ontologies, and that ontology evolution is harder [S12, abstract]. |
| How to model a date that queries filter on | Model it as a separate node or relationship [S22]. | Encode it in the relationship type, for example `ACTED_IN_1995` [S24]. This adds a new type for each year. |
| Who owns schema change | Relational practice gives schema change to a dedicated team. | Bonifati et al. report that in graph projects the application team owns it, and the schema follows the application [S6, §1]. |

## Bibliography

Tiers: 1 foundational papers and standards that define the model, 2 peer-reviewed papers, 3 arXiv preprints, 4 books, 5 vendor documentation and engineering blogs. Standards are placed in tier 1 because they define the data models and schema languages.

| Id | Citation | Tier | Status |
|---|---|---|---|
| S1 | Angles, R., Bonifati, A., Dumbrava, S., Fletcher, G., Green, A., Hidders, J., Li, B., Libkin, L., Marsault, V., Martens, W., Murlak, F., Plantikow, S., Savković, O., Schmidt, M., Sequeda, J., Staworko, S., Tomaszuk, D., Voigt, H., Vrgoč, D., Wu, M., Živković, D. "PG-Schema: Schemas for Property Graphs." *Proc. ACM Manag. Data* 1(2), Article 198 (SIGMOD 2023). DOI 10.1145/3589778. arXiv:2211.10962 | 2 | opened |
| S2 | Angles, R., Bonifati, A., Dumbrava, S., Fletcher, G. H. L., Hidders, J., and 12 more authors (LDBC Property Graph Schema Working Group). "PG-Keys: Keys for Property Graphs." *SIGMOD 2021*, pp. 2423–2436. DOI 10.1145/3448016.3457561. https://ldbcouncil.org/docs/papers/pg-keys.pdf | 2 | opened |
| S3 | ISO/IEC JTC 1/SC 32. "ISO/IEC 39075:2024 Information technology — Database languages — GQL." Edition 1, 2024-04. https://www.iso.org/standard/76120.html | 1 | abstract only |
| S4 | Angles, R., Arenas, M., Barceló, P., Hogan, A., Reutter, J., Vrgoč, D. "Foundations of Modern Query Languages for Graph Databases." *ACM Computing Surveys* 50(5), Article 68, 2017. DOI 10.1145/3104031. arXiv:1610.06264 | 2 | abstract only |
| S5 | Hogan, A., Blomqvist, E., Cochez, M., d'Amato, C., de Melo, G., Gutierrez, C., Labra Gayo, J. E., Kirrane, S., Neumaier, S., Polleres, A., Navigli, R., Ngonga Ngomo, A.-C., Rashid, S. M., Rula, A., Schmelzeisen, L., Sequeda, J., Staab, S., Zimmermann, A. "Knowledge Graphs." *ACM Computing Surveys* 54(4), Article 71, 2021. DOI 10.1145/3447772. arXiv:2003.02320 | 2 | opened (§1 to §3) |
| S6 | Bonifati, A., Furniss, P., Green, A., Harmer, R., Oshurko, E., Voigt, H. "Schema Validation and Evolution for Graph Databases." *ER 2019*, LNCS 11788. DOI 10.1007/978-3-030-33223-5_37. arXiv:1902.06427 | 2 | opened |
| S7 | Devillez, G., Dumbrava, S., Bonifati, A. "Transformations for Evolving Property Graph Schemas." arXiv:2609.34789, 2026. To appear in *PVLDB* 19(13). https://arxiv.org/abs/2609.34789 | 3 | abstract only |
| S8 | Bonifati, A., Dumbrava, S., Martinez, E., Ghasemi, F., Jaffré, M., Luton, P., Pickles, T. "DiscoPG: Property Graph Schema Discovery and Exploration." *PVLDB* 15(12), pp. 3654–3657, 2022. https://www.vldb.org/pvldb/vol15/p3654-bonifati.pdf | 2 | opened |
| S9 | Knublauch, H., Kontokostas, D. (eds.). "Shapes Constraint Language (SHACL)." W3C Recommendation, 20 July 2017. https://www.w3.org/TR/shacl/ | 1 | opened |
| S10 | Prud'hommeaux, E., Boneva, I., Labra Gayo, J. E., Kellogg, G. (eds.). "Shape Expressions Language 2.1." Final Community Group Report, 8 October 2019. https://shex.io/shex-semantics/ | 1 | opened |
| S11 | Motik, B., Patel-Schneider, P. F., Parsia, B. (eds.). "OWL 2 Web Ontology Language Structural Specification and Functional-Style Syntax (Second Edition)." W3C Recommendation, 11 December 2012. https://www.w3.org/TR/owl2-syntax/ | 1 | opened |
| S12 | Noy, N. F., Klein, M. "Ontology Evolution: Not the Same as Schema Evolution." *Knowledge and Information Systems* 6(4), pp. 428–440, 2004. DOI 10.1007/s10115-003-0137-2 | 2 | abstract only |
| S13 | Stojanovic, L., Maedche, A., Motik, B., Stojanovic, N. "User-Driven Ontology Evolution Management." *EKAW 2002*, LNCS 2473, pp. 285–300. DOI 10.1007/3-540-45810-7_27. https://www.cs.ox.ac.uk/people/boris.motik/pubs/smms02userdriven.pdf | 2 | opened |
| S14 | Zablith, F., Antoniou, G., d'Aquin, M., Flouris, G., Kondylakis, H., Motta, E., Plexousakis, D., Sabou, M. "Ontology evolution: a process-centric survey." *Knowledge Engineering Review* 30(1), pp. 45–75, 2015. DOI 10.1017/S0269888913000349 | 2 | abstract only |
| S15 | Das, S., Sundara, S., Cyganiak, R. (eds.). "R2RML: RDB to RDF Mapping Language." W3C Recommendation, 27 September 2012. https://www.w3.org/TR/r2rml/ | 1 | opened |
| S16 | De Virgilio, R., Maccioni, A., Torlone, R. "Converting relational to graph databases." *GRADES 2013* (SIGMOD workshop). DOI 10.1145/2484425.2484426 | 2 | abstract only |
| S17 | Boudaoud, A., Mahfoud, H., Chikh, A. "Towards a Complete Direct Mapping From Relational Databases To Property Graphs." arXiv:2210.00457, 2022 | 3 | abstract only |
| S18 | Hartig, O., Thompson, B. "Foundations of an Alternative Approach to Reification in RDF." arXiv:1406.3399, 2014 (rev. 2021) | 3 | abstract only |
| S19 | Hartig, O., Champin, P.-A., Kellogg, G., Seaborne, A. (eds.). "RDF-star and SPARQL-star." Final Community Group Report, 17 December 2021. https://w3c-cg.github.io/rdf-star/cg-spec/2021-12-17.html | 1 | opened |
| S20 | Robinson, I., Webber, J., Eifrem, E. *Graph Databases*, 2nd edition. O'Reilly Media, 2015. ISBN 9781491930885. https://www.oreilly.com/library/view/graph-databases-2nd/9781491930885/ | 4 | abstract only (publisher listing; the full text was not accessible, so no claim in this report rests on it) |
| S21 | Neo4j. "Modeling designs." Neo4j Getting Started Guide. https://neo4j.com/docs/getting-started/data-modeling/modeling-designs/ (accessed 2026-12-03) | 5 | opened |
| S22 | Neo4j. "Modeling tips." Neo4j Getting Started Guide. https://neo4j.com/docs/getting-started/data-modeling/modeling-tips/ (accessed 2026-12-03) | 5 | opened |
| S23 | Neo4j. "Tutorial: Create a graph data model." Neo4j Getting Started Guide. https://neo4j.com/docs/getting-started/data-modeling/guide-data-modeling/ (accessed 2026-12-03) | 5 | opened |
| S24 | Neo4j. "Tutorial: Refactor a graph data model." Neo4j Getting Started Guide. https://neo4j.com/docs/getting-started/data-modeling/tutorial-refactoring/ (accessed 2026-12-03) | 5 | opened |
| S25 | Neo4j. "GRAPH TYPE – Schema enforcement made easy (Preview)." Neo4j Developer Blog, 2026. https://neo4j.com/blog/developer/graph-type-schema-enforcement-made-easy-preview/ | 5 | opened |
| S26 | Neo4j. "Set graph types." Cypher Manual (Cypher 25, Neo4j 2026.02 and later). https://neo4j.com/docs/cypher-manual/current/schema/graph-types/set-graph-types/ (accessed 2026-12-03) | 5 | opened |
| S27 | Voigt, H., Selmer, P., Plantikow, S., Lindaaker, T., Furniss, P., Green, A. (Neo4j Query Languages Standards and Research team). "Introduction to GQL Schema design." LDBC Open Access External Paper OAEP-2023-02 (written 2019, published April 2023). DOI 10.54285/ldbc.EPWQ6741 | 5 | opened |
| S28 | Owens, D., Seifi, N., Gande, V. "Build multi-tenant architectures on Amazon Neptune." AWS Database Blog, 22 August 2024. https://aws.amazon.com/blogs/database/build-multi-tenant-architectures-on-amazon-neptune/ | 5 | opened |
| S29 | Microsoft. "GQL Graph Types Reference for graph in Microsoft Fabric." Microsoft Learn, updated 2026-09-17 (reviewed by S. Plantikow). https://learn.microsoft.com/fabric/graph/gql-graph-types | 5 | opened |

Source counts: 29 sources. Tiers 1 to 3: 19 (tier 1: 6, tier 2: 10, tier 3: 3). Opened: 19. Abstract only: 10.

Notes on coverage:

- TigerGraph and Memgraph: no vendor modeling guide was opened. PG-Schema compares the schema features of TigerGraph/GSQL with other systems [S1, §5]. For Memgraph, no source found.
- Amazon Neptune modeling guide: only the multi-tenant blog [S28] was opened. The Neptune well-architected modeling page returned 404. No source found for Neptune-specific node or edge modeling rules.
- ISO/IEC 39075 itself is paywalled. Its graph-type rules in this report come from [S29] and [S27].
