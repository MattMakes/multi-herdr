# Decide what to build

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-product-discovery`.

## When to use it

Use it when you have an idea, or a live product with no clear next step, and you must decide if it is worth the work. It answers 4 questions: which problem, for whom, at what price, and what proves you wrong. It writes no code.

Use another workflow in these cases:

- The run must also build the app after the idea is tested: `wf-create-app`.
- The requirements are settled, and you want the web app: `wf-web-app`.
- The product exists, and you already know which capability to add: `wf-new-feature`.
- People use your app but find it awkward: `wf-improve-app`.
- You want a cited report on a question, and no decision about a product: `wf-research`.

## What you get

- `docs/discovery/10-decision.md`: your decision, which is go, change or stop, with its reasons, its risks and the next steps.
- `docs/discovery/08-requirements.md`: the requirements of the first version. For a live product, this is the next version.
- `docs/discovery/10-deck.html`: a short slide deck for the people who must agree or pay. You get it after go and change, not after stop.
- The records in `docs/discovery/`: the job, the market with its sources, the interview script, what the interviews prove, the strategy, the price, the metric and the kill criteria. A kill criterion is a result that must make you stop.
- A pull request of the run, when the run has a remote.

The workflow talks to no customer, publishes nothing and changes no product code. It changes no web page, so it has no demo video.

## Before you start

**Request.** Say who has the problem, what these people do today, and what you already know. Name each file that has facts, for example support mails or sales numbers. Say what limits you, such as time or money. Remove the names and contact data of customers from these files when you can.

**A PRD that you already have.** Name its path in the request, or put it as `prd.md` into the folder of the plan. When the skill `grill` wrote it into another folder, name that path. The workflow does not write a second PRD and does not change yours. Phase 08 copies its statements and adds only what is absent. When a statement is too large for a first version, phase 08 keeps it and recommends a smaller scope under "Conflicts and decisions".

**Repository.** The reports land on a git branch. In an empty folder, run `git init` and make 1 commit first. When `docs/discovery/` has the reports of an earlier run, move them first, as the last section of this guide says. If you do not, a phase can pass its check with an old file.

**Public or private.** The reports hold your price, your strategy and what people said. When a run has a remote, horch pushes the reports each time a task lands, and not only at the end. For a public repository, add `--no-push` to the first command below, or tell the orchestrator to do so before it makes the run. Such a run opens no pull request.

**Start.** Make the run, then write the plan:

```
horch ledger run new my-idea --check 'test -s docs/discovery/10-decision.md'
horch workflow plan wf-product-discovery --request '<your idea and what you know>' --answer stage=idea --answer users_reachable=yes --answer network_product=no --out ai_docs/plans/my-idea/
```

Replace `my-idea` with a short name. For a long request, write it to a file and pass `--request @<file>`. The check in the first command is for a repository without code. In a repository with code, give the command that runs its tests.

The second command writes `MAP.md` and the tickets, and starts no work. Then tell the orchestrator to queue `ai_docs/plans/my-idea/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you. To see the plan and write nothing, use `--dry-run` in place of `--out <dir>`.

**Toolchain.** None. The market phase reads public web pages.

**Access.** No account and no secret. The market phase puts no private fact of your request into a web search.

**Your time.** With `users_reachable=yes`, you hold the interviews, each of 30 minutes or less. The run waits for you. 2 interviews are the minimum and show only single stories. Plan 5 or more when the decision is expensive. With `network_product=yes`, talk to 1 or more people from each side, for example a buyer and a seller.

**Cost.** The estimate for an idea with 2 interviews is 9 sessions and 43 USD at list price, with no fix round. A fix round adds about 7 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

1. **Write down what you believe (01, 02).** The first report lists your assumptions, the most dangerous one first. The market report looks at what people pay for today. They run at the same time.
2. **Ask people (03, 04).** The script asks what people did, not what they think of your idea. Then each assumption is supported, contradicted or without evidence. Both phases are off with `users_reachable=no`.
3. **Choose (05, 06, 07).** The segment and the strategy come after the evidence, so that they cannot bend it. Phase 06 is only for a product that needs other users. The kill criteria are written before anyone defends the plan.
4. **Write the requirements (08).** They come late on purpose. Each must-have needs a reason from an earlier report.
5. **Attack the result (09).** A worker who wrote none of the reports looks for claims without evidence, and writes the strongest case for go, for change and for stop.
6. **Decide (10).** You decide. The last worker records it.

## Questions and gates

Answer 3 questions before the run starts:

- `stage` (default `idea`): say `live` when people already use the product. The workflow then uses your present users and numbers.
- `users_reachable` (default `yes`): say `no` when you cannot talk to 2 people who have the problem. The result is then weaker, and the first version becomes a test of the most dangerous assumption.
- `network_product` (default `no`): say `yes` when 1 person alone has no use for the product, for example a marketplace or a chat app.

