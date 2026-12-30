# Document layouts

These layouts replace the general ones of `research-ground-rules` for a survey
without `wf-research`. In the workflow, use only "Working notes" and the
catalogue.

Replace each part in angle brackets. Leave out a section marked "only for"
when it does not apply.

## Plan

```markdown
# Plan: <subject>

Slug: <slug>   Date: <YYYY-MM-DD>   Years covered: <from> to <to>

## Questions
| Id | Question | State | Reason |
| --- | --- | --- | --- |
| Q1 | <question> | open | |

## Permitted services
- <type of source>: <service>, fallback <service, or "none">

## Study question and selection rules (only for health)
- Kind of question: <effect, prognosis, test accuracy, frequency, cause,
  mechanism, adverse event signal, implementation, health economics>
- <PICO parts, or the parts that fit the kind>
- Let in: <rules>
- Keep out: <rules>

## Parts of the question (only for a technical question)
System: <...>   Method: <...>   Baseline: <...>   Metric: <...>

## Protocol (only for a formal review, see formal-review.md)

## Expected sections
- <section>

## Helpers
<None, or: number, the task and evidence file of each, and who approved it>

## Tasks
- [ ] <task>

## Checks
- [ ] Every citation opened and compared with its statement
- [ ] Critical pass done, and repeated after a Critical problem
- [ ] Survey and provenance record both on disk
```

The state of a question is `open`, `answered`, `unanswerable` or
`replaced by Q<n>`. The last two need a reason. Tick a task when it is done,
not at the end of the run.

## Working notes

```markdown
# Evidence <n>: <subject>

These are working notes, not the survey. Repeat the rest for each question.

# Q<n>: <question>, <state>

## Queries
| No. | Round | Date | Service | Exact query | Filters and order | Total | Looked at | Ids kept |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## <Title> (<year>)
- Authors and venue: <...>
- Address: <link or DOI>
- Opened: <full text, abstract, record page, or not opened with the reason>
- Finding: <...> [<label>]
- Method: <...>
- Weak points: <...>
- Keep or drop: <choice and reason>
```

`<label>` is a status label of `research-ground-rules`: `verified` when you opened
the source and quote the passage or the number, `inferred` when it is your own
conclusion, `unverified` when you did not check it, and `blocked` when a fault
stopped the check.

`Total` is the number that the index reports. `Ids kept` are the DOIs or other ids
of the records that you kept, or the file that holds them. Write a row for a search
with 0 results too. A second person must be able to repeat the search from its row.

## Survey

```markdown
# <Subject>: a survey of published work

<Only for health: the notice from health.md>

## Summary
<Short answer to each question. For health, describe the scope here and leave
the overall conclusion for the end>

## Scope and method
<Questions, services, years. For health, the exact queries as well>

## Research lines and turning points (only for a person or group)

## Settled findings
<Statement> [1]

## Disputed findings

## Limits
<What was not checked, and what the evidence cannot show>

## Unanswered questions
<Open issues, plus the Important problems that are not fixed>

## Suggested next steps (only when the evidence points to one)

## Overall conclusion

## Sources
1. <Authors, title, venue, year, link. Add "full text not checked" when true>
```

Link the number in the text to its source, for example `[[1]](<link>)`,
so the reader can go straight to it.

## Provenance record

```markdown
# Provenance: <subject>

- Date: <YYYY-MM-DD>
- Survey: <path>
- Plan: <path>
- Evidence files: <paths>
- Search rounds: <count>
- Helpers: <number and task of each. Or: none, no independent helper took part>

## Sources used
| No. | Source | Evidence file |
| --- | --- | --- |

## Sources rejected
| Source | Reason |
| --- | --- |

## Checks

### Citation pass
| Citation | Link works | Supports the statement | Action |
| --- | --- | --- | --- |

### Critical pass
| Problem | Level | Action |
| --- | --- | --- |

Second pass: <not needed, or its result>

## Not checked
- <item and reason>

## Catalogue and gaps (only for a person or group)
- Catalogue: <path>
- Out of reach: <publications and periods, with reasons>
```
