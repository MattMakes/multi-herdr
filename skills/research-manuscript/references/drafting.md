# Drafting reference

Formats and worked examples for the workflow in `SKILL.md`. The sensor data here is illustrative. Never carry it into a real draft.

## Source ids

In `draft.md`, put the origin after each claim: `[E1-3]` is source 3 of
`evidence-1.md`. For a result file, use its name, such as `[reproduction]`. For
your own notes with no number, use the path. The citation pass turns each id
into a numbered citation.

## Claim table

With no workflow, save it as `claims.md` before you write the body:

```markdown
# Claims: <working title>

## Claims
| ID | Claim | File | Place in the file | Status |
| --- | --- | --- | --- | --- |
| C1 | Sensor B drifted 4.1 % over the season | notes/field-log.md | "Week 20" | supported |
| C2 | Shade affects drift | notes/a.md, notes/b.md | a: "Result" says yes. b: line 12 says no | conflicting |
| C3 | Battery life under load | notes/plan.md | "Tests to do": no value yet | gap |

## Verification checklist
| Item | Type | How it was checked | Result |
| --- | --- | --- | --- |
| C1 | claim | | open |
| Table 1 | figure | | open |
| Mean drift | calculation | | open |
```

- Use these statuses: `supported`, `preliminary`, `inferred`, `unverified`, `conflicting`, `gap`. They say how strong the support is. The status labels of `research-ground-rules` say what was checked, and they go in the report.
- Fill in the place for each file: a heading, a line, rows or an entry. `Whole file` is no place: a short file has lines too. Write `none` in both cells only when no file speaks of the claim.
- Fill in the checklist during the citation pass and the audit. Write what you did, such as "compared with row 12 of drift.csv". Leave an item `open` if you did not check it, and mention it in the final report.
- For a calculation, record the inputs and the arithmetic so that a reader can repeat it.

In `wf-research`, `claims.md` belongs to phase 08. Do not write it. Name a calculation or a figure that needs a check in your DONE line.

## Structure of the evidence

Group results under the questions they answer. A section per source ("Study 1 found, Study 2 found") hides agreement and conflict, so avoid it.

## Wording and strength

| Status | Example wording |
| --- | --- |
| supported | "Sensor B drifted 4.1 % by week 20 [1]." |
| preliminary | "In preliminary data from 1 site, drift slowed after week 12 [2]." |
| inferred | "We infer from the two logs that humidity contributes; neither tested it directly [1, 2]." |
| unverified | "The notes attribute this to the supplier. We have not verified it [3]." |
| conflicting | "One log reports that shade halved the drift [1]. Another found no effect [2]. The question is unsettled." |

Watch for these overstatements: "proves" for a correlation, "always" for a few cases, and a general statement drawn from 1 site.

## Gap marker

Use a block that nobody can mistake for a result:

```markdown
> **[GAP: battery life, in days, under hourly sampling. The notes plan this test but report no measurement.]**
```

You can put a proposed experiment in its place or beside it. State the variable, the setup and the measurement it would yield. Do not predict the result.

## Tables

Use a table when readers must compare numbers. Put the caption directly above it and name the origin:

```markdown
**Table 1.** Drift after 20 weeks, in percent. Data: field log, week 20 [1].

| Sensor | Drift |
| --- | --- |
| A | 2.3 |
| B | 4.1 |
```

Keep the units and precision of the source. Mark a value you calculated as calculated.

## Diagrams

Mermaid suits a system layout or a process with stages. Each node and arrow needs support in the research. Omit an arrow you only suspect.

````markdown
```mermaid
flowchart LR
  Probe --> Logger --> Archive
```

**Figure 1.** Path of a reading. Drawn from the setup notes [3].
````

## Plots

Make a plot only from real data in the research.

1. Write `plot.py` in the research folder, or use the language the project already plots with. Read values from the project's data file, or list them in the script with their origin.
2. State at the top of the script what it reads, what it writes and which libraries it needs.
3. Leave the script unrun. The image therefore does not exist yet, so put a gap marker in the draft that names the script and the image, with a caption that gives the data origin.
4. In the final report, say that the script is unrun and ready for the user to review and execute.

## Formulas

Write `$...$` inline and `$$...$$` for a displayed formula. Define every symbol. Use one only where the prose alone would be harder to follow.

## Citation pass

Only with no workflow. In `wf-research`, `citation-verifier` does this pass with `claim-source-check`.

Start it only when the body text is complete.

1. Take the claims in reading order, including those in the abstract, tables and captions.
2. Open the supporting passage again. Do not rely on memory or on the outline.
3. If it supports the sentence, add a numbered citation such as `[1]`.
4. If it supports something weaker, rewrite the sentence to match. If it gives no support, cut the sentence.
5. Number the sources in order of first use, and build the list. Drop any entry that is never cited.

```markdown
## Sources

1. Rivera, Field study of soil probes. https://example.org/field-study
2. Okoye, Shade trial notes. Link missing.
3. Project notes: notes/setup.md
```

Copy each link from the research. Where a primary reference has none, write `Link missing.` and never guess an address. Cite the original study when the notes link to it, and the notes themselves when they are the origin. Links are not opened in this pass, so do not say that they were tested.

## Audit

Answer each question by reading the draft, not from memory:

- Are all parts of the outline present, with `Sources` at the end when you did the citation pass?
- Is any sentence stronger than the passage it cites?
- Does every number lead back to a source or to a recorded calculation? Delete those that do not.
- Is every preliminary, inferred or unverified statement labelled in the sentence that makes it?
- Does each visual state its origin and earn its place?
- Does `Limitations` name each conflict between sources, with both citations? Does each caveat of a source stand next to its result?
- Does each claim have a source id or a citation?
- For a health subject: is the notice under the title, does each main finding have its class and the items of the reporting list, and is the order at the end correct?
