# Design a system with domain-driven design

This guide is for the operator who wants the design of a system before anyone builds it. The run takes 1 workspace, `ddd/`, through the 10 steps of domain-driven design (DDD). It stops 2 times for your approval. It writes no product code.

For the phases, teammates and outputs, run `horch workflow show wf-ddd-design`.

## When to use it

- You start a system with several parts, and you do not know where 1 part ends and the next one starts.
- 1 word means different things to different people in your domain, for example "order" or "customer".
- You want contracts between the parts before several teams or agents build them at the same time.
- You want only the strategic part: which contexts exist, and which one deserves the most work.

Use another workflow in these cases:

- The architecture is open and you did not ask for DDD: `wf-design-code-architecture`.
- The domain is clear and you want a running service: `wf-backend-service`.
- Only the stored data needs a model: `wf-data-model`.
- You do not know yet if users need the product: `wf-product-discovery`.

For 1 small service with 1 team, the full design is often more than you need. Choose `depth=strategic`, or start with the build.

## What you get

Everything is in `ddd/`. With both depths:

- The purpose, the event storm, the bounded contexts with their context map, and the core domain chart. Each step has a Markdown file for people and a JSON file for the next step.
- A glossary.
- 1 file with 3 options and a recommendation for each open decision, and the list `ddd/decisions/README.md`.
- The review page `ddd/review.html`. It opens in a browser with no server.

With `depth=full`, also:

- The message flows, the teams and the deployable units.
- A balance report that shows which contexts depend too much on each other, before and after the detailed design.
- For each context, its canvas and its code design. For each message that crosses a boundary, a schema and an example.
- The implementation plan `ddd/09-code/implementation-plan.md`. Its first part, Slice 0, has the tests that protect the boundaries.

The run ends with a pull request.

## Before you start

**Toolchain.** You need `node`, version 18 or newer. The steps install nothing.

**Repository.** The run lands its work on a git branch. In an empty folder, run `git init` and make 1 commit first. When the repository has a remote, horch pushes the run branch each time a task lands, also before your first approval. When the design must stay private, tell the orchestrator to make the run with `--no-push`. Such a run opens no pull request.

**The brief.** Describe the system, its users and its limits in the request or in a file of the repository, for example `README.md`. State the size that you want: the number of teams and of deployable units. The teammates cannot interview you between the gates, so each gap in the brief becomes an assumption or an open question.

**Check command.** Pass the DDD validator with `--check`, because the run changes only `ddd/`:

```
horch workflow plan wf-ddd-design \
  --request 'Design a booking system for 3 clinics with domain-driven design. The brief is in README.md.' \
  --answer depth=full --answer contexts_expected=4 \
  --check 'node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)" validate ddd' \
  --out ai_docs/plans/clinic-design/
```

Write your own words after `--request`. horch keeps them word for word in `request.md`, and each ticket names that file. To see the plan first, use `--dry-run` in place of `--out <folder>`.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to make the run with the same check command and to queue `ai_docs/plans/clinic-design/MAP.md`. The run needs the check for its last gate, also with `depth=strategic`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Access.** No phase needs a secret or a production system.

**Cost.** The strategic part is 5 sessions, about 30 USD at list price. The full design has 13 sessions and 3 more for each context. With 2 contexts that is 19 sessions, about 55 USD. Each further context adds about 3 USD. These numbers are estimates from other runs, with no repeated work.

## The phases

Each step reads the JSON of the steps before it, so the steps run in sequence. The order goes from cheap decisions with a large effect to expensive details:

1. **Strategic part.** Purpose, events, contexts, core domain. An error here costs 1 edit now and a new design later. A separate teammate then prepares each open decision for you.
2. **Structure.** Message flows, teams and deployable units, then the first balance run. It finds contexts that are too dependent on each other while a move is still cheap.
3. **Detail.** Each context gets its own ticket in each of 3 steps: canvas, code design, contracts. The contexts of 1 step run at the same time, and a merge ticket closes the step.
4. **Second balance run.** It is the final review. It checks the finished contracts against the boundaries that you approved.

