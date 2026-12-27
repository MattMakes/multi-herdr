# Planning and staffing

## Choose the size

Go down this list and stop at the first match.

1. **Solo.** The question is narrow, or you expect to finish in roughly 10 tool
   calls. "What is a Bloom filter?" is solo, even when the request says "deep
   research".
2. **Solo.** The request is to explain 1 concept. Exception: it also wants broad
   coverage, the state of the art, measured comparisons or advice for running
   the thing in production. Then a team is permitted, not required.
3. **Team.** The question divides into parts that can be researched separately,
   and each part is substantial:

   | Shape of the question | Evidence helpers |
   |---|---|
   | Compare 2 or 3 things | 2 |
   | Broad survey, or a comparison of more than 3 things | 3 or 4 |
   | Subject that spans several disciplines | 4 to 6 |

4. **Solo** for everything else.

Six evidence helpers is the ceiling. A team also has 1 critic and
1 citation helper, so 2 evidence helpers means 4 agents in total. Never have more than
4 evidence helpers active together. With 5 or 6, put the extra ones in a second
wave.

## Plan file

Save `outputs/notes/<label>-plan.md` with these sections:

```markdown
# Plan: <subject>
Date: <YYYY-MM-DD>   Label: <label>
Limits from the request: <years, region, study type, or none>

## Questions
| ID | Question | Proof that would settle it |

## Effort
<solo, or the helper counts> because <reason>
Reduced scope: <what is left out and why, or none>
Services to query: <list>

## Tasks
| Task | Owner | State (todo / active / done / failed) | File |

## Checks
| Check | Scope and method | Result |

## Decisions
| Date | Decision | Reason |
```

Proof means a type of evidence, such as "regulator's text", "trial data" or
"published benchmark". Every task keeps a row to the end.

## Staffing message

Keep it short enough to answer at a glance:

```text
Plan: <path>. Outline: <1 or 2 sentences>.
I propose <total> helpers: <n> for evidence, 1 for citations, 1 critic.
Evidence tasks: 1) <task> 2) <task> ...
They add cost. Alternative: I work alone and leave out <scope>.
Recommendation: <choice>. May they start?
```

Example for heat pumps against gas boilers: 4 helpers in total, 2 of them for
evidence (1 per heating system), then citations, then the critic.

If the request approved helpers in advance, replace the last line with "Approved
in the request, so please start them."

## Assignments

After approval, and before any helper starts:

1. Write `outputs/notes/<label>-assignment-<n>.md` for each evidence helper. Include the
   question IDs and text, the limits, the services it may query, any
   substitute service the requester accepted, the exact path of its notes file, and the evidence helper instructions from
   `helper-roles.md` in full. A helper sees only what the assignment holds.
2. Send the orchestrator 1 short start line per helper: the assignment path and
   the single notes file the helper must produce.
3. State the tool limits: evidence helpers have search, page reading and write
   access to their own notes file. They have no shell.
4. End your turn. Continue when the results that the report needs have arrived
   or have failed.

Write the citation and critic assignments later, when their input files exist.
