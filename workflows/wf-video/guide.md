# Make a video

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-video`.

## When to use it

Use it to make 1 finished film:

- a launch film or a launch clip
- a demo that shows a product in use
- an explainer of 1 idea
- a short clip for a social feed
- 1 episode of a devblog series from the git history

A film has 15 to 90 seconds, or 3 to 15 minutes. The workflow does not make a length between these 2 ranges.

Use another workflow in these cases:

- The video only shows what a pull request changes on a web page: `wf-new-feature`. Its last step records a demo.
- The film is a cutscene inside a new Godot game: `wf-godot-game`.
- You need only 3D assets: `wf-blender-assets`.

## What you get

- The master film with sound and captions, and 1 more file for each other aspect that you ask for.
- A share kit in `docs/video/09-share-kit.md`: the path of each file, the post text, the credits, and the steps that are left for you.
- The source of the film in `video/<name>/`: brief, storyboard, timeline, scenes, and the proof of each claim. You can change 1 scene later and render again.
- The records of the work in `docs/video/`, with the review of the picture and the review of the sound.
- For a devblog, the plan of the whole series in `devblog/`.
- A pull request of the run, with the source and the records.

The film itself is not in git. It is in the media folder, `media/` in the folder of the plan, for example `ai_docs/plans/my-film/media/render/master.mp4`. To put the film in the pull request, ask the orchestrator to add it with Git LFS.

The workflow uploads and posts nothing.

## Before you start

**Repository.** The run lands its work on a git branch. In an empty folder, run `git init` and make 1 commit first. When the repository has a remote, horch pushes the run branch each time a ticket lands, also before your approval. The branch holds the storyboard, the texts and the scenes. Use a private repository, or no remote, when nobody must know the film yet. Keep `ai_docs/` out of git, because the media folder there is large.

**Request.** Say what the film is about, who watches it, how long it is, where it plays and what the viewer must do next. The director asks you when the product or the length is absent, and marks each other choice as an assumption in the storyboard. Name the aspects that you need: `16:9`, `9:16` or `1:1`. A film of 3 minutes or more is always `16:9`.

**Product.** For a capture of a real screen, the product must start on this computer with made-up data. Name the command that starts it. A worker reads an outside website only when you permit that site.

**Brand.** Give the paths of your logo, fonts and colors. For music, give a file and its licence. Without a music file, the workflow makes a simple pulse.

**Programs.** To look for ffmpeg, Chrome and Node.js, run this command:

```
horch workflow check wf-video --tools
```

Some parts of the run need programs that this command does not look for:

- All films need `python3`. Install Node.js 22 or later.
- The sound phase needs a Mac, because its worker looks for the macOS program `say`, also when nobody speaks.
- The sound review needs `hark` with its Python packages. To look for them, run `"$(horch skills path hark --script scripts/hark)" doctor`. The first choice of teammate listens through `agy`.
- A 3D scene needs Blender, or a copy of three.js in your project. No worker downloads it.
- Animated mathematics needs Manim, and LaTeX for typeset formulas.

No worker installs a program. A worker that misses one stops and tells you how to install it.

**Check command.** The phases for sound and render run the check of your repository, to prove that the film broke nothing. horch finds the check for a Cargo, Godot or Swift package. For another repository, pass the command that runs its tests. In a repository that has only films, pass `--check 'test -d video'`.

**Start.** Give your request and your answers:

```
horch workflow plan wf-video --request '<the film, its length and where it plays>' --answer form=launch --check 'npm test' --scope video/ --out ai_docs/plans/my-film/
```

Replace `npm test` with your check command, and `my-film` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. `--scope video/` keeps the sound and render phases out of your product code. An answer that you leave out gets its default. To see the plan and write nothing, add `--dry-run`.

The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-film/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Access.** No account and no secret. The workers use no cloud service for voices, music or pictures.

**Cost.** The estimate for a clip of 15 seconds with 3 scenes is 10 sessions and 42 USD at list price, with no fix round. A fix round of the sound review adds about 4 USD, and a fix round of the final review about 8 USD. More scenes cost more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

The order fixes the times first, because each picture and each sound must hit them.

1. **Choose the episode (01).** This phase runs only for a devblog. The history gives the facts, and the plan of the series decides what this film shows.
2. **Decide (02, 03).** The storyboard sets the message, the look and the time of each cut and click. Words and stills are cheap to change. Built scenes are not.
3. **Build the pictures, then the sound (04, 05).** The scenes can run in parallel. The sound comes after them, because each effect must hit the real click of a capture.
4. **Render (06).** The master needs all scenes and the finished mix.
5. **Listen (08).** The sound review comes before the final review, although its number is higher. A sound fix makes a new master, and the final review must judge that one.
6. **Judge (07).** A reviewer who did not build the film measures the master and scores it. The reviewer does not read the notes of the builders.
7. **Hand over (09).** The post text comes last, because it can claim only what the accepted film shows.

## Questions and gates

Each question has a default, so you can start with no answer.

- `form`: the default is `launch`. Say `devblog` for an episode from the git history. Say `reel` for a clip that must work without sound in a feed.
- `voice`: the default is `no`, and the film then has captions, music and effects. The voice is a computer voice. A film of 3 minutes or more has no voice.
- `three_d`: say `yes` only when a flat picture cannot show the point. 3D scenes take longer to render.
- `math`: say `yes` for a film that explains a formula, a graph or an algorithm with moving mathematics.

There is 1 gate: "Approve the storyboard docs/video/02-storyboard.md and the tickets in docs/video/tickets/?" It has no time limit. No scene and no sound is made before your answer. The run does not ask you anything about the look or the series before this gate. It takes its own recommendation and marks it as an assumption. Before you say yes, check these points:

- The look is the one that you want. The director made 3 stills, D1, D2 and D3, and their paths are in the storyboard. To use another look, say no and name it.

- The first 3 seconds show why a person must keep watching.
- Each claim is true. The proofs are in `video/<name>/claims.md`.
- The text, the length, the call to action and each assumption are right.
- For a devblog, the list of episodes, this episode, its channels, its call to action and its script are right. `docs/video/01-series.md` gives them or their paths. Your yes approves them.
- No capture shows real customer data.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **You do not like the storyboard.** Say no at the gate and name the scene. The orchestrator sends it back. The tickets must then follow the new storyboard, so tell the orchestrator to have both corrected before it asks you again.
- **An answer was wrong.** Before the gate, cancel the run and plan again with the right answer. After the gate, tell the orchestrator which scenes change.
- **horch refuses the ticket map.** A ticket names a teammate outside the team, has no check, or shares a file with a parallel ticket. The orchestrator sends the map back for a correction.
- **A worker reports an absent program.** Install it with the command in the message, then tell the orchestrator to continue.
- **The sound review stops with `hark-deps-missing`.** The line names the command that installs the missing part. Approve it or run it yourself.
- **A render has no capture or no sound.** The file is probably not in the media folder. The orchestrator asks the worker of that scene or sound to copy it there. When the worktree is gone, the worker must make the file again.
- **A review asks for changes.** horch adds a fix, a new master and a new review. It stops after 2 sound reviews or 3 final reviews, or earlier when a round does not close findings, and asks you. Watch the master and read the open lines `- [ ]` of the report before you answer. A yes starts the next phase and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue the fix and a new review. After a yes to the sound review, the final review lists the open sound lines again and can fix them. After a yes to the final review, the share kit has no post text.
- **Nobody listened to the film.** When `agy` is not available, another teammate measures the sound and cannot hear it. The share kit then tells you to listen first. It also does so when the sound changed after the sound review.
- **A review stops because the film is old.** The last fix did not copy its files to the media folder. The orchestrator asks its worker to do the copy.
- **You want to change the film after the run.** The commands that make the master again are in `docs/video/06-render.md`, section "For a fix". Do not delete the media folder before you have your final film.

## Next workflow

- `wf-video`: for the next episode of a devblog, or for a second film. Merge the pull request first, because the next run writes to the same files in `docs/video/`. A short version of a long film is a new film with its own storyboard.
- `wf-create-website`: for a landing page that shows the film.
- `wf-improve-website`: when the page of the film has visits and few sign-ups.
- `wf-release-readiness`: for a go or no-go verdict on the product before you announce it.
