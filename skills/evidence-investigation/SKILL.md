---
name: evidence-investigation
description: Investigate a broad or hard question across many opened sources and save a cited Markdown report with a provenance record. Use for a question behind a decision ("should we move to X"), a question about causes ("why did X happen"), deep research, a long referenced report, or a broad review of an industry or discipline, also when the report is short or urgent. Load it before the first search. For a map of what scholars published use literature-survey, for a given list of sources source-matrix, and for a run with teammates and an approved plan wf-research. Also plans the research and gathers the evidence of a phase of wf-research. Not for simple facts that need no research run, and not for funding applications, sales or administration.
---

# Evidence investigation

Produce a report that a skeptical reader can audit: each fact leads to a source
you opened, each gap is visible, and a second file shows how the work was done.

## Write the notice first

Your first output is this line, as plain text, before you list a file or search:

`Notice: my queries go to <each search tool>. The plan comes first, in ai_docs/research/.`

Whoever gave you the task can stop a query only before it leaves. In a fleet, send
the line with `horch tell orchestrator`. Then go on without a reply.

## Scope

Then load the skill `research-ground-rules`. It holds the rules for who decides,
permitted services, status labels, severity levels, the research folder and helpers.

**Requester** means whoever set the task, in a fleet the orchestrator. Tell them
when a task is out of scope: work on funding applications, sales or administration.

## Which part you do

| Your task | Do these steps | Write |
|---|---|---|
| Phase 01 of `wf-research` | 1 | `plan.md` |
| Phase 02, 03 or a copy of it | 2 | Your `evidence-<n>.md` |
| A question with no workflow | 1 to 5 | All files of the table below |

In `wf-research`, other teammates write the draft, check the citations and
review the text. Do not do their part.

## Rules for the whole run

1. **Save your notes after each batch of sources, at the latest before the draft.**
   A session that stops loses the notes that are not saved.
2. **Open before you describe.** A search preview tells you what to open. It
   does not tell you what a source says.
3. **Keep 3 kinds of statement apart.** A sourced fact carries a citation. Your
   own conclusion starts with `Deduction:`. A point the evidence does not settle
   starts with `Unresolved:`. A sourced statement that is not a measured or
   recorded fact starts with `Estimate:`, `Projection:` or `Opinion:`, and names
   who made it.
4. **A deadline shortens the text, not the steps.** Write each file, but short.

## Files

All files are in `ai_docs/research/<slug>/`. `research-ground-rules` says how to
choose the slug and in which checkout to write.

| File | Content |
|---|---|
| `plan.md` | Plan, task states, check log, decision log |
| `evidence-<n>.md` | Evidence of researcher n. For solo work, `evidence-1.md` |
| `draft.md` | Draft with source ids, before numbered citations |
| `cited.md` | Draft with citations |
| `claims.md` | Result of each claim and link test |
| `review.md` | Review findings |
| `fixes.md`, `revised.md` | What was done for each finding. The full rewrite, only after large corrections |
| `report.md`, `provenance.md` | Final report and its provenance record |

Create each file when its stage has content, never as a blank placeholder.

## Workflow

### 1. Frame and plan

1. Take today's date as `research-ground-rules` says.
2. Note every limit in the request, such as years, region or study type. Apply
   each one when you plan, when you word queries and when you select sources.
3. Read [references/planning-and-staffing.md](references/planning-and-staffing.md),
   choose the number of researchers, and save `plan.md` before the first search: each
   subquestion, the kind of evidence that would settle it, and each service to query.
4. In `wf-research`, stop here. The orchestrator asks for the plan's approval.

Write `Plan: <path>. Questions: <each one>. Helpers: <number, usually 0>.` to the
requester, and go on at once. If helpers would make the run better, send the
staffing message too, and go on with your own part. Helpers start only after a yes.
After a no, or with no reply, do all parts yourself, and write in the plan what a
smaller scope leaves out.

### 2. Gather evidence

