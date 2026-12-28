# Create a website

This workflow makes a new promotional website or 1 landing page, from the positioning to a site that is ready to publish. This guide is for the operator who starts the run. `horch workflow show wf-create-website` prints the questions, the phases, the teammates and the outputs.

## When to use it

- The site does not exist yet, or you throw the old page away. The folder can be empty.
- The site has 1 job: it moves a visitor to 1 main action.
- You can name facts about the product that are true.

Use another workflow in these cases:

- The site is live and few visitors act: `wf-improve-website`. It starts from your visitors.
- The site exists, and only its look must change: `wf-redesign`.
- You want an application and not a site: `wf-create-app`, or `wf-web-app` when the scope is settled.

## What you get

- The pages of the site, with tokens and components in code, and a check command.
- `docs/MARKETING.md`, `docs/CUSTOMER.md` and `docs/POSITIONING.md`: the customer, the message, and each claim with its source.
- `docs/DESIGN.md`: the visual direction.
- `docs/WEBSITE.md`: the objections with their answers, and the events that track the main action.
- The records of the work in `docs/site/`: copy, type, components, accessibility and the reviews. Your answers decide if a lead quiz and the files for crawlers are there.
- `docs/site/13-confirm.md`: the last review, with its verdict.
- `docs/release-check.md`, with the rollback steps and the open risks.
- A demo video, when you do not refuse it. `docs/demo/README.md` gives its path and length.
- The updated user docs, and a pull request when the repository has a remote.

The workflow does not merge, deploy or publish the site. It buys no font, no address and no service.

## Before you start

**Request.** Say what the product is, who the site is for, and what a visitor must do on it. Name the public address of the site and the address of the main action. Name each label, folder or element id that must have an exact name.

**Facts.** Write down the claims that the site can make, with a source for each one. The site uses only these. When you have no reviews and no logos, say so. For more than a few facts, write a file in the repository and name it in the request.

**Brand.** Give the paths of your logo, fonts and colours when you have them. With none, a worker chooses the look.

**Repository.** The project is a git repository with 1 or more commits. In an empty folder, run `git init` and make 1 commit first. When the repository has the reports of an earlier run, `plan` writes nothing and prints the commands that move them. Run these commands, then plan again. To keep your own `docs/MARKETING.md` or `docs/DESIGN.md` as a start, pass `--keep-report` with its path.

**Check command.** For an empty folder, pass `--check 'sh scripts/check.sh'`, and phase 06 writes that file. For a repository that has a check, pass its command. It must pass now.

**Toolchain.** The host needs `node` and Chrome. The demo step also needs `ffmpeg` and `python3`. To see which program is absent, run this command:

```
horch workflow check wf-create-website --tools
```

**Access.** No phase needs a production secret or real customer data. For a lead quiz, know which service keeps the addresses and sends the emails, and have your privacy policy ready. The workers test with a made address and send no email.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, also before your approval. The branch has your customer notes and your positioning. When other people must not read them, tell the orchestrator to start the run with `--no-push`. Such a run opens no pull request.

**Cost.** The estimate for 1 landing page that crawlers must find, with no quiz, is 25 sessions and 88 USD at list price. A lead quiz adds 3 sessions and about 9 USD. One more round after the last review adds about 13 USD. More pages cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** Eight of the questions need an answer in your words. Look at the plan first. This command writes nothing:

```
horch workflow plan wf-create-website \
  --answer offer='<what the site offers, and who pays>' \
  --answer earlier_documents='<paths, or no>' \
  --answer conversion_goal='<the 1 action of a visitor>' \
  --answer site_size='<1 landing page, or the pages>' \
  --answer stack='<the stack and the folder>' \
  --answer proof='<the proof that exists, or none>' \
  --answer visual_craft='<how much the look matters>' \
  --answer findable_pages='<the pages, and if AI companies can train on them>' \
  --answer lead_quiz=no --answer must_be_found=yes \
  --check 'sh scripts/check.sh' --dry-run
```

To write `MAP.md`, `request.md` and the tickets, run the same command with these 2 flags in place of `--dry-run`. It starts nothing:

```
  --request '<your request>' --out ai_docs/plans/my-site/
```

