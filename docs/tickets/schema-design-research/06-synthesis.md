# 06: Write the cross-paradigm synthesis of schema design for change

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `researcher` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/research/schema-design/README.md`

## Goal

Write `docs/research/schema-design/README.md`.
It combines the 5 reports into 1 guide to design schemas that grow and contract with the product.

## Inputs

Read these 5 files first. They are on the run branch.
- `docs/research/schema-design/relational-design.md`
- `docs/research/schema-design/relational-evolution.md`
- `docs/research/schema-design/nosql-design.md`
- `docs/research/schema-design/nosql-evolution.md`
- `docs/research/schema-design/graph.md`

## Steps

1. Read the 5 reports in full.
2. Write `## Summary`: 15 lines or fewer, for an engineer who reads only this section.
3. Write `## Principles that hold across all 3 paradigms`. Give each principle its evidence from at least 2 reports.
4. Write `## Choosing a paradigm and a layout`: a decision table by access pattern, change rate and consistency need.
5. Write `## Change playbooks`: 1 table per paradigm. Rows: add field, rename field, remove field, split entity, merge entities, add relation, remove relation. Columns: steps, tools, risk.
6. Write `## Top 10 reading list`: the 10 most useful sources across all reports, with 1 line on why each matters.
7. Write `## Gaps and disputes`: points the reports do not settle.
8. Write `## Reports`: a link to each of the 5 reports.
9. Cite sources as `<report file> [S<n>]`, so a reader can find the source in that report.
10. Commit the file.

## Out of scope

- Do not edit the 5 reports. If a report has an error, name it in `## Gaps and disputes`.
- Do not add new web research, except to settle a dispute in 3 sources or fewer.

## Done when

- `docs/research/schema-design/README.md` has the 7 sections above.
- Each principle cites at least 2 reports.
- Each link in `## Reports` resolves to a file on the run branch.
