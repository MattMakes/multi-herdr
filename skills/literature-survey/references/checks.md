# The two checking passes

For a survey without `wf-research`. In the workflow, `citation-verifier` and
`research-reviewer` do these passes.

Work on `draft.md`, not on `report.md`. If approved helpers do a pass, the
approval must have named that task. A helper reports problems. You decide and
make the changes. Without helpers, finish the first pass before you start the
second.

## Citation pass

For each statement that a reader could rely on:

1. Put the citation directly after the statement, not at the end of a long
   paragraph.
2. Open the link.
3. Find the passage, table or figure that supports the statement. Compare
   numbers, direction, population and strength of wording.
4. Write the result in a table for the provenance record.

| Result | Action |
| --- | --- |
| Works and supports it | Keep |
| Works, supports a weaker claim | Weaken the statement to match |
| Works, does not support it | Find another source, or drop the statement |
| Dead | Find another address or source, or weaken or drop the statement |
| Blocked by a paywall or a login | Use only the part you can read, and write "full text not checked" in the survey |

A new source gets the same check. Every entry in the source list must be cited
in the text, and every citation in the text must be in the list.

## Critical pass

Read the draft as a hostile reviewer would. Look for:

- **No support**: a statement of fact with no citation, or your own inference
  written as a fact.
- **Bad reasoning**: association told as cause, a narrow sample told as a
  general result, absence of evidence told as evidence of absence, one group's
  repeated papers counted as independent confirmation.
- **Dead weight**: a section that answers none of the plan's questions. Cut it
  or fold it into another one.
- **One source**: a main finding that depends on a single paper. Look for a
  second source. If there is none, say so beside the finding.
- **Health rules**, when they apply: every item of the reporting list in
  `health.md`, the notice, and the order of the last sections.
- **Formal review**, when it is one: every item of part 8 of `formal-review.md`,
  and a flow table whose numbers add up.

Grade each problem with the severity levels of `research-ground-rules`. For a
survey they mean:

| Level | Meaning | Action |
| --- | --- | --- |
| Critical | The survey would be wrong or would mislead | Correct it. Then repeat this pass one time |
| Important | The survey is still valid, but a reader should know | Correct it, or add it to the unanswered questions |
| Minor | Wording, layout, clarity | Correct it |

If the second pass still finds a Critical problem, remove the statement it
concerns. If the survey cannot stand without that statement, do not deliver a
survey. Report the run as incomplete, give the path of the draft and call it a
draft.

Sources you add during a correction go through the citation pass too.
