---
name: godot-genre-blueprints
description: "Use when starting or planning a Godot 4.7 game of a known genre, or when a task asks what systems, scene layout or pitfalls a genre needs. A router: pick 1 of 27 genres (action RPG, battle royale, card game, educational, fighting, horror, idle/clicker, metroidvania, MOBA, open world, party, platformer, puzzle, racing, rhythm, roguelike, romance, RTS, sandbox, third-person shooter, FPS, simulation/tycoon, sports, stealth, survival, tower defense, visual novel), then read that one reference for its core loop, required systems mapped to the godot-* skills that teach them, a 4.7 scene tree sketch, genre-only GDScript, and pitfalls. Also holds a project-template reference for the folder layout, autoload order, pause modes, feature tags and DLC packs of a new project."
---

# Godot genre blueprints

A genre decides which systems a game needs before any code exists. This
skill maps a genre to those systems and to the `godot-*` skill that teaches
each one. It does not teach the systems itself.

Goal: build, or only plan, the systems that the task asks for, with one
genre reference as the map and the named skills as the teachers.

Done when:

- each system the task asks for is built and passes "Proving the work"; in
  a plan-only task, each is listed in build order with its skill
- the report of step 8 is sent, and it names every "Required systems" row
  you left out and why

Whoever gave you the task is who you ask (in a fleet: the orchestrator
agent). `QUESTION:` and `DONE:` are the first word of a message to them: a
question, and the final report. Ask once, with your recommendation. With
nobody to ask, record the question in your result and continue on your
recommendation.

## How to use it

1. Read `.agents/godot-project-context.md`: the project's recorded engine
   version, language, renderer, autoloads, addons and test setup. If it is
   missing, send `QUESTION:` and ask that the teammate `godot-tech-lead` (a
   worker role, not a skill) creates it with the skill
   `godot-project-context`, then wait for the file. With nobody to ask,
   read the version from `config/features` in `project.godot` and say in
   the report that the file is missing.
   Check: you can name the project's Godot version.
2. Pick one genre from the table below. Read only its reference file, not
   the whole `references/` folder.
   Check: exactly one row is chosen. If none is, go to step 5.
3. For a hybrid, the genre that owns the core loop is the primary. You may
   read one extra genre file, for the systems the primary lacks (for
   example `metroidvania.md` plus `roguelike.md` for a roguelite
   metroidvania). The limit keeps your context small.
4. A systems table can name another genre file in a row (for example
   `metroidvania.md` names `platformer.md`). That file is the one extra of
   step 3: read it only when you build that row and have not used the
   extra. Otherwise use the skills of the same row. When a table names 2
   genre files (`battle-royale.md`), prefer the one that its row lists
   first. Not counted as the extra: one named section of another file
   (`shooter-fps.md` sends you to one in `shooter.md`) and
   `project-templates.md`.
5. If the genre is not clear from the task or the project context, send one
   `QUESTION:` with your proposed genre and why. Do not guess silently. If
   the genre is clear but has no row, propose the row with the nearest core
   loop in that same `QUESTION:`, and use from it only the systems that
   match, plus "Rules that hold in every genre".
6. The task sets the scope. "Required systems" is the list to check the
   task against, not a build order: build the rows the task asks for. Load
   a row's skill (read its `SKILL.md`) only when you build that row. If a
   named skill cannot be loaded, say so in the report and do not claim that
   the row follows it.
7. For a new or empty project, also read `references/project-templates.md`.
8. Report in `DONE:` the genre and each reference you read, the systems you
   built with the skill used for each, the rows you left out and why, each
   design default you departed from, the Godot version, and the results of
   "Proving the work" below. A plan-only task reports instead: the genre,
   the systems in build order (core loop first), the skill for each, the
   open questions, and that nothing was built.

## Reading a reference

Each reference has the same parts: core loop, required systems (a table
with the skill for each), a scene tree sketch, one short GDScript block for
the one thing no other skill covers, and pitfalls.

- A row with several skills: each covers a part of what the row needs.
  Load the one for the part you build. `A or B` means alternatives: use the
  one the project already has (the project context lists the addons), else
  the first.
- "this reference" in the skill column: the "Genre code" block and the
  pitfalls of that file are the whole teaching for that row.
- Engine behaviour is a rule. A pitfall about what the engine does (for
  example `velocity *= delta` before `move_and_slide()`) holds in every
  game, as does "Rules that hold in every genre".
- Design is yours to shape. The scene tree is a starting sketch: reshape
  it for the game. Number ranges are starting values to tune. A pitfall
  about pacing, difficulty, teaching or feel is a default that worked for
  the genre: the game's design or the project context can override it. You
  decide these within the task; the requester decides the genre and the
  scope. Name each departure and its reason in `DONE:`.

## Pick a genre

