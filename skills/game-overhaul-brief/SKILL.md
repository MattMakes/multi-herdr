---
name: game-overhaul-brief
description: "Use when the operator asks to overhaul, finish, remake or restyle a game that exists: new graphics, VFX, sound, juice, features or balance, 'the 8 kinds of fun', 'look at the best Steam games like this', 'make a demo and a full version', 'this game needs an overhaul', 'much of this game is unfinished'. Gives the orchestrator the 3 questions to settle, the 6 stages with the teammate and the output file of each, the brief template and the rule for done. Not for a new game, 1 bug or 1 feature."
---

# Game overhaul brief

First run `horch workflow list`, unless this run already has a workflow. When `wf-game-overhaul`
fits, take it in place of this skill and tell the operator its id.

You are the orchestrator of a game overhaul. This skill fixes the questions, the order of the
work, the teammates and the outputs. Use the `orchestrate` skill for the ledger commands.

`<plan>` means the absolute path of `ai_docs/plans/<run-slug>/` in the main checkout. The folder is
not in a worktree, so put the absolute path in each ticket.

## Rules for the whole run

1. **1 run, 1 branch.** Do not plan a phase 2. Stages have no operator gate between them. Go to
   the operator at 3 points only: the questions of step 2, a `REMOVE` finding (rule 3), and the
   end of the run (the numbered list of stage 6 and the merge of the run PR).
2. **Fan out.** In a stage, spawn each unit that shares no file with another unit. 1 worker owns
   1 unit: 1 art family, 1 juice idea, 1 feature.
3. **Do not cut the game back.** Remove a feature only when the operator names it, or when a
   `REMOVE` finding of the review proves it and the operator agrees.
4. **1 kind of fun.** Each juice idea and each new feature names how it serves the primary kind.
   The 8 kinds: sensation, fantasy, narrative, challenge, fellowship, discovery, expression,
   submission.
5. **Signals, not words.** During play, tell the player with shape, color, motion and sound. Keep
   text in menus, 1 to 3 short words for each item.
6. **Learn, do not copy.** From another game take a principle (pace, feedback, reveal order). Do
   not take its names, characters, art, music, levels or look.
7. **Proof, not estimate.** A balance claim names a simulation or a bot run. A visual claim names
   a capture of the running game.
8. **Cost.** `game-design-juicer` is a top-tier seat. Spawn 1. It writes its report and stops.
   Other teammates build its ideas.

## Step 1: read the game

1. Run `git -C <game> status --short` and `git -C <game> log --oneline -20`. Check: you know the
   branch and that no uncommitted work is at risk.
2. Run `horch ledger unfinished`. Check: each old item is reopened, dismissed or in the brief.
3. Find the command that builds and starts the game (`justfile`, `README`, `scripts/`). Check: the
   file that defines the command exists. Write "not found" in the brief when no file does.

## Step 2: settle 3 questions

Take each answer that the operator's message already gives. Ask the rest in 1 message, at most 3
questions, each with its default. If no answer comes, use the default and record it in
`<plan>/decisions.md` as "assumed, not confirmed". Do not stop the run for an answer.

| # | Question | Default |
|---|---|---|
| Q1 | What must change, and what must stay? | Keep the theme, the core loop and each feature. Improve the look in the style the game has. Finish each placeholder. |
| Q2 | What does the player get at the end? | A demo of 1 to 2 hours that ends on a hook, and a longer full game with its own content. |
| Q3 | What are the limits: platforms, input, engine, pool? | The platforms of the export presets. With no presets: macOS, Windows, Linux and Steam Deck, with fullscreen, scaling and controller. Keep the engine. 1 top-tier seat. |

Do not ask the kind of fun. Stage 1 finds it in the build.

## Step 3: write the brief

Copy `references/brief-template.md` to `<plan>/brief.md` and fill each slot. Check:
`grep -nE '<[a-z"][^>]*>' <plan>/brief.md` prints no line outside "Operator
request". Give this path to each worker.

## Step 4: run the stages

Put each output at the path in the table. A stage ends when each of its files exists and is not
empty: `test -s <file>`. When the game does not use Godot, replace each `godot-*` seat of the
tables below:

| Godot seat | Unreal Engine | Other engine |
|---|---|---|
| `godot-tech-lead`, `godot-release-engineer` | `ue-tech-lead` | `opus` |
| `godot-qa-engineer` | `ue-qa-engineer` | `qa-engineer` |
| `godot-gameplay-programmer`, `godot-systems-programmer` | `ue-gameplay-engineer` | `sonnet-feature` |
| `godot-technical-artist` | `ue-technical-artist` | `opus` |
| `godot-ui-developer` | `ue-ui-engineer` | `frontend-developer` |

