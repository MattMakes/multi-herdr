# Redesign a web product

This workflow gives a web product that exists a new look. Its functions, routes and content stay. This guide is for the operator who starts the run. `horch workflow show wf-redesign` prints the questions, the phases, the teammates and the outputs.

## When to use it

- The product works, and its look is the problem: it is dated, generic, or different on each page.
- The product runs in a browser, and you can start it on this computer.
- Its tests pass now.

Use another workflow in these cases:

- Users cannot finish a task, and the look is not the cause: `wf-improve-app`.
- A marketing page must turn more visitors into buyers: `wf-improve-website`.
- You want a new or a changed function: `wf-new-feature`.
- There is no product yet: `wf-web-app` for an application, `wf-create-website` for a site.

## What you get

- The product in the new look, with 1 set of tokens and shared components.
- Tests that hold each route, function and text. They stay in the repository after the redesign.
- `docs/redesign/06-direction.md`: the direction with its exact values. Later work on the product can follow it.
- `docs/redesign/13-review.md`: the scores before and after, with a pair of screenshots for each page.
- The other records of the work in `docs/redesign/`. Your answers decide which ones.
- `docs/release-check.md`, with the rollback steps and the open risks.
- A demo video when you do not refuse it. `docs/demo/README.md` gives its path and length.
- The updated user docs, and a pull request when the repository has a remote.

The screenshots and the prototypes are not in git. They are in the folder of the plan, for example `ai_docs/plans/my-redesign/07-prototypes/`. Keep that folder until you have merged the redesign.

The workflow does not merge, deploy or publish anything.

## Before you start

**Request.** Say who uses the product, on which devices, and which pages are in scope. Say if the brand stays or if the whole look is free. When 1 of these is absent, the first worker asks you.

**Brand and references.** Give the paths of your logo, fonts, colours and style guide. For a product that you like, give its address or a screenshot, and say what you like about it. The workers take ideas from it and copy nothing.

**Text.** The words stay as they are. When you want other words on a page, write the old and the new words in the request.

**Repository.** The project is a git repository with 1 or more commits. When the repository has the records of an earlier run, for example in `docs/redesign/`, `plan` writes nothing and prints the commands that move them to `docs/earlier-runs/`. Run these commands, then run `plan` again.

**Check command.** horch finds the check of a Rust, Godot or Swift repository. For another repository, pass the command that runs all its tests with `--check`. It must pass now.

**Toolchain.** The host needs `node` and Chrome. The focus measure also uses Firefox and WebKit, for example from Playwright, and a report names an engine that cannot run. The demo step also needs `ffmpeg` and `python3`. To see which program is absent, run this command:

```
horch workflow check wf-redesign --tools
```

Your product also needs its own tools.

**Access.** No phase needs a production secret or live data. The workers use a local copy with made data. When a page needs a login, name a test account in the request and say where its password is, for example in which environment variable. Do not write the password in the request.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, also before your approval. When nobody must see the new look yet, tell the orchestrator to start the run with `--no-push`. Such a run opens no pull request.

**Cost.** The estimate for a product with 1 page, with new motion and no council, is 21 sessions and 72 USD at list price. The council adds 3 sessions, and so does the marketing page. One more round after the last review adds about 16 USD, because the fix gets a full code review. More pages cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** Look at the plan first. This command writes nothing:

```
horch workflow plan wf-redesign --answer council=no --answer motion=yes --answer marketing_page=no --check '<your test command>' --dry-run
```

This command writes `MAP.md` and the tickets, and starts nothing:

```
horch workflow plan wf-redesign --request '<the product, its users, the pages and the brand>' --answer council=no --answer motion=yes --answer marketing_page=no --check '<your test command>' --out ai_docs/plans/my-redesign/
```

