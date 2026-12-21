# Map: bm25

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Write the golden query set, freeze the old ranking and split the skill graph tests](01.md) |  | 1 |
| 09 | [Mutation tests of the graph inputs and the graph assembly, and the parse fault](09.md) | 01 | 2 |
| 10 | [Mutation tests of the skill graph validator](10.md) | 01 | 2 |
| 11 | [Mutation tests of the gap report and the skill graph telemetry queries](11.md) | 01 | 2 |
| 12 | [Mutation tests of the renderers, the step report and the skill load record](12.md) | 01 | 2 |
| 02 | [Split the search file into units and rank skills and teammates with BM25](02.md) | 01, 09, 12 | 3 |
| 04 | [Mark teammates eligible or related and add horch teammates search](04.md) | 02 | 4 |
| 05 | [Make the LOAD FIRST confident match relative to the next hit](05.md) | 02 | 4 |
| 03 | [Fold word endings, expand synonyms and validate the synonym file](03.md) | 04, 10 | 5 |
| 07 | [Check that every skill and teammate is findable, with a baseline that only shrinks](07.md) | 03, 04, 10, 11 | 6 |
| 06 | [Name the search in the orchestrator briefing and execpolicy, and write the docs](06.md) | 03, 05, 07 | 7 |
| 08 | [Add the /validate-teammate and /validate-skill project skills](08.md) | 06, 07 | 8 |