The run stops for you 2 times. The gates have no time limit and no default answer.

**Before phase 04:** "Are the notes of at least 2 real interviews in the folder notes, next to docs/discovery/03-script.md?" Do these steps before you say yes:

1. Read the script. It is on the run branch, not in your checkout: `git show fleet/my-idea:docs/discovery/03-script.md`.
2. In the main checkout of the repository, and not in a linked worktree, make the notes folder and keep it out of git:

   ```
   mkdir -p docs/discovery/notes
   echo "docs/discovery*/notes/" >> "$(git rev-parse --git-path info/exclude)"
   ```

   The summary of phase 03 has the absolute path of this folder. The star keeps the notes out of git also after you move the reports for a second run.

3. Hold the interviews. Write 1 text or Markdown file for each one, such as `docs/discovery/notes/interview-1.md`. Use the form of the script. Write the role of the person, and no name or contact data.

**Before phase 10:** "Go, change or stop? Read docs/discovery/08-requirements.md and docs/discovery/09-review.md." Show both files with `git show` in the same way. Answer with 1 of the 3 words and your reason. A yes is not an answer here. Phase 10 runs after each of the 3 answers, because it records your decision. So the orchestrator must not cancel it when you say stop.

- **Go:** you accept the requirements and the risks that the review lists.
- **Change:** the problem is real, but the segment, the price or the solution is wrong.
- **Stop:** the evidence is against the idea, or the test costs more than the idea is worth.

The verdict `accept` of the review says that the requirements are honest and complete. It does not say that you must build the product.

## When it goes wrong

- **You cannot get 2 interviews.** Do not say yes, and let nobody invent notes. Tell the orchestrator to cancel the tasks that wait, to plan again into a new folder with `users_reachable=no`, and to queue the new map. The first 2 phases run again.
- **An answer was wrong.** A worker sends a note when a fact contradicts an answer. Do the same: cancel the tasks that wait, plan again with the right answer, and queue the new map.
- **A worker cannot open your PRD.** It asks you for the path. A file that is not in git exists only in the folder where you made it, so give the absolute path.
- **Phase 01 asks if the reports can be public.** Say no when you do not know. The orchestrator then closes this run, makes a new one with `--no-push`, and queues the map again. Phase 02 runs at the same time, so the market report can be on the remote already. It has public facts, but it shows which problem you look at.
- **Phase 04 finds no notes.** They must be in `docs/discovery/notes/` of the main checkout and not in a linked worktree. The worker asks you, and continues after you move them.
- **A report has a name or contact data of a person.** Stop the push first. A later commit that removes the text does not help, because the old commit keeps it. Tell the orchestrator to make a clean branch without that commit.
- **The interviews contradict your PRD.** The PRD does not change. Phase 08 lists each conflict with a recommendation under "Conflicts and decisions". Read that list before you decide.
- **The review asks for changes.** horch adds a fix of the requirements and a new review, at most 2 times. A later review keeps open each line that is not closed. It opens a new line only for a fault that a fix added, or that can change go, change or stop. It puts each other new fault under "Risks for the decision". When the third review still has open lines, horch adds no more fixes. It puts "Phase 09 still asks for changes" before the question of phase 10. Read the open lines `- [ ]` of `docs/discovery/09-review.md`. You can decide with them, because phase 10 records them as risks. Your answer queues no fix. For 1 more fix, do not answer the question of phase 10 yet: tell the orchestrator to queue a fix of the requirements and a new review after it. Answer when that review is done.
- **The review finds a fault in an early report.** The fix changes only the requirements. The fault is in the section "Risks for the decision". When it breaks the case for the product, answer change or stop.
- **`horch ledger run gate` says that the run has no check.** Pass one: `horch ledger run gate --check 'test -s docs/discovery/10-decision.md'`.

## Next workflow

After go:

- `wf-web-app` or `wf-apple-app`: to build the first version. Give `docs/discovery/08-requirements.md` as the request.
- `wf-new-feature`: when the next version of a live product is 1 new capability.
- `wf-create-website`: for a page that explains the product and collects interest before you build it.
- `wf-ddd-design`: when the domain has many rules and more than 1 team.

After change, run `wf-product-discovery` again:

1. Merge the pull request, or the run branch of a run with `--no-push`.
2. Move the old reports, because the next run writes the same files. Your notes move with them and stay out of git:

   ```
   git mv docs/discovery docs/discovery-1
   git commit -m "Keep the reports of the first discovery"
   ```

3. Name `docs/discovery-1/` in the new request, and say what you learned. The old requirements are not a PRD for the new run.

After stop, merge the reports, so that the reason is not lost.
