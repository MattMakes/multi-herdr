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

**The brief.** Describe the system, its users and its limits in the request or in a file of the repository, for example `README.md`. State the size that you want: the number of teams and of deployable units. The teammates cannot interview you between the gates, so each gap in the brief becomes an assumption or an open question.

**Check command.** For the full design, pass the DDD validator with `--check`, because the run changes only `ddd/`:

```
horch workflow plan wf-ddd-design \
  --request "Design a booking system for 3 clinics with domain-driven design. The brief is in README.md." \
  --answer depth=full --answer contexts_expected=4 \
  --check 'node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)" validate ddd' \
  --out ai_docs/plans/clinic-design/
```

Write your own words after `--request`. horch keeps them word for word in `request.md`, and each ticket names that file. To see the plan first, use `--dry-run` in place of `--out <folder>`.

**Access.** No phase needs a secret or a production system.

**Cost.** The strategic part is 5 sessions, about 30 USD at list price. The full design has 13 sessions and 3 more for each context. With 2 contexts that is 19 sessions, about 80 USD. These numbers are estimates from other runs, with no repeated work.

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

There are 2 gates, and the run waits for you at each one:

- **DDD Gate 1**, after the strategic part. Open `ddd/review.html` and `ddd/decisions/README.md`. Name your choice for each decision, and answer each blocking question. When you approve and name no other option, the run takes the recommendations. A blocking question has no recommendation, so the run asks you again when an answer is absent.
- **DDD Gate 2**, before the detail. Read `ddd/07-balance/balance.md` and the open questions in `ddd/tickets/MAP.md`. Look first at each unbalanced integration and its remedy. After this gate the number of sessions grows with the number of contexts.

With `depth=strategic` there is no gate in the run. The pull request takes the place of DDD Gate 1: make your choices before you merge it.

## When it goes wrong

- **`plan` stops because the repository has no stack check:** add `--check` with the DDD validator, as in the command above.
- **`plan` asks for `contexts_expected`:** the question has no default. Give a number.
- **You choose another option at Gate 1, and it changes a boundary:** say so before you approve. The orchestrator marks that step as stale and runs it and the later steps again.
- **You choose a remedy at Gate 2 that belongs to an earlier step:** the same rule applies. The tickets must be written again too, because they come from the old contexts.
- **A step stays in the state `draft`:** it has a blocking question. Answer it at DDD Gate 1. For a later step, the orchestrator asks you before the tickets of the detail are written.
- **A check says that a reference is unknown:** 1 step uses an id that an earlier step does not have. The worker corrects its own step. Do not edit the JSON by hand.
- **The last line of `ddd/07-balance/balance-final.md` is `Verdict: changes`:** a contract carries a type of another context, or an integration is still unbalanced. No automatic fix follows, because the fix changes a boundary or a contract that you approved. Read the open lines, then decide with the orchestrator which step runs again. Do not merge the pull request before that.

## Next workflow

- `wf-backend-service`: to build the first context from the implementation plan.
- `wf-data-model`: to design the store of a context.
- `wf-design-code-architecture`: when the application around the contexts still has no structure.
