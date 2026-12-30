# Evidence notes

## Format

Each `evidence-<n>.md` has this shape, whether you or a helper writes it. Create
it with the first batch of sources, and give every source that you opened a row:

```markdown
# Evidence <n>: <task>
Date: <YYYY-MM-DD>

## Searches
| Round | Date | Service | Exact query | Filters and order | Total | Looked at | Sources kept |
|---|---|---|---|---|---|---|---|

## Evidence
| No. | Source, date | Link | Main statement | Origin | Trust |
|---|---|---|---|---|---|
| 1 | ... | ... | ... | original / second-hand / self | high / medium / low |

## Findings
<Statement> [<label>] (<confidence>) [1][3]
Estimate: <who> puts <value> on <thing> [<label>] (<confidence>) [5]
Deduction: <conclusion>, from [2] and [4] [inferred] (<confidence>)
Unresolved: <point>, because <reason> [<unverified or blocked>]

## Question states
| ID | State (answered / stuck / needs more work) | Reason |

## Sources
1. <Name>, <date>. <link>

## Coverage
Checked: ...
Still unsure: ...
Could not do: ...
Rejected sources: <link and reason>
```

## Rules

- Save the rows and findings after each batch of sources, at the latest before the
  draft. A session that stops loses the notes that are not saved. The draft uses
  only what this file holds.
- Quote the passage or the number that carries a finding, so that the citation
  check can find it.
- Count origins, not sources. 10 articles that repeat 1 study are 1 origin. Stop
  by the rule "When a question has enough evidence" in `searching.md`, and never
  pad the table with weak pages. If an answer has only 1 origin, say so under
  Coverage.
- A source's number is fixed once given. If you reject source 3, keep the number
  retired and do not renumber the others.
- The Evidence table and the Sources list hold the same numbers.
- Every row has a link that works for any reader, and you have opened it.
- Origin `original` means first-hand work or data. `second-hand` means a report on
  the work of others. `self` means a party that describes its own work or product.
- Trust `high`, `medium` or `low` says how well the source backs its own main
  statement. Use the trust scale of `source-matrix`:
  `horch skills read source-matrix references/templates.md`.
- `Total` is the number that the index reports. `Sources kept` holds their numbers in
  the Evidence table, or their ids. Log a search with 0 results too. A second person
  must be able to repeat a search from its row.
- Note when you read only an abstract or metadata.
- Keep what a source says apart from what you conclude from it.
- When sources disagree, record both sides with their numbers.

## Label and confidence of a finding

`<label>` is a status label of `research-ground-rules`, and it says what you
checked: `verified` when you opened the source and quote the passage or the
number, `inferred` for your own conclusion, `unverified` with no check, and
`blocked` when a fault stopped the check.

`<confidence>` says how strong the evidence is. The last column is the class that
the `researcher` teammate uses for the same case:

| Confidence | Use it when | Class |
|---|---|---|
| `high` | 2 or more independent origins agree, none contradicts them, and at least 2 of them have high trust | `Well-established` |
| `medium` | 2 or more independent origins agree and none contradicts them, with a limit in sample, method or age | `Well-established` |
| `low` | 1 origin, however good it is | `Single-study only` |
| `low` | Several origins, all early, speculative or weakly measured | `Well-established`, with the weakness beside it |
| 1 level for each side | Independent origins disagree | `Contested` |
| none | The question matters, and you found no source | `Evidence gap` |

An official record of its own subject, such as the text of a law or the release
notes of a version, is not a study. 1 such origin can carry `high` for what it says.

Mark a statement `Estimate:` for a calculated or guessed value, `Projection:` for a
statement about the future, and `Opinion:` for a judgment. The mark stays in the
report, also when the source is excellent.

## Machine learning recipes

Use this extra section when the request is about training, tuning, reproducing
or benchmarking a model. Order the recipes by how feasible they are for the
requester and how strong their results are, and explain the order.

```markdown
## Recipes
### 1. <name>
Source and date: [n], <date>
Reported score: <metric, value, test set>
Data and licence: <dataset, size, licence>
Dataset access: <checked: access and format, how> or <not checked>
Training settings: <base model, training objective (loss), optimizer, learning rate, learning-rate schedule, batch size, steps, other>
Hardware: <type, memory, time>
Implementation: <link to code or model page>
Check state: <source read / confirmed by a second source / not checked>, <what was checked>
```

- Write "not reported" for a value that the source omits.
- Call a dataset usable only after you looked at both how to get it and what
  format it has. Otherwise state that this check is missing.
- A score copied from a paper is a reported score, not one that you reproduced.
