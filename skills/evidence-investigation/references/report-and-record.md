# Report and provenance record

## Report

Write 1 Markdown file:

```markdown
# <Title>
Date: <YYYY-MM-DD>   Result: <complete / partial / blocked>

## Summary
<The answer and how sure it is, for a reader with 1 minute>

## Findings
### <Question or theme>
<Findings with citations [1]>

## Cautions and conflicts between sources
## Open questions
<Include serious review findings that remain>
## Sources
1. <Name of the work>, <date>. <link>
```

- Every factual statement has a citation. The link goes to the work itself.
- A number, chart or table needs a trail to a note, a link, recorded output or a
  file on disk. Without a trail, omit it.
- Mark your own conclusions `Deduction:` and give the numbers of the sources they
  rest on. Mark unsettled points `Unresolved:`. A sourced fact has neither mark.
- If evidence is missing for a part, keep the part and say what is missing.

## Provenance record

Save `outputs/<label>.provenance.md` next to the report:

```markdown
# Provenance: <title>
Date: <YYYY-MM-DD>
Report: <path>
Overall result: <pass / partial / blocked>
Search rounds: <n>
Helpers that ran: <n evidence, n citation, n critic, or 0>

## Sources
Consulted: <n>   Kept: <n>   Rejected: <n>
| Kept source | Reason |
| Rejected source | Reason |

## Checks
| Check | Method | Result |

## Checks not finished
## Gaps
<Failed helpers, services that failed, full texts not read, reduced scope>
## Working files
Plan: <path>   Notes: <paths>   Drafts: <paths>   Links: <path>   Review: <path>
```

- Consulted equals kept plus rejected. Count from the notes and links files, not
  from memory.
- `pass` needs every planned check finished and no open blocking fault. Use
  `partial` when a check or a part of the evidence is missing. Use `blocked` when
  the main question could not be answered. A report marked `complete` pairs with
  `pass`. Otherwise the 2 files show the same word.
