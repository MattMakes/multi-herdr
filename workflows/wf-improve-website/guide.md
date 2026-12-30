# Improve a website

This workflow finds out why the visitors of a live site leave, corrects the pages, and gives you a verdict before you release. This guide is for the operator who starts the run. `horch workflow show wf-improve-website` prints the questions, the phases, the teammates and the outputs.

## When to use it

- The site is live and gets visits, and few visitors sign up, buy or do what the page asks.
- Visitors leave at once, or a redesign did not help.
- You have the source of the site and some evidence from visitors.

Use another workflow in these cases:

- There is no site yet: `wf-create-website`.
- The product is an application behind a login: `wf-improve-app`.
- Only the look must change, and the words stay: `wf-redesign`.

## What you get

- The corrected pages: a clear main action, readable type, a message that names the offer, and fixes for speed, accessibility and search.
- `docs/METRICS.md`: the path of a visitor with its weak steps, each marked observed or assumed.
- `docs/WEBSITE.md`: the objections of visitors with an answer for each, and the last review with its verdict.
- `docs/EXPERIMENTS.md`: the ideas in order of value, each with the metric that judges it.
- `docs/POSITIONING.md`: the pitch, each text that changed with its old words, and a 5-second question that you can ask real people.
- The records of the work in `docs/web/`, with the source of each claim and the speed before and after.
- `docs/web/09-release.md`: your decision, and when to read the main metric again.
- A demo video, when you do not refuse it. `docs/demo/README.md` gives its path and length.
- The updated user docs, and a pull request when the repository has a remote.

The workflow does not merge, deploy or publish the site, and it starts no test with visitors. It cannot promise more sign-ups. Only the numbers after your release show that.

## Before you start

**Request.** Name the page and the 1 action that it must get from a visitor. Name each claim, label, address and element id that must stay.

**Evidence.** Collect what visitors did or said: analytics, recordings, survey answers, interviews, support mail or reviews. Put it in files, and know the source of each one. A worker sees only the committed files of the project. For a file that git does not track, give its full path, and the workers do not commit it. 1 real source is enough to start. A goal or an opinion is not evidence.

**Repository.** The project is a git repository with 1 or more commits, and it holds the source of the site.

**Check command.** Pass the command that checks the site with `--check`. It must pass now, or fail only because of a fault of the page that this run can correct.

**Toolchain.** The host needs `node` and Chrome. The demo step also needs `ffmpeg` and `python3`. Your site also needs its own tools. To see which program is absent, run this command:

```
horch workflow check wf-improve-website --tools
```

**Access.** The workers use a local copy of the site. No phase needs a production secret, a real payment or a real account.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, also before your release decision. The branch has your visitor numbers and objections. Take names and contact data out of the evidence first. When other people must not read the branch, tell the orchestrator to start the run with `--no-push`. Such a run opens no pull request.

**Cost.** The estimate for 1 landing page is 21 sessions and 76 USD at list price. One more round after the last review adds about 13 USD. More pages cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** All 6 questions need an answer in your words. Look at the plan first. This command writes nothing:

```
horch workflow plan wf-improve-website \
  --answer page_and_action='<the page, and the 1 action>' \
  --answer numbers='<the analytics or funnel numbers, or none>' \
  --answer visitor_evidence='<surveys, recordings, mail, or none>' \
  --answer weekly_visits='<about how many>' \
  --answer documents='<paths of brand or positioning notes, or no>' \
  --answer source_and_check='<the folder of the site, and the check command>' \
  --check '<your check command>' --dry-run
```

To write `MAP.md`, `request.md` and the tickets, run the same command with these 2 flags in place of `--dry-run`. It starts nothing:

```
  --request '<your request>' --out ai_docs/plans/my-site/
```

