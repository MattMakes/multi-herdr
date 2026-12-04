# Warning signs

Notation: `[LPG]`, `[RDF]` or `[both]` names the graph variant. `[G-S<n>]`, `[N-S<n>]`, `[R-S<n>]` and `[SYN]` are sources in `sources.md`. "PDF" adds the section and page the guidance was read from. `(inference)` marks a statement that no source states.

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

Sources for the signals: unused, single-subtype, many-subtype, large and unread types come from the ontology refinement heuristics in [G-S13] PDF §2.3 p. 8–9. Shrinking clusters come from [G-S8]. The other signals restate the failure of the statement they point to.
