# Build an Unreal Engine game

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-unreal-game`.

This workflow has not run on a real project yet, so `horch workflow list` does not show it. `show`, `check` and `plan` work.

## When to use it

Use it to add a gameplay feature to an Unreal Engine project, or to build a playable slice of a new game. The fleet writes C++, and it makes assets only from scripts.

Use another workflow in these cases:

- The engine is Godot: `wf-godot-game`.
- You need only 3D assets: `wf-blender-assets`.
- The game does something wrong and gets no new feature: `wf-bug-fix`.

The workflow does not fit work that is mostly level design, Blueprint graphs or material graphs. Those live in binary files that the fleet does not edit by hand.

## What you get

- The feature in C++, with its automation tests.
- `.agents/ue-project-context.md`, which tells each later Unreal teammate how your project is built.
- 3D models with levels of detail and collision, when you ask for them.
- The records of the work in `docs/ue/`: the plan, the tickets, the frame times, the test results and the package.
- A packaged build for the computer that runs the fleet, in the folder of the plan, and a script in the repository that makes it again.
- A pull request of the run.

The workflow does not upload or publish the game.

## Before you start

**Request.** Say what the player does, what then happens, and how a person sees it in the game. Give the names, the numbers and the frame rate that matter to you. Phase 01 makes numbered rules from this text, and asks you when something is absent.

**Toolchain.** You need Unreal Engine 5.8, Xcode and Git LFS. The skills of the teammates are written for 5.8. With another version, the teammates report the advice that does not apply. To see if horch finds Unreal Engine and Xcode, run this command:

```
horch workflow check wf-unreal-game --tools
```

The command does not compare the version of the engine. When Xcode is installed and the command does not find it, the active developer folder is probably that of the command line tools. Set the folder in the shell that starts the fleet:

```
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
```

On a Mac, Unreal also needs the Metal Toolchain of Xcode. When `check --tools` names `metal-toolchain`, tell the operator before the first question. Only the operator installs it, with `DEVELOPER_DIR` set as above:

```
xcodebuild -downloadComponent MetalToolchain
```

For models from Blender, you also need Blender and `uvx`. For new sounds, you need `ffmpeg` and `python3`. `check --tools` does not look for these tools or for Git LFS.

**Project.** The repository needs a `.uproject` file and 1 C++ module. For a new game, make a blank C++ project in the editor first. Do these 2 steps before its first commit:

- Put `Binaries/`, `Intermediate/`, `Saved/` and `DerivedDataCache/` in `.gitignore`. Without these lines, horch sees the build output as work that is not committed, and no ticket can finish.
- Put the Git LFS patterns in `.gitattributes`. `horch skills read ue-build-verify references/git-lfs.md` prints them.

To change an asset that exists, a teammate must lock it. The remote must support Git LFS locks.

**Editor.** Close the editor before you start the build. Unreal refuses a build while Live Coding is active in the editor, and no teammate closes your editor.

**Start.** horch has no built-in check for an Unreal project, so pass the command with `--check`:

```
horch workflow plan wf-unreal-game --request '<the feature>' --answer gas=no --answer multiplayer=no --answer ai=no --answer blender_assets=no --check 'sh scripts/check.sh' --out ai_docs/plans/my-feature/
```

Replace `my-feature` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-feature/MAP.md`. To see the plan and write nothing, add `--dry-run`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

When `scripts/check.sh` does not exist, the first phase designs it, and the first ticket that needs it writes it.

**Access.** The build and the tests need no account. A signed package needs your own signing identity, and the workflow leaves that step to you.

**Push.** horch pushes the run branch each time that a ticket lands, also before your first approval. When the work must stay private, use a private repository, or tell the orchestrator to make the run with `horch ledger run new <slug> --no-push`. Such a run opens no pull request.

**Cost.** The estimate for 1 pickup actor with a score widget is 18 sessions and 59 USD at list price, with no fix round. Each fix round adds about 13 USD, because the fix gets a full code review and the phase runs again. The estimate comes from the price of earlier sessions, not from a run of this workflow. The first build of a project is slow, and 1 engine runs 1 build at a time, so parallel tickets wait for each other.

## The phases

The order puts the choices that are expensive to change first, and the package last.

