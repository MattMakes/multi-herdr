# Answer a research question with sources

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-research`.

## When to use it

Use it for a question that only several outside sources can answer, when a reader must be able to check the answer:

- A question about literature, papers or science, for example "what is known about X" or "compare the recent papers on X".
- A market, product or technology question whose answer needs several sources.
- A published result that must be compared with its code, reproduced or improved.

Do not use it in these cases:

- You must decide which product to build, for whom and at what price: `wf-product-discovery`.
- You want to know how the code of this project works: give `researcher` 1 ticket with the skill `research-codebase`.
- 1 source answers the question, or you want 1 concept explained: give `evidence-researcher` 1 ticket.
- You need work on funding applications, sales or administration. The workflow answers research questions only.

## What you get

Each file is in `ai_docs/research/<slug>/`.

- `report.md`: the report, with a numbered source for each claim.
- `provenance.md`: the record of the sources used, the sources rejected and the checks that ran, also the failed ones.
- The trail: the plan, the evidence files, the draft, the result of each claim check, the review and the answer to each finding. An optional phase adds its own result file.

The workflow changes no product code and no web page, so it has no demo video. The experiment loop of phase 06 edits project files while it runs. At its end it saves the kept change as `experiments/best.patch` and puts the project files back. The Check of the phase refuses each changed project file. To get the change into your product, ask for a separate ticket with a review that applies the patch.

The report can also say that the evidence does not settle the question.

## Before you start

**Request.** Write the question, and what you know already. Leave out details that identify a patient, and any key or password: write `[removed]` in their place. horch copies the request into the folder of the plan, and each worker reads it there.

**Public or private.** Run `git check-ignore -q ai_docs/research/x`. Exit 0 means that git ignores the folder: the files stay in the main checkout, and nothing is pushed. Exit 1 means that git tracks it: the workers commit the files, and horch pushes them with the run branch. For private research, make the run with `--no-push`, as the first command below does. The Check of phase 01 refuses private research in a tracked folder when the run can push.

**Start.** Make the run, then write the plan:

```
horch ledger run new my-question --no-push
horch workflow plan wf-research --request '<your question>' --answer slug=my-question --answer decision='<the decision>' --dry-run
horch workflow plan wf-research --request '<your question>' --answer slug=my-question --answer decision='<the decision>' --out ai_docs/plans/my-question/
```

Replace `my-question` with a name of 1 to 5 lowercase words with hyphens. Add 1 `--answer` for each question whose default does not fit. For a long request, write it to a file and pass `--request @<file>`.

The second command shows the phases and writes nothing. Read them before you run the third command. It writes `MAP.md` and the tickets, and starts no work. Then tell the orchestrator to queue `ai_docs/plans/my-question/MAP.md`. You can also give the orchestrator your question and the id of this workflow, and it does these steps for you.

**Toolchain.** None for a question that sources answer. An experiment needs what the plan names, normally Docker.

**Access.** The web tools of the host. The workers query only the services that the plan lists. A paid service or machine always needs its own yes, with the expected cost, also when the plan names it.

**Cost.** Unknown: no full run was measured. A narrow question has 7 sessions, and each optional phase adds 1. A fix round after phase 11 adds 2.

## The phases

1. **Plan (01).** The question becomes subquestions, with the evidence that would settle each one. You approve this plan before anyone gathers evidence.
2. **Gather (02 to 06).** These phases run at the same time. Each researcher answers other subquestions and writes each finding at once, so a stopped worker loses no evidence. The comparison with code, the reproduction and the experiment loop run only when you ask for them.
3. **Write (07).** 1 writer joins the evidence. The writer adds no source.
4. **Verify (08, 09).** Another teammate opens the source of each claim. A third one reviews the cited draft as a critical reader does. Nobody checks their own text.
5. **Fix and deliver (10, 11).** The writer answers each finding. The verifier confirms the fixes, and then writes the report and its record. The verifier can ask for changes, and horch then adds a fix and a new check.

## Questions and gates

2 questions have no default: `slug` names the folder, and `decision` says what the answer is for. These answers change the phases:

- `breadth` (default `narrow`): say `broad` for a question that 2 researchers can divide. Phase 03 is then in the plan.
- `paper_code` (default `no`): say `yes` when the answer depends on a paper that has released code.
- `reproduce` (default `no`): say `yes` when a published result must be tested.
- `improve` (default `no`): say `yes` when the question asks for a better measured score.

The others limit the work: `limits`, `services`, `material`, `place` for the machine of an experiment, `reader`, and `private` (default `yes`).

The run stops for you 1 time, before phases 02 to 06: "Do you approve ai_docs/research/<slug>/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment?" Each of these phases holds the same question, and 1 answer of yours releases all of them. The gate has no time limit and no default answer.

Your yes covers what the plan names, and nothing else. When a worker needs another service, a paid resource or another experiment, the orchestrator asks you again and records the answer under `## Decisions` of the plan. No worker changes the plan after your yes: a worker sends the change to the orchestrator.

