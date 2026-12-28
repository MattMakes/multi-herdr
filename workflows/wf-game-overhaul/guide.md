# Overhaul a Godot game

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-game-overhaul`.

## When to use it

Use it for a Godot 4 game that exists and needs a large change:

- much of the game is unfinished
- the actions feel flat, or the look and the sound need new work
- the balance is wrong
- you want better feel and new content in 1 run
- the game must move to a newer Godot version before you improve it

Use another workflow in these cases:

- The game does not exist yet: `wf-godot-game`.
- The engine is Unreal: `wf-unreal-game`.
- You add 1 capability and change nothing else: `wf-new-feature`.
- You repair 1 fault: `wf-bug-fix`.
- The game is only too slow: `wf-performance-fix`.

## What you get

- The changed game, with a test for each changed part.
- `docs/overhaul/tickets/brief.md`, the plan of the overhaul: what changes, what stays, what is removed and what was assumed.
- `docs/overhaul/09-tests.md`, the proof of each requirement in the running game, and the result of an old save in the new version.
- A release build for each target platform, and 1 script that makes the builds again.
- `docs/overhaul/10-release.md`, with the path of each build, the way back to the build before, and the steps that are left for you.
- The other records in `docs/overhaul/`: the state of the game at the start, the ideas for feel, and the frame times before and after. An engine upgrade or a balance proof has its own record.
- A pull request of the run.

The builds are not in git. They are in the folder of the plan, for example `ai_docs/plans/my-overhaul/`.

The workflow does not sign, upload or publish the game. It removes a feature only when your request names it or you approve its removal.

## Before you start

**Request.** Say what must change and what must stay. Name the features that you want, the platforms, and the length of play that you expect. For an engine upgrade, name the target version. When you do not say what must change, phase 01 stops and asks. For the other facts, the brief uses defaults: the theme, the core loop and each feature stay, the look keeps its style, the game keeps its length, and the platforms are those of your export presets.

**Repository.** The game must be in a git repository with 1 commit or more. When the repository has a remote, horch pushes the run branch each time a ticket lands, also before you approve anything. Use a private repository, or no remote, when nobody must see the new version yet.

**An old save.** Put 1 save file of the present version in the repository, and name its path in the request. A save of a long game finds more faults than a new one. Without a file, a worker makes a save with the old version.

**Godot.** Install the Godot version of your game. For an engine upgrade, install the new version too. Make the new version the `godot` on your `PATH`, because the check uses that one, and name the path of the old program in the request. The skills of this workflow are written for Godot 4.7. For C#, install the .NET edition of Godot and a .NET SDK. To see if horch finds Godot, run this command:

```
horch workflow check wf-game-overhaul --tools
```

**Export templates.** Install the templates of the exact Godot version that the finished game uses, in the Godot editor under **Editor** > **Manage Export Templates**. No worker downloads them.

**More programs.** `check --tools` looks only for Godot. The frame budget needs `python3`. With `incremental=yes`, the balance proof needs `python3` too. With `one_page=yes`, the page needs `python3`, and Chrome for its preview. New sounds need `ffmpeg` and `python3`.

**Screen.** Some phases open the game in a window to measure drawing or take pictures. Leave that window open and uncovered. Close the project in your own Godot editor during the run, because the editor changes the same files.

**Check command.** When your game has a command that runs all its tests, add `--check '<command>'`. Without it, horch finds a check for a repository that has a `project.godot` in its root or 1 folder below. That check imports the game and reads each script, but it runs only tests of the add-on GUT, and passes when other tests fail. For a game with no tests, it is enough to start: the first build ticket adds a test runner. The check must pass now.

Start the plan with your request and your answers:

```
horch workflow plan wf-game-overhaul --request '<what must change and what must stay>' --answer incremental=no --answer engine_upgrade=no --answer one_page=no --out ai_docs/plans/my-overhaul/
```

Replace `my-overhaul` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. An answer that you leave out gets its default. To see the plan and write nothing, add `--dry-run`.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-overhaul/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Access.** No account, no store access and no signing key.

**Cost.** The estimate for a small game with better feel, 1 new enemy and each answer `no` is 21 sessions and 70 USD at list price, with no fix round. Each fix round adds about 13 USD. More build tickets cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

1. **Read the game (01).** The build is the truth, not the design documents. Each later phase needs this list of what works, what is unfinished and where the saves are.
2. **Move the engine (02).** This phase is optional. It comes before the build, so that a fault comes from the port or from the overhaul, and never from both at the same time.
3. **Study (03, 04, 05).** The gameplay review and the balance proof run only for an incremental game. The study of feel always runs, and it waits for a port, because a new shape changes the feel. Feel is the feedback in picture, sound and motion that an action gives.
4. **Decide (06).** 1 worker joins all findings into 1 brief and the tickets. You approve them before the build.
5. **Build (07).** Each ticket adds 1 part. Tickets that share no file run at the same time.
6. **Make it fast (08).** The frame budget comes after the build, because new effects and enemies are often the largest cost.
7. **Prove it (09).** The final review plays the whole loop with a bot and loads the old save. It comes after the last planned change of the game code.
8. **Export (10).** The builds come from the game that the final review judged.

## Questions and gates

Each question has the default `no`.

- `incremental`: say `yes` for an idle game or a game about upgrades and costs. Phases 03 and 04 then review the gameplay and prove the new numbers. For another game, name the balance faults in your request.
- `engine_upgrade`: say `yes` for a newer Godot version, or for another shape such as 2D to 3D. Name the target in the request.
- `one_page`: say `yes` when you want to read the plan as 1 drawing, or show it to a team. The page is `docs/overhaul/tickets/one-page.html`.

The run stops 2 times for you. No gate has a time limit or a default answer.

The reports and the game of the run are on the run branch, and not in your folder. `horch ledger status` prints the name of the branch, for example `fleet/my-overhaul`. To read and play them, make a copy outside the project folder:

```
git worktree add --detach ../my-overhaul-play fleet/my-overhaul
PLAY_HOME="$(mktemp -d)"
HOME="$PLAY_HOME" godot --headless --path ../my-overhaul-play --import
HOME="$PLAY_HOME" godot --path ../my-overhaul-play
```

The other `HOME` keeps the new version away from your own save files on macOS. On Linux, set `XDG_DATA_HOME` to that folder too. On Windows, copy your save files first. After the gate, remove the copy with `git worktree remove --force ../my-overhaul-play`.

1. **Before the build:** "Approve the brief and the tickets in docs/overhaul/tickets/, and, if it ran, each REMOVE finding of docs/overhaul/03-gameplay.md?" Read `docs/overhaul/tickets/brief.md` first. Check these points:
   - Each thing that you asked for is a requirement.
   - The list of what stays is complete.
   - The assumptions are right.
   - With `incremental=yes`, you agree with each removal. To refuse 1, answer with its number, for example "yes, but keep G4". The orchestrator then takes the ticket of G4 out of the map.
2. **Before the export:** "Export the release builds now?" Read `docs/overhaul/09-tests.md`, do the checks of its section "Left for a person", and play the game. Listen to each new sound, because no worker of this run can hear it. Say yes when you want builds of this version.

## When it goes wrong

- **`plan` says that the repository has no stack check.** The `project.godot` is deeper than 1 folder. Pass `--check`, as in "Before you start".
- **The check fails before the run.** Repair it first with `wf-bug-fix`. Phases that change code cannot finish with a check that fails.
- **A worker reports that the Godot editor is open.** Close the project in your editor, then tell the orchestrator to continue.
- **The port leaves something behind.** `docs/overhaul/02-port.md` names each part that needs your decision, and the brief repeats it at its top. Decide before you approve the tickets.
- **The balance proof is not ready.** The build then changes no balance number. Read the rows that fail in `docs/overhaul/04-balance.md`. Change a target or the content, and tell the orchestrator to queue a new task for phase 04 and then 1 for phase 06 before you approve.
- **You do not like the plan.** Say no at the first gate and name the requirement by its number. The orchestrator queues a new task that corrects the brief and the tickets. No ticket is built before you say yes. A port is the exception: it runs before this gate, because you asked for it with `engine_upgrade=yes`.
- **horch refuses the ticket map.** A ticket names a teammate outside the team, has no check, or shares a file with a parallel ticket. The orchestrator sends the map back for a correction.
- **An old save does not load.** The final review reports it as an open finding, and horch adds a fix. Do not export before it is closed, because players lose their progress.
- **The final review asks for changes.** horch adds a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks you. Read the open lines `- [ ]` of `docs/overhaul/09-tests.md` first. A yes starts the next phase with these findings still open. For 1 more fix, do not say yes: tell the orchestrator to queue the fix and a new final review.
- **The question before the export starts with "Phase 09 still asks for changes".** horch joined 2 questions. A yes accepts the open findings and starts the export.
- **A build fails, and the game is the cause.** The export phase does not change the game. Tell the orchestrator to queue a fix and a new final review before the export continues.
- **The frame times are bad on a busy computer.** Look at the host in `docs/overhaul/08-perf.md`. Close other programs and measure again before you ask for a code change.
- **An export template is absent.** Install the version that the report names, then tell the orchestrator to continue.
- **You do not want an export.** Say so at the second gate, and tell the orchestrator to cancel the export. The docs ticket then still waits: the orchestrator releases it with `horch ledger unblock`. The changed game and its tests stay.

## Next workflow

- `wf-game-overhaul`: for the next round, after players tested this one. Merge the pull request first, because the next run writes to the same files in `docs/overhaul/`.
- `wf-new-feature`: for 1 more capability.
- `wf-release-readiness`: for a go or no-go verdict before you upload a build.
- `wf-video`: for a trailer or a devblog of the new version.
