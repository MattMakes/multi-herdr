# Build a Godot game

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-godot-game`.

## When to use it

Use it to build a new game in Godot 4, or a playable slice of a larger game. You can start from an empty folder and an idea of 1 sentence.

Use another workflow in these cases:

- The game exists and needs a better feel, a new balance or an engine upgrade: `wf-game-overhaul`.
- The game exists, and you add 1 capability: `wf-new-feature`.
- The engine is Unreal: `wf-unreal-game`.
- You need only 3D assets: `wf-blender-assets`.

## What you get

- The Godot project, with its tests and 1 check command.
- `docs/game/01-design.html`, the design of the game on 1 printable sheet.
- The records of the work in `docs/game/`: setup, tickets, juice ideas, sound review, frame times and test results. Juice is the feedback in picture, sound and motion that an action gives.
- `docs/game/10-tests.md`, with the proof of each rule of the design sheet in the running game.
- A release build for each target platform, and 1 script that makes the builds again.
- `docs/game/11-release.md`, with the path of each build, the way back to an older build, the text of the store page and the steps that are left for you.
- A gameplay video, when you ask for it.
- A pull request of the run.

The builds and the video are not in git. They are in the folder of the plan, for example `ai_docs/plans/my-game/`.

The workflow does not sign, upload or publish the game.

## Before you start

**Godot.** Install Godot 4. The skills of this workflow are written for Godot 4.7. For C#, install the .NET edition of Godot and a .NET SDK. To see if horch finds Godot, run this command:

```
horch workflow check wf-godot-game --tools
```

**Export templates.** Install the templates of your exact Godot version before the run, in the Godot editor under **Editor** > **Manage Export Templates**. No worker downloads them. The release phase needs them, and the frame budget phase can need them too.

**More programs.** `check --tools` looks only for Godot. These parts of the run need more:

- New sounds need `ffmpeg` and `python3`.
- The sound review needs `ffprobe`, and `hark` with its Python packages. To look for the packages, run `"$(horch skills path hark --script scripts/hark)" doctor`. The first choice of teammate listens through `agy`. The second choice cannot hear by itself. When its report says that it judged only with measurements, listen to the game yourself.
- The frame budget needs `python3`.
- 3D models need Blender. Without it, the tickets use no teammate that needs it.
- The gameplay video needs `ffmpeg`, `ffprobe` and `python3`.

**Screen.** Some phases open the game in a window to measure drawing, take pictures or record. Leave that window open and uncovered. Close the project in your own Godot editor during the run, because the editor changes the same files.

**Repository.** The run lands its work on a git branch. In an empty folder, run `git init` and make 1 commit first. When the repository has a remote, horch pushes the run branch each time a ticket lands. Use a private repository, or no remote, when nobody must see the game yet.

**Request.** Say what the player does, how the player loses, and the platforms of the builds. Name what the game must have and what it must not have. The design sheet marks each other choice as an assumption.

**Check command.** Pass `sh scripts/check.sh`, and phase 03 writes that file when it does not exist. For a repository with its own command that runs all tests, pass that command. Do not leave out `--check` when the repository has a `project.godot`: the check that horch then finds runs only tests of the add-on GUT, and passes when other tests fail.

**Start.** Give your request and your answers:

```
horch workflow plan wf-godot-game --request '<what the player does, and the platforms>' --answer genre=platformer --answer language=gdscript --check 'sh scripts/check.sh' --out ai_docs/plans/my-game/
```

Replace `platformer` with your genre, and `my-game` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. An answer that you leave out gets its default. To see the plan and write nothing, add `--dry-run`.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-game/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Access.** No account, no store access and no signing key.

**Cost.** This is a long run. The estimate for a dodge game with 1 screen is 26 sessions and 85 USD at list price, with no fix round. A fix round of the sound adds about 11 USD, and a fix round of the final review about 13 USD. More build tickets cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

The order puts the decisions that are expensive to change first, and the proof before the export.

1. **Decide (01, 02, 03, 04).** The design sheet comes first, because each later phase uses its numbered rules. The balance math and the project setup both need only the sheet. The tickets come last, when the rules, the numbers and the project are known.
2. **Build (05).** The first ticket gives a loop that you can play with plain shapes. The other tickets add 1 part each and can run in parallel.
3. **Improve the feel (06, 07, 08).** The juice ideas come after the build, because the designer must study actions that work. The sound review comes after the juice, because the juice adds sounds and changes the mix.
4. **Make it fast (09).** The frame budget comes after the effects, because particles and shaders are often the largest cost.
5. **Prove it (10).** The final review plays the finished game with a bot and looks at each screen. It comes after the last planned change of the game code.
6. **Release (11, 12).** The export uses the game that passed the review. The video comes last, because it shows only what the release has.

## Questions and gates

Only `genre` has no default. The plan stops without it.

- `language`: keep `gdscript` when you are not sure. Say `csharp` when you have a C# team or a library that needs it. A game with C# cannot run in a browser.
- `genre`: use 1 or 2 words. For a mix, name the genre of the main loop first.
- `multiplayer`: say `yes` only for play over a network. Two players on 1 computer need `no`, and you name them in the request.
- `story`: say `yes` when dialogue or cutscenes need their own tools.
- `incremental`: say `yes` for an idle game or a game about upgrades and costs. Phase 02 then proves the math before the build.
- `xr`: say `yes` for a headset. The workers have no headset, so plan time to test the game yourself. `docs/game/10-tests.md` lists these tests in the section "Left for a person".
- `reel`: say `yes` for a gameplay video. The worker can ask you for a studio intro and a logo.

The run stops 3 times for you. No gate has a time limit or a default answer.

To play the game at a gate, make a copy of the run branch outside the project folder, and open that copy in Godot. `horch ledger status` prints the name of the branch, for example `fleet/my-game`:

```
git worktree add --detach ../my-game-play fleet/my-game
```

Close Godot before you answer. After the gate, remove the copy with `git worktree remove --force ../my-game-play`.

1. **Before the build:** "Approve the design sheet docs/game/01-design.html and the tickets in docs/game/tickets/?" Open the sheet in a browser. This is the last cheap moment to change a rule. When `incremental` is `yes`, read `docs/game/02-balance.md` too.
2. **Before the juice:** "Which ideas of docs/game/06-juice.md do you want?" Play the game first, then answer with the numbers of the ideas, for example "1, 2 and 5". You can also answer "none". The sound review still runs.
3. **Before the export:** "Export the release builds now?" Read `docs/game/10-tests.md`, do the tests of its section "Left for a person", and play the game. Say yes when you want builds of this version.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check 'sh scripts/check.sh'`, as in "Before you start".
- **You do not like the design.** Say no at the first gate and name the rule by its number. The orchestrator sends the sheet back, and the tickets must then match the new sheet.
- **The balance math is not ready.** Phase 02 stops and names the rows that fail. Change a target or the content. Do not start the build with numbers that failed.
- **horch refuses the ticket map.** A ticket names a teammate outside the team, has no check, or shares a file with a parallel ticket. The orchestrator sends the map back for a correction.
- **The sound review stops with `hark-deps-missing`.** The line names the command that installs the missing part. Approve it or run it yourself.
- **The game has no sound on purpose.** Add `--skip 08` to the plan.
- **A review asks for changes.** horch adds a fix and a new review. It stops after 2 reviews of the sound or 3 final reviews, or earlier when a round does not close findings, and asks you if the run continues. Read the open lines `- [ ]` of the report first. A yes starts the next phase with these findings still open. For 1 more fix, do not say yes: tell the orchestrator to queue it.
- **The question before the export starts with "Phase 10 still asks for changes".** horch joined 2 questions. A yes accepts the open findings and starts the export.
- **The frame times are bad on a busy computer.** Look at the host in `docs/game/09-perf.md`. Close other programs and measure again before you ask for a code change.
- **An export template is absent.** Install the version that the report names, then tell the orchestrator to continue.
- **A build fails, and the game is the cause.** The export phase does not change the game. Tell the orchestrator to queue a fix and a new final review before the export continues.
- **You do not want an export.** Say so at the third gate, and tell the orchestrator to cancel the export, and the gameplay video too when you asked for one. The docs ticket then still waits: the orchestrator releases it with `horch ledger unblock`. The game and its tests stay.

## Next workflow

- `wf-game-overhaul`: for the next round of feel, balance or content.
- `wf-new-feature`: for 1 more capability.
- `wf-release-readiness`: for a go or no-go verdict before you upload a build.
- `wf-video`: for a trailer or a devblog.
- `wf-security-audit`: before you open a multiplayer game to the public.
