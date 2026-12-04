# 04: Research NoSQL schema evolution and data versioning

<!-- horch-ticket: 1 -->
**Persona:** primary `researcher`, fallback `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/research/schema-design/nosql-evolution.md`

## Goal

Write a cited research report at `docs/research/schema-design/nosql-evolution.md`.
The report names the best published techniques to design data schemas that grow and contract as the product evolves.

## Scope

NoSQL databases and serialized data. How a schema changes over time when the store does not enforce it:
- Schema evolution in NoSQL stores: Scherzinger, Klettke, Störl and colleagues (Darwin; lazy, eager and hybrid migration; papers at EDBT, CIKM, BTW, ICDE 2019-2023).
- Schema inference and extraction from JSON data (Klettke et al. 2015; Baazizi et al.; Ruiz et al.).
- Version fields in each document, read-repair, and lazy migration on read.
- Schema compatibility rules in serialization formats: Avro, Protocol Buffers, Thrift, and schema registries (Confluent). Backward, forward and full compatibility.
- Kleppmann, "Designing Data-Intensive Applications", chapter 4 (encoding and evolution).
- Event sourcing and event schema change: upcasting, weak schema, copy-transform (Overeem, Spoor, Jansen, Brinkkemper, "The dark side of event sourcing", 2017 and later).
- Data contracts and schema governance in data platforms.
- Removal of fields safely in a store with no enforced schema.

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

- `docs/research/schema-design/nosql-evolution.md` exists and has the 6 sections of the layout.
- The Bibliography has at least 15 sources, and at least 6 are tier 1, 2 or 3.
- Each Scope topic has at least 1 technique or 1 finding, or the line "no source found".