Replace `my-site` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to make the run with the same check command, because the last gate of the run uses it, and to queue `ai_docs/plans/my-site/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The phases run one after the other, because each one uses the result of the one before it.

1. **Decide what the site says (01, 02, 03).** The message comes before the look. A page that is styled first hides a weak offer. The list of claims comes first of all, because each later text is compared with it.
2. **Decide how it looks (04, 05).** The direction follows the finished copy, so that the layout fits the real text.
3. **Build it (06).** The tokens and the components come before the pages, so that a later fix lands in 1 place.
4. **Make it work for visitors (07, 08, 09, 10).** Accessibility comes first, because the later phases add to pages that already work with a keyboard. The quiz has its own security review, because it is the only part that takes data from a visitor. The files for crawlers come last, when all pages exist.
5. **Judge, cut and confirm (11, 12, 13).** A worker who built nothing reviews the site. You approve its cuts, and a builder applies them. The builder also writes a verdict about its own work, and that is not a proof. So phase 13 looks at the site again in a new session and gives the last verdict.

The user docs, the release check and the demo close the work.

## Questions and gates

Two answers switch a phase on. Without an answer, both are `no`:

- `lead_quiz`: say `yes` only when the goal is a lead from a quiz, or when you want a quiz that asks for an email address.
- `must_be_found`: say `yes` when search engines or AI crawlers must find the site. With `no`, the site has no robots rules, no sitemap and no `llms.txt`.

The first worker compares these 2 with your other answers, and asks you about a difference. In `findable_pages`, also say if AI companies can train on your text. That choice is yours, and phase 10 asks you when it is absent.

The run stops at these gates:

- **Before the message (02)**, horch asks "Confirm the target audience, positioning and true factual claims in docs/MARKETING.md?". Read each line under "Claims". A claim that you let through here can be on the site. When 1 line is wrong, say so in your answer, for example "yes, but remove the claim about speed". Phase 02 then corrects the file. When the customer or the main action is wrong, do not say yes: give the orchestrator the right one, as for "An answer was wrong" below.
- **Before the last changes (12)**, horch asks "Approve the cuts and blocking fixes of the phase 11 review for release?". Read `docs/site/11-finish-gate.md`. You can approve a part, for example "yes, but keep C2". Name the ids. The site is then changed as you say, and phase 13 judges it against your answer. A blocking fix that you refuse stays in `docs/release-check.md` as an open risk.
- **Before the demo**, horch asks "Create a demo video of the changes?". With no answer in 30 seconds, the answer is yes.

The first 2 gates have no time limit and no default answer. The files are on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/my-site`. This command prints 1 file:

```
git show fleet/my-site:docs/MARKETING.md
```

You can leave out phase 01 with `--skip 01` only when `docs/CUSTOMER.md` and `docs/MARKETING.md` exist and hold what that phase writes. Do not skip phase 06, 07, 11, 12 or 13.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **An answer was wrong.** Tell the orchestrator the right one. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder, and queues the new map.
- **A claim has no source.** Cut it, or give the source. No phase puts a claim on the site that is not in `docs/MARKETING.md`.
- **A claim is wrong after the build.** Tell the orchestrator to correct `docs/MARKETING.md` and `docs/site/03-copy.md` first, and then the page and the check. The check looks for each claim of the copy on the site.
- **You do not like the look.** There is no gate after phase 04. Read `docs/DESIGN.md` when it lands, and stop the run before phase 06 when it is wrong. A change costs 1 file there, and each page later.
- **Phase 10 asks for the public address.** The sitemap needs it. Give the address that the site will have, also when it is not live yet.
- **The published quiz shows an error.** It has no address or key of your email service. `docs/site/09-lead-quiz.md` names each setting. Set them on your host, and never in git.
- **Phase 11 says HOLD.** That is normal, and it starts no fix loop. Phase 12 applies the fixes that you approve.
- **Phase 12 cannot close an item.** It asks you. Drop the item, or accept another fix.
- **Phase 13 says HOLD.** horch queues a fix and a new review. It stops after 2 reviews and asks "Continue?". Read the open lines `- [ ]` in `docs/site/13-confirm.md` first. A yes accepts them: the run goes on, and horch queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.
- **The published site must go back.** The workflow did not publish it, so use the way back of your host. `docs/release-check.md` has the steps for the repository.

## Next workflow

- `wf-improve-website` when the site has visitors and numbers.
- `wf-release-readiness` when the site ships as part of a larger release.
- `wf-security-audit` when the quiz keeps many addresses.
- `wf-video` for a launch film.
