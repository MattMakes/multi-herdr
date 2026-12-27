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

- The sound review needs `ffprobe`, and `hark` with its Python packages. To look for the packages, run `"$(horch skills path hark --script scripts/hark)" doctor`. The first choice of teammate listens through `agy`.
- The frame budget needs `python3`.
- The gameplay video needs `ffmpeg`, `ffprobe` and `python3`.

**Screen.** Some phases open the game in a window to measure drawing, take pictures or record. Leave that window open and uncovered. Close the project in your own Godot editor during the run, because the editor changes the same files.

**Check command.** For an empty folder, pass `sh scripts/check.sh`, and phase 03 writes that file. When the repository has a `project.godot`, horch finds a check itself, and you can leave out `--check`.

Start the plan with your answers:

```
horch workflow plan wf-godot-game --answer genre=platformer --answer language=gdscript --check "sh scripts/check.sh" --out ai_docs/plans/my-game/
```

Replace `platformer` with your genre, and `my-game` with a short name for the run. An answer that you leave out gets its default. To see the plan and write nothing, add `--dry-run`.

**Access.** No account, no store access and no signing key.

**Cost.** This is a long run. The estimate for a dodge game with 1 screen is 26 sessions and 85 USD at list price, with no fix round. Each fix round adds about 7 USD. More build tickets cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

The order puts the decisions that are expensive to change first, and the proof before the export.

1. **Decide (01, 02, 03, 04).** The design sheet comes first, because each later phase uses its numbered rules. The balance math and the project setup both need only the sheet, so they run at the same time. The tickets come last, when the rules, the numbers and the project are known.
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
- `xr`: say `yes` for a headset. The workers have no headset, so plan time to test the game yourself.
- `reel`: say `yes` for a gameplay video. The worker can ask you for a studio intro and a logo.

The run stops 3 times for you. No gate has a time limit or a default answer.

1. **Before the build:** "Approve the design sheet docs/game/01-design.html and the tickets in docs/game/tickets/?" Open the sheet in a browser. This is the last cheap moment to change a rule. When `incremental` is `yes`, read `docs/game/02-balance.md` too.
2. **Before the juice:** "Which ideas of docs/game/06-juice.md do you want?" Play the game first, then answer with the numbers of the ideas, for example "1, 2 and 5". You can also answer "none". The sound review still runs.
3. **Before the export:** "Export the release builds now?" Read `docs/game/10-tests.md` and play the game. Say yes when you want builds of this version.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check "sh scripts/check.sh"`, as in "Before you start".
- **You do not like the design.** Say no at the first gate and name the rule by its number. The orchestrator sends the sheet back, and the tickets must then match the new sheet.
- **The balance math is not ready.** Phase 02 stops and names the rows that fail. Change a target or the content. Do not start the build with numbers that failed.
- **horch refuses the ticket map.** A ticket names a teammate outside the team, has no check, or shares a file with a parallel ticket. The orchestrator sends the map back for a correction.
- **The sound review stops with `hark-deps-missing`.** The line names the command that installs the missing part. Approve it or run it yourself.
- **The game has no sound on purpose.** Add `--skip 08` to the plan.
- **A review asks for changes.** horch adds a fix and a new review. It stops after 2 reviews of the sound or 3 final reviews, or earlier when a round does not close findings, and asks you. Read the open lines `- [ ]` of the report before you say yes.
- **The frame times are bad on a busy computer.** Look at the host in `docs/game/09-perf.md`. Close other programs and measure again before you ask for a code change.
- **An export template is absent.** Install the version that the report names, then tell the orchestrator to continue.
- **You do not want an export.** Say so at the third gate, and tell the orchestrator to cancel the export and release the tickets that wait for it. The game and its tests stay.

## Next workflow

- `wf-game-overhaul`: for the next round of feel, balance or content.
- `wf-new-feature`: for 1 more capability.
- `wf-release-readiness`: for a go or no-go verdict before you upload a build.
- `wf-video`: for a trailer or a devblog.
- `wf-security-audit`: before you open a multiplayer game to the public.
