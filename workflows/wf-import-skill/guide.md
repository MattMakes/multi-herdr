# Import an outside skill

This workflow brings a skill that somebody else wrote into horch. It checks the skill for risks, writes it again in our own words, and measures it before you decide to keep it. This guide is for the operator who starts the run. `horch workflow show wf-import-skill` prints the questions, the phases, the teammates and the outputs.

## When to use it

- You found a skill in another repository, a folder or an archive, and you want it to ship with horch.
- You do not trust the source yet, or its licence does not let you copy the text.
- You work in a checkout of the multi-herdr repository. The new skill becomes a folder in `skills/`.

Use another workflow in these cases:

- The source is an application and not a skill: `wf-recreate-app`.
- The skill is your own idea and has no outside source: `wf-new-feature`.

## What you get

- The new skill in `skills/<id>/`, with a new name, its own text and its graph.
- The link of the skill to the teammates that you name.
- `docs/cleanroom/<name>/`: the source, its version, its licence, the specs that the writer used and the result of the security sweep.
- `eval-results/<id>/`: the first evaluation record (ER) of the skill, which says how well agents follow it.
- The reports of the 5 phases in `docs/skill-imports/`. `04-evaluation.md` has the numbers for your decision, and `05-decision.md` has the decision.
- The user docs, the changelog fragment, and a pull request when the repository has a remote.

The workflow does not copy the source, run it, or install it on your computer. It does not merge or release anything. It is not legal advice.

## Before you start

**Request.** Name the source, say what you want the skill for, and name each part that you do not want. When the source has several skills, name the ones to import. Each skill is written, reviewed and measured apart, so the cost grows with their number. Also write this sentence: "Only the import tool of step 1 reads the source. No worker opens it." The worker who writes the docs gets your request, but not the rules of the phases.

**Repository.** Start in a multi-herdr checkout with a clean main branch. The checks must pass now.

**Check command.** Each phase that changes files runs the command in "Start". It tests what an imported skill can break: the build, the prompt oracles, and each test of `horch-core` and `horch` that names a skill, a teammate, the roster, the catalog or a briefing. Do not use `cargo test --workspace` for the phases: on a busy computer it needs more than the 20 minutes that a check gets. Do not use the complete gate (`just gate`) for the phases: it fails on a new skill that has no evaluation record, and phase 04 writes that record. Use the gate as the check of the run, which runs every test at the end.

**Toolchain.** The host needs `python3` 3.11 or later and `cargo`. `horch workflow check wf-import-skill --tools` looks for both, but not for the version of Python. The gate needs `just`. The check of phase 01 needs `codex` when it runs in the sandbox. Phase 04 needs `git` and Claude Code with your claude.ai login. It runs on macOS, and on Linux with `bubblewrap` and `socat`. No phase uses an API key.

**Access.** The worker of phase 01 has a sandbox that reaches GitHub, and not your other folders. For a source in another place, the worker sends the orchestrator a command that copies the source into the quarantine. That command runs nothing from the source.

**Teammate.** Phase 01 runs `skill-importer`. Its sandbox and its settings keep the source away from it. When this teammate is not available, wait. The fallback `opus` has neither.

**Privacy.** When the repository has a remote, horch pushes the run branch and opens the pull request when phase 01 lands, and not only at the end. Each later phase updates both. So other people can see the new skill and the name of its source before your decision. When they must not, tell the orchestrator to make the run with `--no-push`. Such a run opens no pull request.

**Cost.** The estimate for 1 small skill is 8 sessions and 31 USD at list price. It counts phase 01 as 1 session, but that phase also starts 5 or more role workers. Phase 04 also makes about 38 short model runs: 20 for the skill, and 18 for a control without its steps. So expect a higher cost. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** This command writes `MAP.md`, `request.md` and the tickets, and starts nothing:

```
horch workflow plan wf-import-skill --request '<the source and what you want it for>' --answer source='<address or path>' --answer attach_to=none --check 'cargo build --workspace --bins --locked && cargo test -p horch-core --locked --test baseline_oracles && cargo test -p horch-core -p horch --locked -- skill teammate roster catalog briefing baseline_cli::' --out ai_docs/plans/my-import/
```

Replace `my-import` with a short name for the run. To see the plan and write nothing, add `--dry-run`. Then tell the orchestrator to do these 2 things:

1. Make the run with the complete gate as its check: `horch ledger run new my-import --verify full --check 'HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate'`. Without `--verify full`, phase 02 gets no code review.
2. Queue `ai_docs/plans/my-import/MAP.md`.

You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The phases run one after the other, because each one judges or measures the result of the one before it.

1. **Make it safe and ours (01).** The sweep comes before all other work, because a harmful source must stop the run at once. Separate workers then write a spec of the behaviour, check it for copied text, and write the skill from the spec alone. Only this phase works with the source.
2. **Make it findable (02).** A skill helps only when it loads at the right time. This phase tests the triggers with requests that need the skill and with near requests that do not.
3. **Prove that nothing else changed (03).** A new skill changes the lists, the search results and some prompts of horch. This phase explains each change. It comes before the measurement, because a later change of the skill makes its record invalid.
4. **Measure (04).** Agents do a task at 3 levels of support, with the skill and with an empty control. The first number says if they follow the skill. The difference says if it helps.
5. **Decide (05).** A reviewer who wrote nothing checks the evidence and picks keep, change or drop.

