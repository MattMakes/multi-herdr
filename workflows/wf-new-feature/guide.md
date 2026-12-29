# Add a feature

This workflow adds 1 capability to a repository that exists, or changes how an existing one behaves. This guide is for the operator who starts the run. `horch workflow show wf-new-feature` prints the questions, the phases, the teammates and the outputs.

## When to use it

- The repository exists, and its tests pass now.
- You can say who uses the feature and what this person can do after it.
- 1 pull request can hold the whole feature.

Use another workflow in these cases:

- The present behaviour is wrong: `wf-bug-fix`.
- The behaviour stays the same: `wf-refactor`.
- The only goal is speed: `wf-performance-fix`.
- Only the stored data changes: `wf-data-model`.
- The feature is 1 design in a Rust workspace, with no web page and no data migration: `wf-rust-feature`.
- The result is a new service: `wf-backend-service`.
- There is no repository yet: `wf-web-app`.

## What you get

- The feature, with tests that failed before it existed.
- `docs/feature/10-acceptance.md`: a command and its output for each acceptance criterion.
- The records of the work in `docs/feature/`. Your answers decide which ones: research, spec, design, migration order, tickets, security review and page review.
- `docs/release-check.md` for a large change, with the migration order, the rollback steps and the open risks.
- A demo video when a web page changes and you do not refuse it. `docs/demo/README.md` gives its path and length.
- The updated user docs and changelog, and a pull request when the repository has a remote.

The workflow does not merge, deploy or release the feature, and it does not run a migration on live data.

## Before you start

**Request.** Say who uses the feature, what this person can do after it, and what the program refuses. Name each field, path or status code that must have an exact name.

**A PRD that you already have.** Name its path in the request, or put it as `prd.md` into the folder of the plan. The skill `grill` writes `prd.md` and `brief.md`. When they are in another folder, name the absolute path of each one. The workflow does not write a second PRD and does not change yours. The spec keeps its statements, and adds only what is absent, for example the acceptance criteria.

**Repository.** The project is a git repository with 1 or more commits. When it has the records of an earlier feature, `plan` with `--out` stops and prints the commands that move them away. Run these commands, commit the result, and plan again.

**Check command.** horch finds the check of a Rust, Godot or Swift repository. For another repository, pass the command that runs all its tests with `--check`. It must pass now.

**Toolchain.** The host needs `node`, because the browser tools and the test project of this workflow use it. A change of a web page also needs the programs of the demo step, for example Chrome and `ffmpeg`. To see which program is absent, run `horch workflow check wf-new-feature --tools`. Your project also needs its own tools.

**Access.** No phase needs a production secret or live data. Use a local copy with made data.

**Privacy.** When the repository has a remote, horch pushes the run branch each time a phase lands, and not only at the end. The branch has the spec and the security report. When other people must not read them, tell the orchestrator to start the run with `--no-push`.

**Cost.** The estimate for a standard feature with a web page is 19 sessions and 63 USD at list price. A second round of a review adds about 15 USD, because the fix gets a full code review. A small change costs less. The estimate comes from the price of earlier sessions, not from a run of this workflow.

**Start.** Look at the plan first. This command writes nothing:

```
horch workflow plan wf-new-feature --answer size=standard --answer web_ui=yes --answer data_change=no --answer trust_boundary=no --check '<your test command>' --dry-run
```

This command writes `MAP.md` and the tickets, and starts nothing:

```
horch workflow plan wf-new-feature --request '<the feature>' --answer size=standard --answer web_ui=yes --answer data_change=no --answer trust_boundary=no --check '<your test command>' --out ai_docs/plans/my-feature/
```