Replace `my-site` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to make the run with the same check command, because the last gate of the run uses it, and to queue `ai_docs/plans/my-site/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The code phases change the same pages, so they run one after the other. The number of a phase is its name and not its place: 06 runs after 07.

1. **Find the cause (01, 02).** The diagnosis comes first, because nobody can judge a change that has no finding behind it. Each later change cites a finding. The usability audit then rates the old page.
2. **Make the page clear (03, 04).** The layout puts the main action first. The type follows, because its sizes depend on the layout.
3. **Say it better (05, 07).** The message comes before the details of the copy. Phase 07 then compares each claim with its source.
4. **Measure and repair (06).** Speed, accessibility and search come after the last change of the words, so that the measurements are true for the final page. This phase also closes the serious usability issues that are left.
5. **Judge and decide (08, 09).** A worker who built nothing walks the path of a visitor and gives the verdict. The release decision is yours.

The user docs and the demo close the work.

## Questions and gates

The 6 questions have no default, and no answer switches a phase off. Write "none" when you have no numbers or no notes.

The run stops at these gates:

- **Before the diagnosis (01)**, horch asks "Supply visitor evidence (analytics, surveys, recordings or interviews), name its source, and say if each page behind the main action that this repository does not hold works today?". Answer with the path of each file and its source. When the main action opens a page on another host, for example a sign-up service, say if that page works. No worker opens it, so only you can decide about it, and the section "Sign-off" of the last review names it.
- **Before the release decision (09)**, horch asks "Release now? Phase 08 must show PASS with no open blocker.". Read the section "Sign-off" of `docs/WEBSITE.md` first. A yes records your decision. You publish the site yourself after the merge.
- **Before the demo**, horch asks "Create a demo video of the changes?". With no answer in 30 seconds, the answer is yes.

The first 2 gates have no time limit and no default answer. The files are on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/my-site`. This command prints 1 file:

```
git show fleet/my-site:docs/WEBSITE.md
```

A phase with nothing to do runs, and says so in its file. When the body text is already easy to read on a phone and on a laptop, phase 04 changes no code and writes the values in `docs/web/04-typography.md`. Only you, the operator, can ask to leave out a phase. The orchestrator adds `--skip <id>` only for a phase that you named. Do not leave out phase 01, 06 or 08. Good speed numbers are no reason to leave out phase 06, because it also holds the accessibility and search audits.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **`plan` says that outputs exist already.** They are often the documents of `wf-create-website`. Run the commands that the message prints, and plan again. The workers read the moved files in `docs/earlier-runs/`, so name that folder in the answer `documents`.
- **The check fails before the run starts.** No code phase can land with a red check. Phase 01 lists the cause, and phase 03 closes it first, for example a page with no title. Correct a cause outside the site yourself before you start.
- **There is no observed evidence.** Phase 01 asks you and does not finish, and the later phases wait. Bring 1 real source, for example the server log or 5 support mails.
- **The page has few visits.** Do not expect a test to give a clear number. Use interviews and recordings. Phase 01 says which evidence replaces the test.
- **An answer was wrong.** Tell the orchestrator the right one. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder, and queues the new map.
- **A claim has no source.** Phase 07 cuts or replaces it, but it keeps a claim that you supplied and lists it under "Open points" in `docs/web/07-copy-claims.md`, with its recommendation. The question of the release gate names this report. Phase 08 names the claim in its report and does not hold the release for it. Decide at the gate: give the source, keep the claim, or tell the orchestrator to cut it before you say yes. A claim that phase 08 shows to be false is an open finding, so the verdict is HOLD.
- **You do not like a new text.** `docs/POSITIONING.md` and `docs/web/07-copy-claims.md` name the changed texts. Tell the orchestrator before phase 08 ends, because that review judges the final words.
- **Phase 08 says HOLD.** horch queues a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Phase 08 still asks for changes after 3 rounds. Continue? Then the gate of the task: Release now?". This is 1 question for 2 gates, and 1 yes answers both. Read the open lines `- [ ]` in `docs/WEBSITE.md` first. A yes queues no fix: phase 09 then records "no release", and the run goes on to the docs and the demo. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.
- **You do not want to release.** Do not say yes at the gate. Tell the orchestrator what must change. It queues a fix and a new review, and asks you again.
- **The numbers do not improve after the release.** `docs/web/09-release.md` names the value that means "go back". Revert the pull request and publish again. Then try the next idea of `docs/EXPERIMENTS.md`.

## Next workflow

- `wf-improve-app` when visitors sign up and then leave the product.
- `wf-create-website` when the diagnosis shows that the offer itself is wrong.
- `wf-redesign` when the site needs a new look on all its pages.
- `wf-release-readiness` when the site ships as part of a larger release.