The docs, the gate of the run and the last update of the pull request follow. Do not merge the pull request before that.

## Questions and gates

Both questions need an answer before the run starts. They have no default.

- `source`: a GitHub address, a local folder, or a `.zip` or `.skill` archive. A relative path starts at your main checkout.
- `attach_to`: the names of the teammates that get the skill, with a comma between them, for example `qa-engineer, opus`. Each name is a file in `teammates/`. Do not name an `intake-*` teammate, because a role that judges imports never gets an imported skill. The teammates get the skill as available, so they load it only when a task needs it. The answer `none` means that no teammate loads the skill at the start, and that 1 best teammate has it as available. This 1 link is necessary, because the tests of horch refuse a skill that no teammate links. The report of phase 01 names the teammate and the reason.

The run stops 1 time, before phase 05: "Does the ER record show a benefit that is worth the cost of the skill?" This gate has no time limit and no default answer. Read the report first. It is on the run branch, and not in your project folder. For a run with the name `my-import`, this command prints it:

```
git show fleet/my-import:docs/skill-imports/04-evaluation.md
```

- Compare the scores of the skill with the scores of its control. A high score alone does not show a benefit, because agents can do the same without the skill.
- Look at `target loaded`. When agents did not load the skill, the score says nothing about it.
- Each teammate that has the skill reads its description in each session. That is the lasting cost.

Say yes to go on to the decision. You can add a condition to your answer. Say no when the skill is not worth its cost, and do the steps of "You do not want the skill" below.

Phase 05 asks you again only when it wants to change or drop the skill. It asks nothing when it agrees to keep it. A question can also come from phase 01, for example about a licence.

## When it goes wrong

- **You do not want the skill.** This is so when you say no at the gate, or when phase 05 ends in drop. The orchestrator cancels the run and merges nothing, with these commands in this order:

  ```
  horch ledger worktree drop <folder> --keep-branch --reason '<reason>'
  horch ledger run close --abandon '<reason>'
  gh pr close fleet/my-import --delete-branch
  ```

  1. The first command removes the worktree of a phase that is at work, for example `T5-decision` in `.worktrees/`. The worker gives the name. After a no at the gate, no phase is at work, so leave this command out.
  2. The second command cancels each open task and closes the run. The skill was only on the run branch, so `main` does not change.
  3. The third command closes the pull request and deletes the run branch, also on GitHub. Leave it out when the repository has no remote. Without it, the pull request stays open and somebody can merge it.

  When the second command says that the run has a parked worktree, the first command came too late. Run `horch worktree triage`, copy its reply table into a file, and write `ARCHIVE` as the decision. Run `horch worktree triage apply <file>`, and then the second command again.
- **The sweep stops the import.** Phase 01 found something harmful, a licence that forbids the use, or a file that nobody can judge. It installs nothing and sends the path of its report. Read the report, and do not install the skill in another way. Cancel the run with the commands above.
- **The last check of the rewrite fails.** Phase 01 tries 3 times to correct copied text and open findings. After that it installs nothing. Cancel the run, or start it again with fewer skills.
- **Phase 01 asks about the licence.** The source has no licence, or one that asks you to share your changes under the same terms. The new text is not a copy, but the decision is yours. Say no when you are not sure, and cancel the run.
- **Phase 01 sends a command.** Its sandbox stopped a copy of the source, a `cargo` command or the check. The orchestrator runs the command in the folder that the worker names. The task waits until then.
- **A check stops after 20 minutes.** The first build in a new worktree is the slow part, and its result stays there. Tell the orchestrator to let the worker run `horch ledger finish` again when the computer is less busy.
- **A role worker of phase 01 stops.** The orchestrator tells `skill-importer`, which starts a new one. Do not start a role yourself.
- **`plan` says that outputs exist already.** They are the reports of an earlier import. Run the commands that the message prints, and plan again.
- **The check fails on `skill_evals` before phase 04.** The plan used the complete gate as `--check`. Plan again into a new folder with the command of "Start".
- **An answer was wrong.** Tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder, and queues the new map. When only `attach_to` was wrong and phase 01 is done, tell the worker of phase 02 the right names.
- **A run of phase 04 fails.** The worker starts only the failed runs again. A failed run is not a low score.
- **The report says "Benefit: not shown".** The difference is not larger than the noise. Say no, or say yes with the condition that the skill changes first.
- **Phase 05 wants a change.** After your yes, the worker of phase 05 writes a ticket for the change and a ticket for a new evaluation record, and the orchestrator queues them. Phase 05 waits for both and judges again.
- **The gate of the run fails on `skill_evals`.** Somebody changed the skill after its last record. Take the change back, or measure the skill again. Never edit an old record.
- **You want the skill out after the merge.** Revert the pull request.

## Next workflow

- `wf-release-readiness` before you publish a version with the new skill.
- `wf-import-skill` again for the next source. Use 1 run for each source, so that 1 bad source does not stop the others.
- `wf-new-feature` to extend the skill with something that the source did not have.
