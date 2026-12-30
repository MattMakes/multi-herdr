# Planning and staffing

## Choose the size

Go down this list and stop at the first match. The number that you find is the
number of researchers who gather evidence at the same time.

1. **1 researcher.** The question is narrow, or you expect to finish in roughly
   10 tool calls. "What is a Bloom filter?" needs 1, even when the request says
   "deep research".
2. **1 researcher.** The request is to explain 1 concept. Exception: it also
   wants broad coverage, the state of the art, measured comparisons or advice
   for running the thing in production. Then more are permitted, not required.
3. **2 or more.** The question divides into parts that can be researched
   separately, and each part is substantial:

   | Shape of the question | Researchers |
   |---|---|
   | Compare 2 or 3 things | 2 |
   | Broad survey, or a comparison of more than 3 things | 3 or 4 |
   | Subject that spans several disciplines | 4 to 6 |

4. **1 researcher** for everything else.

6 researchers is the ceiling. Never have more than 4 active together. With 5 or
6, put the extra ones in a second wave.

In `wf-research`, write the number and the subquestions of each researcher in
`plan.md`. The orchestrator starts them after the approval of the plan. Do not
write assignments or a staffing message. Without the workflow, a run with
helpers also has 1 critic and 1 citation helper, so 2 researchers means 4 agents
in total.

## Plan file

`plan.md` has the layout of `references/templates.md` in
`research-ground-rules`. For an investigation, take care of these parts:

- **Subquestions.** Give each one an ID and the evidence that would settle it.
  That is a type of evidence, such as "regulator's text", "trial data" or
  "published benchmark". Subquestions of different researchers do not overlap.
- **Method.** Name the skill that fits when it is not a general search:
  `literature-survey` for a map of scholarly work, `source-matrix` for a
  comparison of a known set of sources, `long-text-digest` for 1 long document. For a
  scoping or systematic review, add the protocol of part 2 of
  `horch skills read literature-survey references/formal-review.md` to the plan.
- **Permitted services.** List each index and service with what it receives, and
  with the service for which it may be the fallback.
- **Reduced scope.** Put under `## Question` what you leave out, and why.
- **Tasks.** Every task keeps a row to the end.

## Staffing message

Only for a run without the workflow. Keep it short enough to answer at a glance:

```text
Plan: <path>. Outline: <1 or 2 sentences>.
I propose <total> helpers: <n> for evidence, 1 for citations, 1 critic.
Evidence tasks: 1) <task> 2) <task> ...
They add cost. Alternative: I work alone and leave out <scope>.
Recommendation: <choice>. May they start? I go on with <my part>.
```

Example for heat pumps against gas boilers: 4 helpers in total, 2 of them for
evidence (1 per heating system), then citations, then the critic.

If the request approved helpers in advance, replace the last line with "Approved
in the request, so please start them."

## Assignments

Only for a run without the workflow. After a yes, and before any helper starts:

1. Write `assignment-<n>.md` in the research folder for each evidence helper.
   Include the question IDs and text, the limits, the permitted services and
   their fallbacks, the exact path of its `evidence-<n>.md`, and the evidence
   helper instructions from `helper-roles.md` in full. A helper sees only what
   the assignment holds.
2. Send the orchestrator 1 short start line per helper: the assignment path and
   the single evidence file the helper must produce.
3. State the tool limits: evidence helpers have search, page reading and write
   access to their own evidence file. They have no shell.
4. End your turn when your own part is done. Continue when the results that the
   report needs have arrived or have failed.

Write the citation and critic assignments later, when their input files exist.