| Stage | Teammate | Output |
|---|---|---|
| 1 Review: gameplay | `addictive-game-design-reviewer` for an incremental, idle or upgrade game, else `opus` | `<plan>/review/gameplay.md` |
| 1 Review: gaps and placeholders | `godot-tech-lead` | `<plan>/review/gaps.md` |
| 1 Review: kind of fun and similar games | `researcher` | `<plan>/review/fun.md` |
| 2 Design: juice | `game-design-juicer` | `<plan>/design/juice.md` |
| 2 Design: look, when Q1 changes it | `design-director` | `<plan>/design/look.md` |
| 2 Design: sound, when the brief names it | `sound-engineer` | `<plan>/design/sound.md` |
| 2 Design: the spec that joins them | `spec-writer` | `ai_docs/plans/<slug>/spec.md` |
| 3 Balance proof | `game-design-incremental-specialist` for an incremental game, else `godot-qa-engineer` with the `godot-bot-balance-loop` skill | `<plan>/balance/report.md` |
| 4 Tickets | `ticket-writer` | `ai_docs/plans/<slug>/tickets/` with `MAP.md` |
| 5 Build | the seat of each ticket, see below | commits on the run branch |
| 6 Playtest proof | `godot-qa-engineer`, then a fresh seat of "1 Review: gameplay" | `<plan>/playtest/report.md`, `<plan>/playtest/review.md` |

### Stage 1: review of the built game

Queue the 3 reviews at once. They read the build and edit no game file.

- `gameplay.md`: ranked findings, each with a file, a line, 1 change and a test. A "keep" list.
- `gaps.md`: each unfinished system, placeholder, missing screen and missing platform setting.
- `fun.md`: the primary kind of fun with evidence from the build, the similar games that players
  rate best, the principle of each, and at least 3 feature ideas that serve the primary kind.

### Stage 2: design

Queue juice, look and sound at once, with the 3 reviews as inputs. Then queue the spec. Each
requirement of the spec names its source finding or idea. Each feature that the operator named in
the brief is a requirement. A problem with no settled direction goes to the creative council
(`orchestrate` section 10, "Creative work").

### Stage 3: balance proof

The proof covers the demo length, the full length, each wall and each upgrade price. A verdict of
"not ready" stops each ticket that holds a number: fix the spec, then run the proof again. Work
that holds no balance number (art, sound, VFX, menus, test levers) does not wait for this stage.

### Stage 4: tickets

1 ticket owns 1 unit and its files. A ticket that shares a file with another ticket has a
`Blocked by` edge. Run `horch ledger add-map --dry-run ai_docs/plans/<slug>/tickets/MAP.md`. Check: exit 0.
The map has a ticket for the **test levers**: they jump to a point of progression through the
game's own rules, they duplicate no rule, and no export holds them.

### Stage 5: build

| Work | Seat |
|---|---|
| Rules, controls, features | `godot-gameplay-programmer`, `godot-systems-programmer` |
| Pixel art VFX and sprite animation | `pixel-vfx-artist` |
| Shaders, particles, light, asset import | `godot-technical-artist` |
| Music and sound effects | `sound-engineer`, then `audio-reviewer` |
| Menus, settings, HUD, scaling | `godot-ui-developer` |
| Exports | `godot-release-engineer` |

Run `horch ledger plan-workers` and spawn what it says. Check: `horch ledger status` shows each
task of the map landed or cancelled with a reason.

### Stage 6: playtest proof

- `report.md`: a bot or lever run of the demo and of the full game with the time of each step
  against the spec, a capture of each screen at each target size, and the build and start result
  on each target. A target that nobody ran is "not verified".
- `review.md`: the stage 1 review again, on the new build, by a worker that did not build it.

Each Critical or Important finding becomes a ticket at once. Run at most 2 fix rounds. Then give
the rest to the operator as a numbered list.

## Done

The overhaul is done only when each line is true and has evidence:

1. Each requirement of the spec has a landed ticket, or a drop that the operator agreed to.
2. `gaps.md` has no open placeholder.
3. The balance report says "ready" or "ready (simulated)", and the playtest times are in its range.
4. The playtest report has no open Critical finding, and no crash on a target that ran.
5. The operator has 1 command that builds and starts the game from the run branch.
6. The run PR lists each stage output and each item that is "not verified". `horch ledger run gate`
   passed. The operator merges the PR.

A spec, a ticket set or a first build is not done. Continue to the next stage.