Replace `my-redesign` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to queue `ai_docs/plans/my-redesign/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

1. **Know what you have.** The audit scores the old look and lists what must stay. A second worker writes tests that fail when a route, a function or a text changes. Both come first, because after the restyle nobody can see the old product as it was.
2. **Decide the look.** With the council, 3 workers propose a direction, and none of them reads the others. A director then writes 1 direction with exact values. Prototypes show it on the main screens. A change costs 1 file here, and many files later.
3. **Build from the shared parts to the screens.** Tokens and components come before the pages, so that all pages look like 1 product. The marketing page and the motion come after the pages, because they use the same parts.
4. **Correct what people cannot see.** The phase for accessibility and speed comes after the last visual change. An earlier test would judge pages that still change.
5. **Judge.** The last review compares the product with the direction and with the old screenshots. Its worker built nothing.

The phases that build the components and the screens, the phase for accessibility and speed, and the last review each measure the keyboard focus in Chromium, Firefox and WebKit at 320, 390, 768 and 1440 px, because a page can be correct in 1 engine and wrong in another. Their check fails when a report leaves out an engine or a width and does not name the engine as missing.

## Questions and gates

Answer 3 questions before the run starts:

- `council`: say `yes` when the look is open and you want an unusual one. Say `no` when you have a brand or a clear reference. When 1 of the 3 models is not available, another seat takes its place, and 2 proposals can come from the same model.
- `motion`: say `yes` when you want new motion, for example when an item comes or goes. With `no`, the motion that the product has now stays. In both cases, the pages respect a person who asked the system for less motion.
- `marketing_page`: say `yes` when the product has a public page that sells it, and that page must be rebuilt. Its words and claims stay. With `no`, a public page in scope gets the new look like each other page.

The run stops at these gates:

- **Before the build**, horch asks "Approve the direction in docs/redesign/06-direction.md and the prototypes?". This is the last cheap moment to change the look. The gate has no default answer.
- **Before the demo**, horch asks "Create a demo video of the changes?". With no answer in 30 seconds, the answer is yes.

At the first gate, look at the images in the folder `07-prototypes/` of the plan. The direction is on the run branch, and not in your project folder. `horch ledger status` prints the name of the branch, for example `fleet/my-redesign`. This command prints the direction:

```
git show fleet/my-redesign:docs/redesign/06-direction.md
```

Read 2 sections with care. "Text changes" lists each word that changes. "Operator choices" lists each new dependency and each font with its licence. You can approve with a condition, for example "yes, but without the new font". The builder gets your exact words. `docs/redesign/08-system.md` starts with them, and the last review judges each condition.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **The first worker asks about an answer.** It compares `motion` and `marketing_page` with the product. When 1 is wrong, tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder, and queues the new map. A finished phase runs again and writes its report again. Do not use `--skip` for it, because the later tickets then do not name its report.
- **You do not like the direction.** Do not approve it. Say what is wrong and what you like, with a reference when you have 1. The orchestrator queues a new direction and new prototypes, and asks you again. The tests and the audit stay valid.
- **The prototypes are HTML files and not images.** The worker had no tool that makes images. Open the files in a browser. They show the same direction.
- **An image and the direction differ.** The direction wins. `docs/redesign/07-prototypes.md` lists each difference.
- **A pin test fails during the build.** The restyle changed something that must stay. The builder corrects the page, and not the test. A test gets a new expected value only for a line of "Text changes", or for a name that a screen reader needs. `docs/redesign/12-a11y-speed.md` lists the second kind under "Pin changes".
- **A worker finds a fault in a function.** It lists the fault and does not correct it. Correct it in its own run with `wf-bug-fix`, after the redesign has landed.
- **The last review asks for changes.** horch queues a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` in `docs/redesign/13-review.md` first. A yes accepts them: the run goes on, and horch queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.
- **You want the old look back after the merge.** Revert the pull request. A redesign changes no stored data. `docs/release-check.md` has the steps.

## Next workflow

- `wf-release-readiness`: before you release the new look.
- `wf-improve-app`: when users still cannot finish a task.
- `wf-improve-website`: when the marketing page must turn more visitors into buyers. Start with "Ideas for later" in `docs/redesign/10-landing.md`.
- `wf-bug-fix`: for the faults that this run listed and did not correct.
- `wf-video`: for a launch film of the new look.
