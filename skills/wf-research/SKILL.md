---
name: wf-research
description: "Use when an operator asks a research question that needs sources: a literature survey, a comparison of papers or products, a science, market or technology question, or a check of a published result, and wants a cited report. An 11-phase workflow: plan with operator approval, parallel evidence, draft, claim and citation check, peer review, fixes, then a report with a provenance record. Not for how this codebase works: use research-codebase."
---

# Workflow: research

This workflow turns a research question into a report that a reader can audit.
The operator approves the plan before anyone gathers evidence. A different
teammate checks the draft than the one who wrote it.

The phase table, the intake questions and the phase briefs are in
[references/workflow.md](references/workflow.md). This file says when to use
the workflow and how the orchestrator runs it. The rules that every phase
shares, such as the severity levels, the research folder and the permitted
services, are in the skill `research-ground-rules`.

## When to use

- A question about literature, papers or science, for example "what is known
  about X" or "compare the recent papers on X".
- A market, product or technology question whose answer needs several sources.
- A published result that must be compared with its code, reproduced or
  improved.

Do not use it for these:

- How the code of this project works: use `research-codebase`.
- A fact that 1 source answers, or the explanation of 1 concept: give
  `evidence-researcher` 1 ticket.
- Work on funding applications, sales or administration. It is out of scope.
  The workflow answers research questions.

## Phases

Each file is in `ai_docs/research/<slug>/`.

| Id | Phase | Teammate | Output |
|---|---|---|---|
| - | Write down the request, before phase 01 | the orchestrator | `request.md` |
| 01 | Scope the question of `request.md` and write the plan | `evidence-researcher` | `plan.md` |
| 02 | Gather evidence, part 1 | `evidence-researcher` | `evidence-1.md` |
| 03 | Gather evidence, part 2 (broad question) | `evidence-researcher` | `evidence-2.md` |
| 04 | Compare the paper with its code (optional) | `citation-verifier` | `paper-code.md` and its working file |
| 05 | Reproduce a published result (optional) | `experiment-runner` | `reproduction.md` |
| 06 | Run the experiment loop (optional) | `experiment-runner` | `experiment.md` |
| 07 | Synthesize the evidence and write the draft | `research-writer` | `draft.md` |
| 08 | Verify each claim and citation | `citation-verifier` | `cited.md`, `claims.md` |
| 09 | Peer review | `research-reviewer` | `review.md` and its 2 working files |
| 10 | Fix the findings | `research-writer` | `revised.md`, `fixes.md` |
| 11 | Check the fixes and deliver | `citation-verifier` | `report.md`, `provenance.md` |

Phases 02 to 06 run at the same time, after the operator approves the plan.

## How the orchestrator runs it

1. Answer each question of `## Intake` in `references/workflow.md` from the
   request. Send a question that the request does not answer to the operator.
   Choose the slug: 1 to 5 lowercase words with hyphens. If
   `ai_docs/research/<slug>/` exists, add `-2`, then `-3`.
2. Create the run. If git tracks `ai_docs/research/` (the command
   `git check-ignore -q ai_docs/research/x` exits 1), the files are pushed with
   the run branch. For private research, use
   `horch ledger run new <slug> --no-push`.
3. Write `ai_docs/research/<slug>/request.md` in the main checkout: the request
   of the operator, word for word, then each intake question with its answer.
   Use the layout in `references/templates.md` of `research-ground-rules`. No
   ticket holds the question, so phase 01 reads it here, and its Check fails
   without the file. Leave out details that identify a patient, and any key or
   password. Write `[removed]` in their place. Do not commit the file.
4. Plan the phases. Run `horch workflow plan wf-research --dry-run`, then again
   with `--out <dir>`. Add the optional phases that the question needs, for
   example `--include 03,04`. Without that command, write 1 ticket for each row
   of `## Phases`, with the brief of its phase.
5. Replace the placeholder `{slug}` in every file of `<dir>`:
   `perl -pi -e 's/\{slug\}/<slug>/g' <dir>/*.md`. A check that still holds
   `{slug}` fails.
6. Run phase 01. Its plan says how many researchers the question needs.
   - 1 researcher: phase 02 only.
   - 2 researchers: phases 02 and 03.
   - 3 or more, at most 6 and at most 4 at a time: copy the ticket of phase 03
     for each one, with the next free ticket id and evidence number. Add a row
     to `MAP.md`, and add the id to `Blocked by` of phase 07.
   - Add or drop phases 04 to 06 as the plan says.
7. Ask the operator the plan gate. Send the path of `plan.md`, a summary, the
   permitted services, the number of researchers, and each experiment with its
   place, time and cost. Record the answer under `## Decisions` of `plan.md`,
   and set its status to `approved`. After a change, ask again.
8. Release the phases that the answer permits. When a worker asks for something
   that the plan does not name, such as a service or a paid resource, ask the
   operator, and record the answer in `plan.md`.
9. After phase 11, give the operator the path of `report.md` and of
   `provenance.md`, the result, and each open finding. For an HTML or PDF copy,
   write 1 more ticket for `research-writer` with the skill `document-preview`.

## Gate

There is 1 approval stop: the operator approves `plan.md` before phases 02 to 06
start. No research skill has a stop of its own. The approval covers what the plan
names:

- the outline, the number of researchers and the permitted services;
- the place, the time limit and the cost limit of each experiment. The default
  place is a local container.

Everything outside the plan needs a new yes. A paid service always does, with
the expected cost.

## Rules for every phase

- Load `research-ground-rules` first, and read `plan.md`. Phase 01 reads
  `request.md` instead. Do only the part of the plan that your ticket names.
- Write each finding to your evidence file as soon as you have its source, and
  before you open the next source. A stopped worker then loses no evidence.
- Query only the services that `plan.md` permits. Pass them to a search command
  as its fallback flag.
- Write only the files of your phase. A later phase reads them and does not
  change them. Only the plan is updated in place.
- Grade each finding of a check or a review as Critical, Important or Minor. A
  check that you could not do is `blocked`.
- Each phase writes its files, even when it finds nothing. State what you
  examined.
- For a health subject, phases 07 to 11 follow the health rules of
  `literature-survey`: `horch skills read literature-survey references/health.md`.

## When something fails

| Fault | Response |
|---|---|
| `request.md` is absent | Write it, then start phase 01 again. Do not put the question only in a message |
| A researcher stops or is blocked | Start a new worker on the same ticket. It continues from the evidence file |
| An optional phase fails | Go on without it. The provenance record lists it under `Not done` |
| The evidence does not answer the question | Go on to a report with the result `partial` or `blocked`. Do not fill the hole |
| Phase 11 finds an open Critical finding | Return the claim to `research-writer`, or remove it. Do not deliver it |
