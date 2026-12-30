---
name: wf-research
description: "Use when an operator asks a research question and other people must be able to check the cited report, or a decision rests on it, also when it is urgent: a science, market, product or technology question, or a check of a published result. An 11-phase workflow with several researchers and a review: plan with operator approval, parallel evidence, draft, claim and citation check, peer review, fixes, then a report with a provenance record. For 1 literature survey that 1 agent writes, use literature-survey. For 1 table that compares given papers or products, use source-matrix. Not for how this codebase works: use research-codebase."
---

# Workflow: research

This workflow turns a research question into a report that a reader can audit.
The operator approves the plan before anyone gathers evidence. A different
teammate checks the draft than the one who wrote it.

`horch workflow show wf-research` prints the guide, the intake questions and
the phases. This file says when to use the workflow and how the orchestrator
runs it. The rules that every phase shares, such as the severity levels, the
research folder and the permitted services, are in the skill
`research-ground-rules`.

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
| 01 | Scope the question of the request and write the plan | `evidence-researcher` | `plan.md` |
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

1. Answer each question under `## Questions` of
   `horch workflow show wf-research` from the request. Send a question that the
   request does not answer to the operator. Choose the slug: 1 to 5 lowercase
   words with hyphens. If `ai_docs/research/<slug>/` exists, add `-2`, then
   `-3`. The plan needs an answer to `slug` and to `decision`.
2. Create the run. If git tracks `ai_docs/research/` (the command
   `git check-ignore -q ai_docs/research/x` exits 1), the files are pushed with
   the run branch. For private research, use
   `horch ledger run new <slug> --no-push`. Without it, phase 01 stops with
   `BLOCKED:`, and its Check refuses to land the plan.
3. Write the request of the operator, word for word, to a file. Leave out
   details that identify a patient, and any key or password. Write `[removed]`
   in their place.
4. Look at the plan before you write a ticket. This command shows the phases and
   writes nothing: `horch workflow plan wf-research --answer slug=<slug>
   --answer decision='<the decision>' --dry-run`. Add 1 `--answer` for each other
   question whose default does not fit. `breadth=broad`, `paper_code=yes`,
   `reproduce=yes` and `improve=yes` add the phases 03 to 06. Read the phases, and
   correct the answers until they fit the request.
5. Write the tickets in a later command: the same one with `--request @<file> --out
   <dir>` in place of `--dry-run`. It writes `MAP.md`,
   `request.md` and 1 ticket per phase, with the slug in each path. Each ticket
   holds the persona, the skills, the check and the brief of its phase.
6. Queue the map, and run phase 01. Its plan says how many researchers the
   question needs.
   - 1 researcher: phase 02 only.
   - 2 researchers: phases 02 and 03.
   - 3 or more, at most 6 and at most 4 at a time: after the yes of the
     operator, hold the task of phase 07 with `horch ledger hold`. Copy the
     ticket of phase 03 for each one, with the next free evidence number, and
     queue it with `horch ledger add --file <ticket> --primary
     evidence-researcher --fallback opus`. Requeue phase 07 when all copies are
     done.
7. When the plan names other phases than the map, cancel the tasks that wait.
   Plan again into a new folder with the right answers, the same slug and
   `--skip 01`, and queue the new map.
8. Ask the operator the plan gate. Send the path of `plan.md`, a summary, the
   permitted services, the number of researchers, and each experiment with its
   place, time and cost. Record the answer under `## Decisions` of `plan.md`,
   and set its status to `approved`. After a change, ask again.
9. Release the phases that the answer permits. When a worker asks for something
   that the plan does not name, such as a service or a paid resource, ask the
   operator, and record the answer in `plan.md`.
10. After phase 11, give the operator the path of `report.md` and of
   `provenance.md`, the result, and each open finding. For an HTML or PDF copy,
   write 1 more ticket for `research-writer` with the skill `document-preview`.
   When phase 06 kept a change, offer a separate ticket with a review that lands
   `experiments/best.patch`.

## Gate

There is 1 approval stop: the operator approves `plan.md` before phases 02 to 06
start. The research skills have no other stop, with 1 exception: the paid gate. No
command that starts a cost runs before its own yes to the expected cost, also when
the plan names the resource. The approval covers what the plan names:

- the outline, the number of researchers and the permitted services;
- the place, the time limit and the cost limit of each experiment. The default
  place is a local container.

Everything outside the plan needs a new yes.

## Rules for every phase

- Load `research-ground-rules` first, and read `plan.md`. Phase 01 reads
  the request file that its ticket names instead. Do only the part of the plan that your ticket names.
- Write each finding to your evidence file as soon as you have its source, and
  before you open the next source. A stopped worker then loses no evidence.
- Query only the services that `plan.md` permits. Pass them to a search command
  as its fallback flag.
- Write only the files of your phase. A later phase reads them and does not
  change them. After the yes of the operator, only the orchestrator updates
  `plan.md`.
- Grade each finding of a check or a review as Critical, Important or Minor. A
  check that you could not do is `blocked`.
- Each phase writes its files, even when it finds nothing. State what you
  examined.
- For a health subject, phases 07 to 11 follow the health rules of
  `literature-survey`: `horch skills read literature-survey references/health.md`.

## When something fails

| Fault | Response |
|---|---|
| The request file holds no question | Plan again into a new folder with the full request, and queue the new map |
| A researcher stops or is blocked | Start a new worker on the same ticket. It continues from the evidence file |
| An optional phase fails | Go on without it. The provenance record lists it under `Not done` |
| The evidence does not answer the question | Go on to a report with the result `partial` or `blocked`. Do not fill the hole |
| Phase 11 ends with `Verdict: changes` | Do not deliver the report. horch queues a fix for `research-writer` and a new check. After 3 checks, or when a round closes no finding, it asks "Continue?". Send that question to the operator |