1. **Plan (01, 02).** The module of a class decides what can use it and what ships in the game. A wrong module costs every ticket after it, so the plan comes before the tickets.
2. **Make the models (03).** Blender work needs only the list of models in the plan. It needs no ticket, so it does not wait for your first approval. The build starts when the tickets and the models are done.
3. **Build (04).** Each ticket gives 1 or more rules of the plan with their tests. The first ticket holds the changes to the project files, because all other tickets share them. It also makes the package script and tries it 1 time. Each ticket has its own worktree, so that the half-done code of 1 ticket cannot break the build of another.
4. **Measure and prove (05, 06).** The frame times come before the last tests. A fix for speed can break a rule, and the tests must judge the code after that fix. When a fix comes after the tests, phase 06 measures the same scene again.
5. **Package (07).** Packaging comes after the proof, so that the package holds only accepted work. Phase 07 runs the script and writes its report. It changes nothing in the project.

## Questions and gates

horch has 4 questions, and the default of each is `no`:

- `gas`: say `yes` when the feature needs abilities with costs, cooldowns or effects, or when your project already uses the Gameplay Ability System for such work. The fleet then uses the ability component that exists. For 1 simple action, `no` gives less code.
- `multiplayer`: say `yes` when 2 or more players share a game over a network. The answer changes where the state lives, so it is expensive to change after the build.
- `ai`: say `yes` when the computer controls a character.
- `blender_assets`: say `yes` when the fleet must make new models. With `no`, phase 03 is off, and the feature uses the assets of the project or simple engine shapes.

The run stops for your approval 2 times:

- **Before the build.** Read `docs/ue/01-plan.md` and look at the tickets in `docs/ue/tickets/`. Check the module of each class, the frame budget, the packaging settings and the list of assets that a person must make. When phase 03 is on, its models can be done before this approval.
- **Before the package.** Read `docs/ue/06-tests.md`, and play the feature in the editor. Look at the heading "Left for a person" for the assets that you must make. Say yes when the feature is what you want to package. When you want no package, tell the orchestrator. It cancels the package task with `horch ledger cancel`, and releases the docs step with `horch ledger unblock <docs task> --from <package task>`.

The gates have no time limit and no default answer.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **`check --tools` does not find Unreal Engine.** It looks in `/Users/Shared/Epic Games` and for `UnrealEditor` on `PATH`. When the engine is in another folder, put the folder of `UnrealEditor` on `PATH` in the shell that starts the fleet.
- **An answer was wrong.** Phase 01 compares the request with your answers, asks you about a difference, and does not finish before your reply. Tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again with that answer into a new folder, and queues the new map.
- **A finish says that the worktree has files that are not committed.** The build output is probably not ignored. Add the 4 folders of "Before you start" to `.gitignore`.
- **horch refuses the ticket map.** A ticket names a teammate outside the team of phase 04, or has no check. The orchestrator sends the message to the teammate that wrote the tickets, and queues the map again.
- **A check stops after 20 minutes.** That is the time limit of horch, and the wait for another Unreal build counts too. Tell the orchestrator to set more time: `horch ledger set-check <task> 'sh scripts/check.sh' --timeout 3600 --reason "<why>"`. For a phase that also writes a report, it must repeat the whole check command of the ticket.
- **A teammate reports that Live Coding is active.** Save your work and close the editor. Then tell the orchestrator to continue.
- **A build says that a conflicting instance is already running.** Another worktree builds with the same engine. The teammate waits and builds again. When no build runs in the fleet, look for a build that you started.
- **Assets do not load in a new worktree.** The files are Git LFS pointers. Run `git lfs pull` in that worktree.
- **A teammate reports a lock.** Someone else has the Git LFS lock of the file. Ask that person to release it. The fleet does not force a lock open.
- **The profile needs a window and the computer has none.** Run the fleet in a session with a screen. A run without a window does not measure the GPU.
- **You do not approve the plan or the tickets.** Say what must change. The build does not start, and the orchestrator queues a fix.
- **The profile or the last review asks for changes.** horch adds a fix and a new review. It stops after 2 rounds of phase 05 or 3 rounds of phase 06, or earlier when a round does not close findings, and asks "Continue?". Read the open lines `- [ ]` of the report first. A yes accepts them: the run goes on, and horch queues no more fix. After phase 06, the same question also asks for the package. To close the lines, do not say yes. Tell the orchestrator to queue a fix and a new review, and answer after that review.
- **The package fails.** The teammate does not change the code, the settings or the script, because the last review accepted them. It sends you the first error and asks. Tell the orchestrator to queue a fix and to run phases 06 and 07 again.

## Next workflow

- `wf-unreal-game` again for the next feature. The plan then starts from the project context that exists.
- `wf-blender-assets` when the slice needs better models.
- `wf-bug-fix` for a defect that you find while you play.
- `wf-release-readiness` before the first release.
