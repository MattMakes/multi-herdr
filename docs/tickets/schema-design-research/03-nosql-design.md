# 03: Research NoSQL schema design for document, key-value and wide-column stores

<!-- horch-ticket: 1 -->
**Persona:** primary `researcher`, fallback `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/research/schema-design/nosql-design.md`

## Goal

Write a cited research report at `docs/research/schema-design/nosql-design.md`.
The report names the best published techniques to design data schemas that grow and contract as the product evolves.

## Scope

NoSQL databases: document (MongoDB, Couchbase, Firestore), key-value (DynamoDB, Redis) and wide-column (Cassandra, Bigtable, HBase). Design of the schema itself:
- Aggregate-oriented design (Fowler and Sadalage, "NoSQL Distilled"; Domain-Driven Design aggregates, Evans).
- Query-first modeling for Cassandra (Chebotko, Kashlev, Lu, 2015, Big Data Congress).
- Single-table design for DynamoDB (Rick Houlihan re:Invent talks, Alex DeBrie "The DynamoDB Book", AWS docs), and its critics.
- MongoDB schema design patterns (polymorphic, attribute, bucket, outlier, subset, extended reference, computed, schema versioning pattern).
- Embed against reference, denormalization, and the cost of update anomalies.
- Bigtable row key design (Chang et al., OSDI 2006) and hot-spot avoidance.
- Academic work on NoSQL schema design and its methods (for example, de Lima and Mello; Mior et al. NoSE, VLDB 2017; surveys on arXiv).
- JSON Schema and validators as optional schema on top of a schemaless store.

## Research rules

- Use WebSearch and WebFetch. Open each source before you cite it.
- Prefer these source tiers, in this order:
  1. Foundational papers (for example Codd 1970).
  2. Peer-reviewed papers (VLDB, SIGMOD, ICDE, EDBT, ER, CIKM, journals).
  3. arXiv preprints.
  4. Books by recognized authors.
  5. Engineering blogs of companies that run the technique in production, and vendor documentation.
- Do not cite content farms, SEO listicles or unsigned posts.
- Find at least 15 sources. At least 6 sources are tier 1, 2 or 3.
- Give each source a full citation: authors, title, venue, year, and a DOI or URL.
- Mark each source `opened` (you read it) or `abstract only`.
- Do not invent a citation. If you cannot find a source for a claim, write "no source found".
- Each technique entry has 5 parts: what it is, when to use it, how it supports growth, how it supports contraction, and its costs.
- "Growth" means: add entities, attributes, relations, access patterns or tenants. "Contraction" means: deprecate, remove, merge or split them without downtime or data loss.
- Write in plain English. Use tables where they help.

## Report layout

1. `## Summary`: 10 lines or fewer. Name the 5 most important techniques.
2. `## Techniques`: 1 subsection per technique, with the 5 parts above and the source ids.
3. `## Evolution playbook`: step lists to add, change and remove a field, an entity and a relation.
4. `## Anti-patterns`: each with the failure it causes and a source.
5. `## Disputes`: points where sources disagree, with both sides.
6. `## Bibliography`: numbered `[S1]`, `[S2]` ..., with tier and `opened` or `abstract only`.

## Out of scope

- Do not edit any file outside the Own path.
- Do not write code, benchmarks or migrations.
- Do not research vendor pricing or product comparisons.

## Steps

1. Search for sources on each topic in the Scope list. Record each source as you open it.
2. Group the findings into techniques. Give each technique its 5 parts.
3. Write the report in the layout above.
4. Check that each `[S<n>]` id in the text exists in the Bibliography.
5. Commit the report.

## Done when

- `docs/research/schema-design/nosql-design.md` exists and has the 6 sections of the layout.
- The Bibliography has at least 15 sources, and at least 6 are tier 1, 2 or 3.
- Each Scope topic has at least 1 technique or 1 finding, or the line "no source found".
