# Evidence notes

## Format

Each `evidence-<n>.md` has this shape, whether you or a helper writes it. Create
it with its headings when you open the first source, and add each finding as soon
as you have its source:

```markdown
# Evidence <n>: <task>
Date: <YYYY-MM-DD>

## Searches
| Round | Service | Exact query | Useful results |

## Evidence
| No. | Source, date | Link | Main statement | Origin | Confidence |
|---|---|---|---|---|---|
| 1 | ... | ... | ... | original / second-hand / self | high / medium / low |

## Findings
<Statement> [1][3]
Deduction: <conclusion>, from [2] and [4]
Unresolved: <point>, because <reason>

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

- Write the row and its finding before you open the next source. Do not collect
  findings to write them at the end.
- Quote the passage or the number that carries a finding, so that the citation
  check can find it.
- Record 5 sources or more. If you cannot find 5 sound ones, record those you
  have, explain the shortfall under Coverage and mark the task as needing more
  work. Never pad the table with weak pages.
- A source's number is fixed once given. If you reject source 3, keep the number
  retired and do not renumber the others.
- The Evidence table and the Sources list hold the same numbers.
- Every row has a link that works for any reader, and you have opened it.
- Origin `original` means first-hand work or data. `second-hand` means a report on
  the work of others. `self` means a party that describes its own work or product.
- Note when you read only an abstract or metadata.
- Keep what a source says apart from what you conclude from it.
- When sources disagree, record both sides with their numbers.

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
