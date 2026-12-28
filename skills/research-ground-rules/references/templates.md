# Templates

Replace each `<...>`. If a section has nothing to say, keep its heading and
write "None", with the reason. Every path is in `ai_docs/research/<slug>/`.

## Request: `request.md`

The orchestrator writes it before the plan. No worker changes it.

```markdown
# Request: <slug>

Date: <YYYY-MM-DD, or "unknown">

## Request
<The words of the operator, unchanged. "[removed]" for a patient detail or a key>

## Intake answers
1. <Intake question>: <answer, or "no limit given">
```

## Plan: `plan.md`

```markdown
# Plan: <title>

Date: <YYYY-MM-DD, or "unknown">
Slug: <slug>
Status: <proposed, approved, running, done, blocked>
Document to deliver: <report, survey, paper, comparison, ...>
Written for: <journal or conference, or "none">

## Question
<1 sentence. Then the limits: years, region, field, depth, out of scope>

## Hypothesis
<The answer you expect, and what would prove it wrong. "None" for a survey>

## Prior work
- <What is known already, with its source, or the earlier research folder>

## Subquestions
| ID | Subquestion | Evidence that would settle it | Method | Researcher |
|---|---|---|---|---|
| Q1 | <text> | <type of evidence> | <survey, comparison, digest, web search> | <1, 2, ...> |

## Baselines, metrics and datasets
| Kind | Name | Why |
|---|---|---|

## Permitted services
| Service | What it receives | Fallback for |
|---|---|---|
| <web tools of the host, arxiv, ...> | <search terms> | <service, or "none"> |
| Crossref | DOIs and titles of cited papers, for the retraction check | none |
| OpenAlex | DOIs and titles of cited papers, for the retraction check | none |

## Experiments
| ID | Purpose | Place | Time limit | Cost limit | Stop command |
|---|---|---|---|---|---|

## Planned ablations
| ID | Part removed or changed | Claim it tests | Experiment | State |
|---|---|---|---|---|

## Known reviewer concerns
| Concern | Raised by | Answer, or the task that will answer it |
|---|---|---|

## Outline
| Section | What it will establish | Subquestions |
|---|---|---|

## Tasks
| Task | Owner | State | Output file |
|---|---|---|---|
| <task> | <role> | <todo, doing, blocked, done, dropped, merged> | <file> |

## Delivery checks
- <Check, and how it is done>: <outcome, or "pending">

## Decisions
- <YYYY-MM-DD>: <question sent, and the answer>
```

For a dropped or merged task, add the reason, or name the task that took it in.
For a `blocked` task, name what it waits for and who can clear it, and set it
back to `doing` when that is settled.

A planned ablation is not permission to run it: it needs an approved row under
`## Experiments`. A reviewer concern can come from an earlier review, a
co-author or your own doubt. Say which.

Remove the row of Crossref or OpenAlex only when the caller forbids that service.

## Main report: `report.md`

```markdown
# <Title>

Date: <YYYY-MM-DD, or "unknown">

## Overview
<The answer in a few sentences, and how sure you are.>

## Strongest findings
- <Finding> [<label>] [<source number>]

## Conflicts and gaps
- <Sources that disagree, and what evidence could not be found>
- <Each blocked check, and the fault that caused it>
- <Each experiment that was not run>

## Open questions
- <What stays undecided, and each Important finding that is not fixed>
- <A retraction check that was skipped, and the service that the caller forbade>

## Next steps
- <What to read, ask or measure>

## Sources
1. <Title>, <date>, <URL or identifier>
```

`<label>` is `verified`, `inferred`, `unverified` or `blocked`.

Put number comparisons in a table, with a source for each row. Add a diagram or
an equation only if it explains something faster than prose does. A paper or a
survey can use the sections of its own skill in place of these, but it keeps
`## Sources` as the last one.

## Record: `provenance.md`

```markdown
# Provenance: <slug>

- Report: <path>
- Plan: <path of plan.md>
- Date: <YYYY-MM-DD, or "unknown">
- Result: <complete, partial or blocked>
- Researchers: <count>
- Search rounds: <count of each researcher, from the evidence files>
- Services queried: <names, each one permitted in the plan>

## Sources used
| No. | Source | Evidence file |
|---|---|---|

## Sources rejected
| Source | Reason |
|---|---|

## Checks
| Check | Covered | Method | Result |
|---|---|---|---|
| <name> | <claims or files> | <how, and by which role> | <pass, fail or blocked> |

## Faults
- <Tool or site, what happened, which claims it affects>

## Not done
- <Subquestion, full text or check that is missing, and why>
```

Count sources from the evidence files and `claims.md`, not from memory. List
failed and blocked checks too. `complete` needs every delivery check finished
and no open Critical finding.
