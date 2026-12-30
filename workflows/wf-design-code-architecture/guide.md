# Design the architecture of a new application

This guide is for the operator who wants the structure of an application settled before anyone builds it. The run writes documents only. It asks for your approval 2 times and writes no product code.

For the phases, teammates and outputs, run `horch workflow show wf-design-code-architecture`.

## When to use it

- An application is not built yet, and you want its layers, its domain lines and its data model settled.
- You must decide between 1 deployable and several services.
- You want to know how much load the first version must carry, and what you can postpone.

Use another workflow in these cases:

- The application exists and is slow or hard to change: `wf-architecture-optimization`.
- The idea itself is not tested with users: `wf-create-app`.
- You want domain-driven design down to the message contracts: `wf-ddd-design`.
- The structure is settled and you want a running service: `wf-backend-service`.

## What you get

All files are in `docs/`:

- The layers, the allowed direction of dependencies and the deployable shape, with the rejected options.
- A map of the business contexts and a glossary.
- `ARCHITECTURE.md`: each requirement of your brief with the part that meets it, the load figures, the first bottleneck, the threats, and a trigger number for each scaling tool that was postponed.
- A data model with its isolation level and a fix for each race.
- The planned modules, and `RELIABILITY.md` with a failure plan for each dependency.
- 1 thin slice, designed as the first end-to-end test and the first CI check.
- The scope of release 1 and the decision log, in `docs/arch/09-v1-cut.md`.
- Your approval, with the version of each file that you approved.

With `many_teams=yes`, you also get `OPERATIONS.md`, which gives each context 1 owning team.

When the repository has a remote, you also get a pull request.

## Before you start

**Toolchain.** None.

**Repository.** The run lands its work on a git branch. In an empty folder, run `git init` and make 1 commit first. When the repository has a remote, horch pushes the run branch each time a task lands, also before your last approval. When the design must stay private, tell the orchestrator to make the run with `--no-push`. Such a run opens no pull request.

**The brief.** Describe the application in the request or in a file of the repository, for example `README.md`. Give each requirement an id, such as `BK-1`. The run then shows for each id which part meets it. Without ids, the run numbers the requirements itself.

**Access.** You need the words that the business uses, and an estimate of users and load. No phase needs a secret or a production system.

**Cost.** The estimate is 9 agent sessions and 43 USD at list price. With `many_teams=yes` it is 10 sessions and about 47 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**The command.** Each question except `many_teams` needs an answer. This command writes `MAP.md` and the tickets, and starts nothing:

```
horch workflow plan wf-design-code-architecture \
  --request 'Design the architecture of the booking service in README.md. Build nothing.' \
  --answer purpose='Course bookings for a climbing hall, with a waiting list' \
  --answer stack='Python and PostgreSQL' \
  --answer users='3,000 customers, about 200 bookings a day' \
  --answer outside_services='1 payment service and 1 email service' \
  --answer source_of_truth='PostgreSQL, no search or reporting copy' \
  --answer owning_teams='1 team' \
  --answer demand_evidence='not checked' \
  --answer time_budget='6 weeks' \
  --answer many_teams=no \
  --check 'test -s README.md' \
  --out ai_docs/plans/booking-design/
```

Write your own words after `--request`. horch keeps them word for word in `request.md`, and each ticket names that file. For a long request, write it to a file and pass `--request @<file>`. To see the plan first, use `--dry-run` in place of `--out <folder>`.

There is no code to test, so `--check` only needs a command that passes in your repository. When the repository has tests already, pass its test command.

Then tell the orchestrator to make the run with the same check command and to queue `ai_docs/plans/booking-design/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The order puts first what later decisions need:

1. **Direction and language.** The direction of dependencies and the words of the business come first, because each later file uses them. When several teams own the application, each context then gets its owner.
2. **Load before data.** The load is sized before the data model, so that the choice of the store follows from numbers and not from habit.
3. **Modules and failures.** These 2 phases run at the same time, because neither needs the other. The next phase compares them and names each contradiction.
4. **Thin slice.** It tests the design on paper: 1 request must pass through every layer.
5. **Cut and approval.** The cut removes what release 1 cannot carry in its time, but no decision that is costly to undo. The approval is a phase of its own, because it needs the finished text. It is also the final review: a new session looks for a requirement that nothing meets, and for files that contradict each other.

## Questions and gates

The run asks 9 questions before it starts. 8 of them need your own words, and you can point to the brief in an answer. `many_teams` has the default `no`. Answer `yes` when 2 or more teams own the application, and name them in `owning_teams`. The 2 answers must agree.

There are 2 gates, and the run waits for you at each one:

- **Before the first phase:** is the demand checked? When it is not, say in your answer that you authorize the work as a risk, and give the name to record. The first file then has that line, and the decision log repeats the risk. A yes with no more text means what your answer `demand_evidence` says. When you do not want the work without evidence, say no: nothing starts, and `wf-create-app` tests the idea first.
- **Before the last phase:** do you approve `docs/arch/09-v1-cut.md`? Read its 3 sections: Cut, Deferred and Decision log. Look first at each requirement that release 1 does not meet in full. Each row of the log names the file with the detail.

The files to read at the second gate are on the run branch, not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/booking-design`. Make a copy of that branch next to your project folder:

```
git worktree add --detach ../booking-design-gate fleet/booking-design
```

Remove the copy after the gate with `git worktree remove ../booking-design-gate`.

## When it goes wrong

- **`plan` stops because a question has no answer:** add `--answer '<question>=<text>'` for each question that the message names.
- **`plan` stops because an output exists already:** a file such as `docs/ARCHITECTURE.md` is there from earlier work. The message prints the commands that move it away. To keep the file and let the run change its own sections, pass `--keep-report <path>`. The check of that phase can then pass with the old text, so read the file at the second gate.
- **The first phase asks what the application is:** neither the request nor the brief names the application and its first feature. Answer the question. The run does not invent one.
- **The first phase says that `owning_teams` and `many_teams` disagree:** when `many_teams` is wrong, tell the orchestrator to cancel the tasks of this map, to plan again with the right answer into a new folder, and to queue the new map in the same run. The first gate asks again.
- **You want changes at the second gate:** do not approve. Tell the orchestrator what must change and in which file. It queues a task for that file and for each later file that used it. The gate stays closed until these tasks land.
- **The last phase asks about a contradiction or a requirement that nothing meets:** let the orchestrator queue the repair, or accept the fault as a risk. An accepted risk is in `docs/arch/10-approval.md` with your approval. There is no automatic fix, because a repair can change a decision that you approved. After a repair, the phase names the changed files and asks for a new yes.
- **The domain needs more depth than 1 context map:** stop at the second gate and plan `wf-ddd-design` in its place.

## Next workflow

- `wf-backend-service`: to build a service from the thin slice.
- `wf-web-app`: to build a web application from it.
- `wf-data-model`: to turn the data model into a schema with a tested migration.
- `wf-architecture-optimization`: later, when the built system has real load.