## Questions and gates

The run asks 2 questions before it starts:

- `depth`: `strategic` stops after the open decisions, and `full` goes to the contracts. This is not the depth `light`, `standard` or `deep` that `ddd/manifest.json` shows. The first step chooses that one from the size of the system. Name it in the request if you want a specific one.
- `contexts_expected`: your guess for the number of bounded contexts. It is not a target. When the design finds another number, it says why.

Between the gates the run asks you no design question. A choice takes the recommended option, and `ddd/decisions/README.md` lists it as an assumption. You confirm or change it at the next gate. The orchestrator asks between the gates only when a wrong guess cannot be undone. When it adds a task beside the phases, the ticket names the phase and the reason in `## Context`.

There are 2 gates, and the run waits for you at each one. The files to read are on the run branch, not in your project folder. Make a copy of that branch next to your project folder, and read the files there. `horch ledger status` prints the name of the branch, for example `fleet/clinic-design`:

```
git worktree add --detach ../clinic-design-gate fleet/clinic-design
```

Remove the copy after the gate with `git worktree remove ../clinic-design-gate`, and make a new one for the next gate.

- **DDD Gate 1**, after the strategic part. Open `ddd/review.html` and `ddd/decisions/README.md`. Name your choice for each decision, and answer each blocking question. When you approve and name no other option, the run takes the recommendations. A blocking question has no recommendation, so the run asks you again when an answer is absent.
- **DDD Gate 2**, before the detail. Read `ddd/07-balance/balance.md`, the assumptions in `ddd/decisions/README.md` and the open questions in `ddd/tickets/MAP.md`. A yes takes each recommendation and keeps each assumption. When you want another option, say so before you approve, because the tickets must change first. After your yes, the orchestrator queues these tickets. After this gate the number of sessions grows with the number of contexts.

With `depth=strategic` there is no gate in the run, and no phase records your choices. To go on to the full design, merge the pull request. Then plan the remaining phases with the same request and check into a new folder:

```
horch workflow plan wf-ddd-design --skip 01,02,03,04,05 \
  --request '<the same request>' --answer depth=full --answer contexts_expected=4 \
  --check 'node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)" validate ddd' \
  --out ai_docs/plans/clinic-design-full/
```

This run starts at DDD Gate 1. Give your choices there, and its first phase records them.

## When it goes wrong

- **`plan` stops because the repository has no stack check:** add `--check` with the DDD validator, as in the command above.
- **`plan` asks for `contexts_expected`:** the question has no default. Give a number.
- **You choose another option at Gate 1, and it changes a boundary:** say so before you approve. The orchestrator queues new tasks for that step and the later ones. The worker of the first task marks the step as stale. The gate stays closed until these tasks land.
- **An integration is unbalanced before Gate 2:** the last phase refuses such a design, so no ticket for the detail is written yet. The run takes the recommended remedy, and the step that owns it and the later steps run again. Gate 2 shows the choice as an assumption.
- **You choose an option at Gate 2 that belongs to an earlier step:** the same rule applies. The tickets must be written again too, because they come from the old contexts.
- **A step stays in the state `draft`:** it has a blocking question. Answer it at DDD Gate 1. A later step takes the recommended answer as an assumption, and Gate 2 shows it.
- **A check says that a reference is unknown:** 1 step uses an id that an earlier step does not have. The worker corrects its own step. Do not edit the JSON by hand.
- **The last line of `ddd/07-balance/balance-final.md` is `Verdict: changes`:** a contract carries a type of another context, an integration is still unbalanced, or a step has a blocking question. No automatic fix follows, because the fix changes a boundary or a contract that you approved. Nobody asks you during the run: the orchestrator names each fault in the message of the pull request and in its final report. Read the open lines, then decide with the orchestrator which step runs again. Do not merge the pull request before that.

## Next workflow

- `wf-backend-service`: to build the first context from the implementation plan.
- `wf-data-model`: to design the store of a context.
- `wf-design-code-architecture`: when the application around the contexts still has no structure.