| genre | reference | pick this when |
|---|---|---|
| Action RPG | `references/action-rpg.md` | real-time combat drives loot, stats and builds (Diablo, Souls-like) |
| Battle royale | `references/battle-royale.md` | many online players, one map, a shrinking zone, last one standing |
| Card game | `references/card-game.md` | the player draws and plays cards against a board (CCG, deckbuilder) |
| Educational | `references/educational.md` | the goal is that the player learns a real skill or facts |
| Fighting | `references/fighting.md` | 1v1 fights built on frame data, combos and inputs |
| Horror | `references/horror.md` | dread, scarcity and a stalking threat are the point |
| Idle / clicker | `references/idle-clicker.md` | numbers grow without input; prestige resets (incremental) |
| Metroidvania | `references/metroidvania.md` | one connected world opened by new abilities and backtracking |
| MOBA | `references/moba.md` | team heroes push lanes of minions against towers |
| Open world | `references/open-world.md` | one large streamed map with free travel and many points of interest |
| Party | `references/party.md` | 2 to 4 local players play short minigames for points |
| Platformer | `references/platformer.md` | the main verb is jumping with precise control (side view) |
| Puzzle | `references/puzzle.md` | the player solves logic or grid puzzles; undo is required |
| Racing | `references/racing.md` | vehicles race on tracks against rivals or the clock |
| Rhythm | `references/rhythm.md` | actions are judged against the beat of music |
| Roguelike / roguelite | `references/roguelike.md` | generated runs, permadeath, and optional meta unlocks |
| Romance / dating sim | `references/romance.md` | relationships with characters, schedules and routes drive the game |
| Real-time strategy | `references/rts.md` | the player commands many units, gathers and builds in real time |
| Sandbox | `references/sandbox.md` | the player edits the world (voxels, falling sand, physics toys) |
| Third-person shooter | `references/shooter.md` | over-the-shoulder gunplay, cover and aim assist |
| First-person shooter | `references/shooter-fps.md` | first-person gunplay, mouse look and a weapon view model |
| Simulation / tycoon | `references/simulation.md` | the player builds and manages a system (park, city, factory) |
| Sports | `references/sports.md` | a ball, teams, a referee and a match clock |
| Stealth | `references/stealth.md` | avoiding detection by vision, light and sound is the core |
| Survival / crafting | `references/survival.md` | needs, gathering, crafting and building keep the player alive |
| Tower defense | `references/tower-defense.md` | waves follow a path and the player places towers |
| Visual novel | `references/visual-novel.md` | text, portraits and choices that branch a story |
| New project (any genre) | `references/project-templates.md` | a new or empty project needs its folder layout, autoload order, pause modes, feature tags or DLC packs before genre work |

## Rules that hold in every genre

These come up in nearly every reference. The references do not repeat them
in full.

- **Data in Resources, state per instance.** Define enemies, items, cards,
  waves and moves as Resources (`godot-resource-pattern`). A Resource loaded
  from disk is shared: call `duplicate(true)` before one instance changes
  it, or keep runtime values in the instance.
- **The model is the truth; nodes and UI follow.** Inventory, grid, score
  and flags live in data. The HUD and the scene redraw from signals
  (`godot-event-bus`). Never read game state back from labels or node
  order.
- **Physics and timing in `_physics_process()`.** Hits, movement and fixed
  simulation steps run there. Input that needs exact timing is read in
  `_input()` or `_unhandled_input()`.
- **No heavy work on the main thread.** Load scenes with
  `ResourceLoader.load_threaded_request()`; run generation and big
  calculations in `WorkerThreadPool` tasks (`godot-multithreading`). Only
  the main thread changes the scene tree: apply results with
  `call_deferred()`.
- **Pool what spawns often.** Projectiles, damage numbers, notes, loot.
- **Seeded randomness.** Use your own `RandomNumberGenerator` with a seed
  for anything a test, a replay or a bug report must reproduce.
- **Integers for discrete values.** Money, cards, costs and counts are
  `int`. Never compare floats with `==`.
- **The server decides in online games.** Clients send intents; the server
  validates and applies (`godot-multiplayer-basics`,
  `godot-multiplayer-sync`).
- **Repeatable loops have a skill.** Waves, harvest and idle gains, time
  trials, revival, collection and secrets: `godot-gameplay-loops` has the
  manager for each. The references name it where the loop is core.
- **`StringName` for hot identifiers.** State names, flags and action names
  that are compared often: `&"idle"`.

## Proving the work

A genre system is done when it runs, not when it parses. Follow
`godot-build-verify`: headless import, the project-wide parse check, the
tests, and a smoke run of the main scene. Edit scenes as text only by the
rules of `godot-scene-files`. Name the Godot version and the results in
`DONE:`.

If a check cannot run (for example no Godot binary), or still fails after
2 attempts to fix it, stop that system. Report which check, why, and what
you tried, and do not claim that the system works.

## Version notes

The scene trees and systems tables describe roles: a character body, a
navigation agent, a tile layer. When the project's Godot names a node or an
API differently, keep the role and take the current name from
`godot-version-migration` or the class reference of that engine version.

The text was written for Godot 4.7. Examples as of 4.7: typed dictionaries
(`Dictionary[StringName, int]`), used in several code blocks, need 4.4 or
later, and `TileMapLayer` nodes replace the old `TileMap`. Compare with the
project's version from step 1. If the project uses an older 4.x, say in
`DONE:` which advice may not apply.