Replace `my-feature` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to queue `ai_docs/plans/my-feature/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

1. **Know the code, then the goal.** The map of the code comes before the spec, so that the spec names the behaviour that must stay. The spec comes before each design, because the design must serve the criteria.
2. **Decide what is expensive to change.** A large change gets a design with its contracts and its rollback. A change that needs a migration or alters stored data gets a migration order. Both come before the tickets, because each ticket must follow them.
3. **Build in slices.** Each ticket works from end to end, so slices can land in parallel, and a wrong slice shows early.
4. **Attack and look.** The security review and the page review run at the same time, because neither changes code. They run in sessions that built nothing.
5. **Prove.** The last phase uses the program as a person does, and proves each criterion. It comes after the 2 reviews, because their fixes change the code.

A small change takes a short path: 1 builder writes the criteria from your request, then the tests, then the code. The reviews that your answers ask for and the last proof still run.

## Questions and gates

Answer 4 questions before the run starts:

- `size`: say `small` when the change is in 1 file area and adds no interface. Say `large` when it adds a component, a store or a contract that other code depends on. Otherwise keep `standard`.
- `web_ui`: say `yes` when a page in a browser changes. The page review and the demo step then run.
- `data_change`: say `yes` for a new or changed column, for a new format of stored records, and for each new table in a project that keeps migration files. Say `no` when each table and record that exists stays as it is and the project has no migration files, for example when the program itself makes a new, empty table. A due date for each note is a new column, so the answer is `yes`. A list of tags for each note goes into a new table, so the answer is `yes` with migration files and `no` without them.
- `trust_boundary`: say `yes` when the change adds an entry point for outside input, a permission, a secret or a call to an outside service. Say `no` for a new field or filter of an entry point that exists, when the same callers use it and no caller sees data that was hidden before. When you are not sure, keep the default `yes`. With `no`, there is no security review, but a filter can still carry an injection. So the builder writes a test with an injection for each new input, and the last proof attacks each new input again. The code review has no order to look for an injection.

The run stops at these gates:

- **Before the build**, you approve the spec and the tickets. Read `docs/feature/02-spec.md` and `docs/feature/tickets/MAP.md`. The question does not name 2 other files, so read them too when they exist: `docs/feature/03-design.md` and `docs/feature/04-data.md`. The files are on the run branch and not in your folder. `horch ledger status` prints the name of the branch, for example `fleet/my-feature`. This command prints a file: `git show fleet/my-feature:docs/feature/02-spec.md`. This is the last cheap moment to change a criterion. The gate has no default answer. A small change does not have this gate.
- **Before the demo**, horch asks "Create a demo video of the changes?". With no answer in 30 seconds, the answer is yes.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **An answer was wrong.** The first worker compares your answers with the code and asks you about a difference. Tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again into a new folder, and queues the new map.
- **A small change needs more than 1 file area.** The builder stops before it edits code, and asks. Plan the workflow again with `size=standard`.
- **A worker cannot open your PRD.** It asks you for the path. A worker sees only the committed files of the repository, so give the absolute path of a file that is not in git.
- **You do not approve the spec or the tickets.** Say what must change. The build does not start. The orchestrator queues a correction, and the tickets must then match the new spec.
- **horch refuses the ticket map.** A ticket names a teammate outside the team of the build phase, or has no check. The orchestrator queues a correction for the ticket writer.
- **A criterion is wrong during the build.** Tell the orchestrator to stop the tickets that use it. Correct `docs/feature/02-spec.md` first, then the tickets, and approve them again.
- **A review or the last proof needs a size or rate limit that nobody agreed on.** The run does not stop. It uses the recommended limit, and lists it in `docs/feature/08-security.md` or `docs/feature/10-acceptance.md` and in the summary of that phase. Change a limit that does not fit your project. A choice that lowers security, cannot be undone, or changes something that you approved is still a question to you.
- **A review or the last proof asks for changes.** horch queues a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` of the report first. A yes starts the next phase with these findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new review.
- **The security review finds a hole that is older than the feature.** The worker does not write it in the report, and the orchestrator asks you. Correct it in its own run, with `wf-bug-fix`.
- **You want the feature out after the merge.** Revert the pull request. For a large change, follow `docs/release-check.md`. When stored data changed, follow the way back in `docs/feature/04-data.md` first.

## Next workflow

- `wf-release-readiness`: before you release a version with the feature.
- `wf-data-model`: to rehearse a migration on a copy of the live data. The step that removes the old format is not in this run, so plan it as a later release.
- `wf-security-audit`: when the feature handles money or personal data.
- `wf-performance-fix`: when the feature is too slow with real data.
- `wf-bug-fix`: for an old fault that a phase found outside the feature.