## When it goes wrong

- **The plan names other optional phases than your answers.** Tell the orchestrator to cancel the tasks that wait, to plan again into a new folder with the right answers, the same `slug` and `--skip 01`, and to queue the new map. The plan of phase 01 stays, and the new map asks the same question.
- **The plan needs 3 or more researchers.** Use at most 6, and at most 4 at a time. After your yes, the orchestrator holds the task of phase 07 with `horch ledger hold <task> "<reason>"`. For each extra researcher it copies the ticket of phase 03, changes the evidence number in the title, the Check, the steps and the last section, and queues the copy with `horch ledger add --file <ticket> --primary evidence-researcher --fallback opus`. When all copies are done, `horch ledger requeue <task> "<reason>"` releases phase 07. The later phases read each `evidence-<n>.md`.
- **Phase 01 is blocked, because private research needs a run with `--no-push`.** Nothing was pushed. Tell the orchestrator to cancel the tasks of this run, to make a new run with `horch ledger run new <name> --no-push`, and to queue the same map there with `horch ledger add-map <MAP.md> --run <name>`. The old run closes after a decision about its worktree: `horch worktree triage`.
- **You say no to the plan.** Say what must change. The orchestrator changes the plan and asks you again. To stop the research, tell the orchestrator to cancel the tasks that wait.
- **`horch workflow plan` says that outputs exist already.** The slug belongs to an earlier research. Choose another slug: add `-2`, then `-3`.
- **A researcher stops or is blocked.** The orchestrator starts a new worker on the same task. It continues from the evidence file.
- **An optional phase fails.** Tell the orchestrator to cancel it and to run `horch ledger unblock` for phase 07. The record lists the phase under `Not done`.
- **The evidence does not answer the question.** The run goes on to a report with the result `partial` or `blocked`. Nobody fills the hole.
- **The review ends with `Verdict: changes`.** This is normal. Phase 10 answers each finding, and phase 11 checks the answers.
- **Phase 11 asks for changes.** The report is not ready. horch adds a fix for `research-writer` and a new check. It stops after 3 checks, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` at the end of `provenance.md` first. Each fix starts from the text of the fix before it. A yes starts 1 more fix and 1 more check. After a no, the orchestrator cancels the waiting check and then the fix, and the result in `provenance.md` stays `blocked`.
- **You want an HTML or PDF copy.** Ask for 1 more ticket for `research-writer` with the skill `document-preview`.

## Next workflow

- `wf-product-discovery`: when the report shows a problem that a product could solve, and you must decide if it is worth the work.
- `wf-design-code-architecture`: when the report compares technologies for an application that you plan.
- `wf-new-feature`: when the report settles how to add 1 capability to a product that exists.
- `wf-research` again, with a new slug: for each open question of the report. Name the old folder in `material`.
