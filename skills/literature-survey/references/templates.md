# Document layouts

Replace each part in angle brackets. Leave out a section marked "only for"
when it does not apply.

## Plan

```markdown
# Plan: <subject>

Label: <label>   Date: <YYYY-MM-DD>   Years covered: <from> to <to>

## Questions
| Id | Question | State | Reason |
| --- | --- | --- | --- |
| Q1 | <question> | open | |

## Source types and services
- <type>: <service>

## Study question and selection rules (only for health)
- Kind of question: <effect, prognosis, test accuracy, frequency, cause>
- <PICO parts, or the parts that fit the kind>
- Let in: <rules>
- Keep out: <rules>

## Expected sections
- <section>

## Helpers
<None, or: number, the task and notes file of each, and who approved it>

## Tasks
- [ ] <task>

## Checks
- [ ] Every citation opened and compared with its statement
- [ ] Critical pass done, and repeated after a fatal problem
- [ ] Survey and companion record both on disk
```

The state of a question is `open`, `answered`, `unanswerable` or
`replaced by Q<n>`. The last two need a reason. Tick a task when it is done,
not at the end of the run.

## Working notes

```markdown
# Notes: Q<n> <question>

These are working notes, not the survey.

## Queries
- <date>, <service>: `<query>`, <number of results looked at>

## <Title> (<year>)
- Authors and venue: <...>
- Address: <link or DOI>
- Opened: <full text, abstract, record page, or not opened with the reason>
- Finding: <...>
- Method: <...>
- Weak points: <...>
- Keep or drop: <choice and reason>
```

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
<Open issues, plus the serious problems from the critical pass>

## Suggested next steps (only when the evidence points to one)

## Overall conclusion

## Sources
1. <Authors, title, venue, year, link. Add "full text not checked" when true>
```

Link the number in the text to its source, for example `[[1]](<link>)`,
so the reader can go straight to it.

## Companion record

```markdown
# How this survey was made: <subject>

- Date: <YYYY-MM-DD>
- Survey: <path>
- Plan: <path>
- Notes used: <paths>
- Helpers: <number and task of each. Or: none, no independent helper took part>

## Sources examined
| Source | Kept or dropped | Reason |
| --- | --- | --- |

## Citation pass
| Citation | Link works | Supports the statement | Action |
| --- | --- | --- | --- |

## Critical pass
| Problem | Grade | Action |
| --- | --- | --- |

Second pass: <not needed, or its result>

## Not checked
- <item and reason>

## Catalogue and gaps (only for a person or group)
- Catalogue: <path>
- Out of reach: <publications and periods, with reasons>
```