Read [references/searching.md](references/searching.md) before the first query and
[references/evidence-notes.md](references/evidence-notes.md) before the first note.

- Make at least 3 distinct searches from different angles, for example history,
  mechanism and current use. Save every query exactly as typed.
- Research only the subquestions that the plan gives to you. Stop each one by the
  rule in `searching.md`, not at a number of sources.
- If you have helpers, look for the file of each one when it ends, read it, and
  record success or failure in the plan. A missing file is a failed task, not a
  finished one.

If you own the plan, update the task states and the check log as you go. In a
phase of `wf-research`, name them in your DONE line instead.

### 3. Draft

First save `evidence-<n>.md` in a command that writes no draft: each exact query, and
for each opened source its link, origin (original, second-hand or self) and trust
(high, medium or low). Then write the report yourself, also when helpers gathered the evidence, as
[references/report-and-record.md](references/report-and-record.md) says. Save
`draft.md`, and trace each important statement and number to a note, a link,
recorded tool output or a file on disk.

- No support: delete it, or soften it to what the evidence shows.
- Your own conclusion: mark it `Deduction:`.

### 4. Cite and review

- **Solo:** add citations, open each link, and save `claims.md` with 1 row for
  each cited statement:
  `| Source | Link | Opened: yes or no | Statement in the report | Page supports it: yes, in part or no |`.
  Then review the cited draft with the critic's checklist in
  `references/helper-roles.md`, and save `review.md`.
- **With helpers:** the citation helper goes first. Request the critic only once
  `cited.md` exists on disk.

Grade each finding with the severity levels of `research-ground-rules`, and do
what that table says for the level. After you fix a Critical finding, check the
corrected text 1 more time.

If corrections reach a table, an entire section or 4 or more substantive points,
save a complete `revised.md`, keep `cited.md` unchanged, and deliver the revised
one.

### 5. Deliver

1. Save `report.md` and `provenance.md`. The record has 1 row for each opened
   source, in its table `Sources used` or `Sources rejected`.
2. List the folder and confirm that each file this run should have is there.
   If a final file is missing, the task is not complete.
3. Reply in a few lines, and end the reply with this line:

   `Report: <path>. Record: <path of provenance.md>. Result: <complete, partial or blocked>. Not checked: <each unfinished check, or none>. Helpers: <number, 0 for solo work>.`

## When something fails

| Failure | Response |
|---|---|
| Search fails or is rate limited | Log it. Use another service for that query only if the plan permits it. If not, tell the requester which one you would add. |
| Paper or PDF will not open | Use its abstract, metadata and web pages. Record that you did not read the full text. |
| Helper ends in error or without its file | Continue with the rest. Name the gap in the provenance record and in the plan. |
| No helper can be started | Do all stages solo and say so. |
| Link does not open, or you cannot confirm what it says | Do not use the source. List it as rejected, with the reason. |
| A check cannot finish | Mark the record `partial` or `blocked` and list the missing check. |
| Evidence is too thin to answer | Still save your files, marked `partial` or `blocked`. A chat message alone is not a delivery. |

## What this skill touches

- **Network, through the host's own search and page tools:** any public site
  that a search returns, because the useful pages are not known beforehand.
  Named services, each only if the plan permits it: `api.semanticscholar.org`
  (computing papers), `eutils.ncbi.nlm.nih.gov` (PubMed), `www.ebi.ac.uk`
  (Europe PMC), `api.openalex.org` (citation links), `arxiv.org` and
  `export.arxiv.org` (preprints), `api.crossref.org` (DOI records) and
  `huggingface.co` (model and dataset pages). It uses no signed-in account on a
  paper service.
- **Reads:** workspace files that the question concerns, and files of this run.
  They are the evidence and the working state.
- **Writes:** files in `ai_docs/research/<slug>/`. They hold the report and its
  audit trail.
- **Programs:** `git check-ignore` and `git rev-parse`, to find the folder, and
  `date` when the host states no date, as `research-ground-rules` says. The skill
  ships no script and no launcher for helpers.
