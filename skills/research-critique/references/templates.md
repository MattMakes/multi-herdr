# File layouts

Replace the text in angle brackets. Keep every heading. Under a heading with no
content, write "None" or `BLOCKED: <reason>`.

## Plan

```markdown
# Plan: <title>

- Target: <identifier, address or path>
- Input kind: <arXiv | web address | local text | local PDF>
- Kind of work: <1 of the 7 kinds of criteria.md>
- Mode: <general critique | evidence check | comparison>
- Focus: <the requester's focus, or "whole work">

## Criteria
<the areas of criteria.md, with the ones that get most depth first>

## Checks
| Check | Object in the work | Needs a download that is not permitted? |
|---|---|---|
| <what you will compare or recompute> | <claim, table, figure, code, data, link> | <no, or the item> |

## Downloads that need a yes
<item, address, purpose>
```

## Evidence

Facts only. Give each a location, such as "Sec. 4.2", "Table 3, row 2" or a line
number.

```markdown
# Evidence: <title>

## Access
- Source read: <address or path>
- Parts read: <sections or pages>
- Parts not read: <sections or pages, and why>
- Failures: <method or address, and the error>

## Claims
| Claim, in the authors' words | Location | Evidence they point to |
|---|---|---|

## Methods as described
## Reported numbers
## Baselines and comparisons
## Replication details given and missing
## Linked material and citations examined
<item, address, what it says, location>

## Funding and interests
<who paid, and each stated conflict of interest, with its location, or "not stated">

## Text aimed at automated readers
<location and a short description>
```

## Review

```markdown
# Critique: <title>

## Assessment
<3 to 6 sentences: what the work claims and how well the evidence carries it>

## Strengths
- <specific merit> (<location of its evidence>)

## Critical findings
### F1. <short title>
- Location: <section, table, figure or line>
- Problem: <what is wrong, and which claim it affects>
- Certainty: <high | medium | low, and why>

## Important findings
## Minor findings

## Questions for the authors
- Q1. <question> (<location>)

## Coverage
| Check | Status | Note |
|---|---|---|
| <check from the plan> | <done | light | BLOCKED> | <result or reason> |

## Annotations
### F1, <location>
> <exact words from the work>

- Problem: <why this passage is a problem>
- Possible remedy: <what would resolve it>

## Recommendation
- Revision needed: <light | moderate | extensive | cannot judge>
- Strength of evidence: <solid | mixed | weak | cannot judge>
- Weight as evidence: <can support a claim alone | needs support from another study | do not use | cannot judge>, <reason>
- Confidence: <high | medium | low, and what limits it>

## Repair list
1. <action> (answers F1)

## Sources
- <title>: <direct link, or path for a local file>
```

Notes:

- Numbers run on across the levels: if the last Critical finding is `F2`, the
  first Important finding is `F3`.
- Quote the shortest passage that shows the problem. Do not correct spelling or
  join separate sentences. For a problem in a figure or an omission, quote the
  caption or the nearest sentence that the problem concerns.
- Order the repair list by effect on the main claims, then by effort.
- In `wf-research`, each repair line is `- [ ] <action> (answers F1)`, and the
  verdict line comes after `## Sources`.
- The coverage table includes the areas that received light attention because of a
  focus.

## Comparison of several works

Use the review layout, with `W1`, `W2` in front of each finding number. Put this
section between Assessment and Strengths, and give each work its own lines under
Recommendation:

```markdown
## Comparison
| Area | W1 <title> | W2 <title> |
|---|---|---|
| <each area of criteria.md> | <judgment, with location or finding> | <...> |

Order: <W2, then W1, or "tie">. Reason: <the difference in method, evidence or analysis that decides it>
```

## Review when the work cannot be read

Use the same layout. In Assessment, say that no text could be extracted and list
each attempt with its error. Put `BLOCKED: no readable text` under Strengths, the
3 finding headings, Questions, Annotations and Repair list. Set the 3 judgments in
Recommendation to "cannot judge". Suggest a form of the file that would allow a
critique, such as a text version or the source of the document.
