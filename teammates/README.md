# teammates/

One file per team member. **Adding a file adds an option the orchestrator can
choose from** — there is no registry to update and nothing to recompile.

> **These files are live.** They are the only place agent briefings exist.
> `crates/horch-core/src/prompts.rs` holds no prompt text; it reads these files
> and substitutes `{placeholder}` spans, nothing more. `tiers.rs` is gone.
>
> ```bash
> horch teammates            # who the orchestrator can pick
> horch teammates --check    # validate before a fleet reads them for real
> horch teammates --new qa   # scaffold qa.md from _template.md
> ```
>
> Edits take effect on the next `just herdr-fleet` with no rebuild, because the
> justfile exports `HORCH_TEAMMATES_DIR` and the roster is read at run time. A
> copy is also compiled in, so an installed `horch` binary works with no repo
> checked out.

## Rules

- **Filename is the id.** `opus.md` → `horch spawn opus`. `name:` in the
  frontmatter must match, and a mismatch is a load-time error rather than a
  quietly-wrong roster.
- **A leading `_` means "not parsed."** `_template.md` and `_base/` are not
  teammates and are never read as such.
- **`system_prompt/` holds Claude system prompts.** A Claude teammate that
  sets `system_prompt: <stem>` starts with `system_prompt/<stem>.md` appended
  to Claude's own system prompt (`--append-system-prompt-file`). The file is
  plain text with no frontmatter, compiled in and overlaid like `_base/`. The
  launch copies it to `<state root>/claude/system-prompts/`, named by its
  content hash, so a resumed pane reads the same text. Every `model: opus`
  teammate uses `sr_eng_system_prompt`. A fallback on another harness drops
  it. `horch teammates --check` fails an unknown name or a non-Claude agent.
- **`offered: false` means "loaded, but not offered."** The teammate never
  appears in the roster, and routing never picks it or falls back to it. It
  still exists: its owner launches it, and `skill-intake` can attach a skill
  to it. `smoke.md` uses this, so `horch smoke fleet` keeps
  working without costing the orchestrator a roster line for a fake agent; the
  two orchestrators use it because they are launched into a pane, never spawned
  into one. An orchestrator starts with no task, so both orchestrator
  briefings end with "Acknowledge and await further instruction."
- **The top tier is reserved for the orchestrator and the creative council.**
  `fable` and `gpt-6-astra` are refused by `horch spawn` for every worker but
  the 2 seats `fable-creative` (Fable) and `astra-creative` (Astra), which
  start only when named: never as a fallback or a router's choice. The seats
  are a list in the code (`TOP_TIER_SEATS`), so a file cannot add one. The
  rule is matched on the tier name, so a version bump stays reserved.
  `horch teammates --check` fails any other offered teammate that asks for one.
- **`brief_description` is the only field the orchestrator reads** to decide
  between a specialist and a generic. One line, ≤120 characters, enforced at
  load. Everything else — persona, model, effort, skills — is applied when the
  teammate is spawned and is never in the orchestrator's context.
- **Be explicit about mode and tools.** Anything left unset is inherited from
  the operator's `~/.claude/settings.json`, which is written for an attended
  session, not for a worker in a pane nobody is watching. On this machine that
  file denies `ExitPlanMode`, so a plan-mode teammate that says nothing about
  tools cannot leave plan mode. See the `permission_mode` / `tools` block in
  `_template.md`.
- **Personas do not carry protocol.** `_base/fleet-worker.md` owns the
  `horch tell` / `horch note` / `horch done` contract, and
  `_base/fleet-orchestrator.md` owns the spawning and ledger contract; a
  persona that restates either will drift from it. `orchestrator.md` and
  `orchestrator-codex.md` are personas in exactly this sense: each is only the
  paragraph about writing for the workers below it, substituted into the one
  shared briefing at `{persona}`.
- **No fleet pane spawns subagents.** A subagent's work never reaches the
  ledger or the grid, and splitting the work is the orchestrator's decision,
  not a worker's. A worker that needs more hands sends `QUESTION:` to the
  orchestrator. Prose alone did not hold this, so the switch carries it: every
  `agent: claude` teammate the orchestrator can spawn, and the orchestrator
  itself, sets `disallowed_tools: [Agent]`, and `horch teammates --check` fails
  one that does not. `allow_subagents: true` waives the check for one teammate
  and denies nothing by itself; nothing shipped sets it. The Codex teammates
  carry the same rule as `args: ["-c", "features.multi_agent=false"]`.
- **The orchestrator delegates only to workers.** The Claude orchestrator
  also denies `RemoteTrigger`, which starts a cloud agent, and
  `allow_subagents` cannot waive either deny for it. Its briefing forbids a
  nested agent CLI (`claude -p`, `codex exec`) started from a shell.
- **Some capabilities are the orchestrator's alone.** The bundled
  `orchestrate`, `skill-creator` and `ddd-orchestrate` skills and
  `remote_control: true` are
  refused by `horch teammates --check` on any other teammate. Every Claude
  pane switches off the ambient skill-creator copies (the official plugin and
  the claude.ai-synced skill) and states `remoteControlAtStartup`, `false`
  except on the orchestrator. The Claude orchestrator starts in
  `permission_mode: auto`.
- **Agent-to-agent messages use Simplified Technical English (STE).** The rule
  lives in `_base/fleet-worker.md` and `_base/fleet-orchestrator.md`.

## The team

`product-lead`, `researcher`, `staff-engineer`, `designer`,
`architect-reviewer`, `root-cause-auditor`, `frontend-developer`,
`backend-developer`, `qa-engineer` and `technical-writer` are the specialists. Their `phase` selects a small portable
skill catalog embedded in horch; `skills` adds named bundled skills for that
role. Skills are discovered by each harness and read only when relevant.
`product-lead` adds `product-requirements`, `staff-engineer` adds
`system-design` (and names `api-contracts` and `data-migrations`),
`architect-reviewer` adds `architecture-review`, and `backend-developer` adds
`api-contracts` and `data-migrations`. `root-cause-auditor` adds
`patch-around-audit`: it finds code that was patched around a stale comment,
test or core flaw, reports each site with its evidence, and fixes the root
cause when its task says so. It audits by default and keeps Edit for the fix.
`qa-engineer` and `frontend-developer` name `ui-prop-tester` under
`available_skills`: property-based random walks over a web page or a terminal
program, with replay and shrinking of each failure.
`technical-writer` adds `document` and `check`: it writes README, guide,
recipe, `changelog.d/` fragment and migration-note changes, and runs every documented
command against the repository. It does not implement source-code features.
Claude specialists set `inherit_plugins: false` to switch off globally enabled
plugins while preserving other operator settings and their declared MCP tools.

Researcher, product-lead and designer default to `research`; staff-engineer and
orchestrators to `plan`; reviewers and QA to `validation`; other workers to
`implementation`. Override a task with `horch spawn opus --phase research`.
Resume preserves the recorded phase unless `--phase` overrides it; old records
without a phase use the current teammate default. A phase selects guidance,
not permission mode or tool access.

## The design team

Seven more specialists cover visual design. Each carries bundled design skills
by name, not by phase, so `--phase` never hands them to another teammate.

| teammate | phase | agent, model, effort | MCP servers | use for |
|---|---|---|---|---|
| `design-director` | research | claude, opus, high | none | direction contract and storyboard; no production code |
| `design-critic` | validation | claude, opus, high | playwright | scored review with screenshots; never edits code |
| `landing-page-builder` | implementation | claude, opus, medium | playwright, chrome-devtools, context7 | landing and marketing pages |
| `design-system-engineer` | implementation | claude, sonnet, medium | playwright, context7 | tokens, themes, components, brand kit |
| `motion-engineer` | implementation | claude, opus, medium | playwright, chrome-devtools, context7 | GSAP scroll scenes and transitions |
| `visual-prototyper` | implementation | codex, gpt-6.2-sol, medium | none | generated images and a static prototype |
| `one-page-design` | research | claude, opus, medium | none | one printable one-page design sheet (HTML) of a game or feature design, picture first |

`design-critic` denies `Edit` and `NotebookEdit` but keeps `Write` for its one
critique file. Every builder takes screenshots at 390, 768 and 1440 px before
it reports done. `visual-prototyper` uses Codex image generation when the
session has it, and writes prompts and placeholders when it does not.
`design-system-engineer` runs on sonnet because the direction contract
supplies the judgement; spawn `opus` for a system with no direction. The
orchestrator's pipeline for these seats is in `skills/orchestrate/SKILL.md`
under "Design work".

Inspect catalogs and context estimates with `horch skills --phase validation`.
The built-in roster requires no local plugin paths. Custom Claude teammates can
still declare `plugin_dirs` (`~/` expands at launch); `horch teammates --check`
verifies those paths exist. `disable_skills` conflicts with phase, skills, or
plugin directories.

## The Unreal Engine team

Eleven `ue-*` specialists staff Unreal Engine work. Each sets
`offer_when: ["*.uproject"]`, so the fleet orchestrator is offered them only
when the project has a `.uproject` file at the top level or one level down.
`horch spawn ue-<name>` still works in any project.

| teammate | wave | phase | agent, model, effort | use for |
|---|---|---|---|---|
| `ue-tech-lead` | 1 | plan | claude, opus, high | runs first: writes `.agents/ue-project-context.md`; plans modules and plugins |
| `ue-gameplay-engineer` | 1 | implementation | claude, opus, medium | actors, components, gameplay framework, GAS, tags, data assets |
| `ue-network-engineer` | 1 | implementation | claude, opus, medium | replication, RPCs, prediction, net movement, dedicated servers |
| `ue-technical-artist` | 1 | implementation | claude, opus, medium | materials, Niagara, audio, Sequencer, procedural content |
| `ue-qa-engineer` | 1 | validation | claude, sonnet, high | headless builds, automation tests, crash repros, profiling |
| `ue-code-reviewer` | 1 | validation | claude, opus, high | UE C++ review; never edits |
| `ue-character-engineer` | 2 | implementation | claude, opus, medium | movement modes, animation, cameras, Enhanced Input |
| `ue-ai-engineer` | 2 | implementation | claude, opus, medium | AI controllers, behavior trees, EQS, State Tree, Mass |
| `ue-ui-engineer` | 2 | implementation | claude, opus, medium | UMG, Slate, Common UI, MVVM, gamepad focus |
| `ue-tools-engineer` | 2 | implementation | claude, opus, medium | editor modules, customizations, validators, editor scripts |
| `ue-world-engineer` | 2 | implementation | claude, opus, medium | World Partition, streaming, PCG, collision, save games |

Every one runs on Claude: native Windows refuses a Codex teammate that has
skills, and most Unreal work happens on Windows. Only `ue-tech-lead` and
`ue-code-reviewer`, which read and plan but never build, fall back to
`codex-sol`. The builders and `ue-qa-engineer` have no fallback: a Codex pane
runs with the network off and `workspace-write`, which may block the shared
Derived Data Cache, and nobody has tried it on a UE project yet. When the
Claude pool is out, `horch route` refuses and the orchestrator waits. Add a
Codex fallback after a trial on a real project. Every implementation
teammate and `ue-qa-engineer` carry `ue-build-verify`. `ue-technical-artist`
and `ue-tools-engineer` also may load `ue-editor-scripting`, and so they may
change an asset through editor Python or a commandlet. The others never
touch `.uasset` or `.umap` files and list the asset change for a human.
Each teammate expects at most 3 domain skills. `code-standard` does not count
against that cap, and every implementation teammate and `ue-qa-engineer` also
expect it. `available_skills:` names the related skills that a task may load.

Each persona carries the same six standing rules: read
`.agents/ue-project-context.md` first, never write asset bytes, check APIs in
the engine headers, one build at a time per working copy, a `DONE:` that
names the target, the configuration and the automation filter with its
result, and the Git LFS lock rules. The `ue-*` skills target UE 5.8, the
latest release on 2026-10-04 (hotfix 5.8.3).

Version control is Git with Git LFS, not Perforce. `.uasset`, `.umap` and
the other binary types are LFS files marked `lockable`. A worker locks an
asset with `git lfs lock` only when the orchestrator assigned that asset,
reports a lock held by someone else as `BLOCKED:`, never runs
`git lfs unlock --force`, and never makes a read-only file writable with
`chmod`. A new worktree needs `git lfs pull`; every worktree of a clone
shares the LFS objects in the common `.git/lfs`. The recommended
`.gitattributes` and the full rules are in
[`skills/ue-build-verify/references/git-lfs.md`](../skills/ue-build-verify/references/git-lfs.md).

Every `ue-*` teammate except `ue-code-reviewer` sets `requires: [git-lfs]`,
and `blender-artist` sets `requires: [blender, git-lfs]`. Their rules tell
them to run `git lfs lock` or `git lfs pull`. `ue-code-reviewer` does not,
because it never builds, edits or commits. When the project is offered one of
them, `horch doctor` checks that `git lfs version` works.

## The Godot team

Twenty `godot-*` specialists staff Godot 4 work. Each sets
`offer_when: ["project.godot"]`, so the fleet orchestrator is offered them
only when the project has a `project.godot` file at the top level or one
level down. Each also sets `requires: [godot]`, and `horch doctor` then looks
for the engine (`GODOT_PATH`, then `godot` on PATH, then the macOS app
bundle) and checks that `--version` is 4.3 or later. `horch spawn godot-<name>`
still works in any project.

Every Godot teammate expects the `godot-library` skill, a reference library
of advanced and less-common techniques. The 2nd paragraph of each briefing
names `references/version-ledger.md`, `references/principles-and-performance.md`
and the shelves for that role
(`docs/specs/godot.md`, GDW-13). When you add a shelf, name it in at least 1
seat and link it in the skill's index.

| teammate | wave | phase | agent, model, effort | use for |
|---|---|---|---|---|
| `godot-tech-lead` | 1 | plan | claude, opus, high | runs first: writes `.agents/godot-project-context.md`; plans scenes, autoloads, features |
| `godot-gameplay-programmer` | 1 | implementation | claude, opus, medium | player controllers, state machines, components, combat, game loops, input, physics |
| `godot-systems-programmer` | 1 | implementation | claude, opus, medium | Resources, abilities, inventory, economy, quests, save/load, event bus |
| `godot-ui-developer` | 1 | implementation | claude, opus, medium | Control scenes, themes, HUDs, menus, responsive layout, localization |
| `godot-technical-artist` | 1 | implementation | claude, opus, medium | shaders, particles, 2D and 3D scenes, lighting, asset import, audio |
| `godot-qa-engineer` | 1 | validation | claude, sonnet, high | headless parse checks, GUT and gdUnit4 tests, bug repros |
| `godot-code-reviewer` | 1 | validation | claude, opus, high | GDScript and C# review; never edits |
| `godot-animator` | 2 | implementation | claude, opus, medium | AnimationPlayer, AnimationTree, tweens, sprite animation |
| `godot-cutscene-director` | 2 | implementation | claude, opus, medium | cutscenes: skippable in-engine sequences, camera staging, timing, subtitles, music sync, Movie Maker capture |
| `godot-ai-programmer` | 2 | implementation | claude, opus, medium | navigation, state machines, LimboAI and Beehave behavior trees |
| `godot-network-engineer` | 2 | implementation | claude, opus, medium | MultiplayerAPI, RPCs, spawners, synchronizers, dedicated servers |
| `godot-world-builder` | 2 | implementation | claude, opus, medium | TileMap layers, GridMap, CSG, procedural levels, cameras |
| `godot-narrative-programmer` | 2 | implementation | claude, opus, medium | dialogue, Dialogue Manager, Popochiu, quests, localized text |
| `godot-performance-engineer` | 2 | implementation | claude, opus, high | profiling, frame time, threads, physics cost, asset size |
| `godot-release-engineer` | 2 | implementation | claude, sonnet, medium | export presets and builds, mobile and web targets; never uploads |
| `godot-csharp-engineer` | 3 | implementation | claude, opus, medium | GDScript-C# interop, `dotnet build`, source generators |
| `godot-tools-engineer` | 3 | implementation | claude, opus, medium | EditorPlugins, `@tool` scripts, inspector plugins, addon packaging |
| `godot-native-engineer` | 3 | implementation | claude, opus, medium | GDExtension in C++, `godot-cpp`, per-platform libraries |
| `godot-xr-developer` | 3 | implementation | claude, opus, medium | OpenXR, controllers, hand tracking, VR comfort, frame budget |
| `godot-porting-engineer` | 3 | implementation | claude, opus, medium | upgrade to 4.7, 2D/3D ports, single to multiplayer, desktop to mobile |

Every one runs on Claude, and every one falls back to `codex-sol`. A builder
or `godot-qa-engineer` in a Codex pane runs every Godot command through
`godot-build-verify/scripts/godot-run.sh`: it keeps the user data directory
inside the project and sets the TLS overrides of
`docs/live-checks/godot-codex.md`. Every implementation
teammate and `godot-qa-engineer` carry or may load `godot-build-verify`, and
every seat that edits scenes carries or may load `godot-scene-files` (only
`godot-world-builder` expects it). `godot-code-reviewer` denies
`Edit`, `Write` and `NotebookEdit`, the same as `ue-code-reviewer`.
`godot-release-engineer` builds export artifacts and never uploads them (no
`butler push`, no store upload); like `app-release-preparer`, it ends at a
plan for the orchestrator. Each teammate expects at most 3 domain skills, and
`available_skills:` names the related ones. `code-standard` does not count
against that cap, and every implementation teammate and `godot-qa-engineer`
also expect it.

`godot-cutscene-director` carries the own-text `godot-cutscenes` skill. A
game cutscene must give control back in a known state, so the skill builds
every scene on 1 clock (an `AnimationPlayer`), sets every kept fact in 1
function that a full play and a skip both call, and tests that a skip at 5
times gives the end state of a full play. It also carries the film team's
techniques in engine form: timing and easing by role, beat markers from
`audio/beats.json`, subtitle cues from `audio/sync-sheet.json`, painterly
parallax, mask reveals, line boil, particles that scrub and the post-effect
finish. It hands a Movie Maker plate to the `video-*` team for a trailer.

C# is a language, not a domain. Every builder except `godot-csharp-engineer`
sets `skills_when: {"*.csproj": [godot-csharp-godot, godot-csharp-signals]}`,
so a C# project adds the 2 C# skills to its launch. `godot-csharp-engineer`
carries them always and owns interop, .NET builds and source-generator
problems.

Each persona carries the same six standing rules: read
`.agents/godot-project-context.md` first; treat `.tscn` and `.tres` files with
care, never touch `.godot/` or `.import` files, and commit the `.uid`
sidecars; check APIs against a `godot --doctool` dump of the project's engine;
run headless only, with one import at a time per working copy; a `DONE:` that
names the Godot version, the parse check and the tests with their result (and
`dotnet build` on C#); use an addon skill only when that addon is in
`addons/` at the pinned version. The `godot-*` skills target Godot 4.7, the
latest stable release on 2026-10-04 (4.7.2).

## The Blender teammate

| teammate | phase | agent, model, effort | use for |
|---|---|---|---|
| `blender-artist` | implementation | claude, opus, medium | Blender models, retopology, UVs, collision, LODs, rigs; FBX exports for the UE team |
| `blender-builder` | implementation | claude, opus, medium | Blender assets for any target (Godot, Unity, Unreal, Roblox, web, render): model, UV, PBR, bake, export |
| `blender-qa` | validation | claude, sonnet, high | Blender asset QA: topology, UVs, scale, materials, budgets, exports; reports numbers and renders, fixes nothing |
| `blender-3d-printer` | implementation | claude, opus, medium | Cleans Blender, STL, 3MF and OBJ models for FDM and resin printing: watertight, walls, overhangs, scale, export |
| `blender-cinematographer` | implementation | claude, opus, medium | Blender film shots for the video team: camera moves, lighting, look-dev, headless frame renders as timeline plates |

`offer_when: ["*.blend", "*.uproject"]`. It drives Blender through the
official Blender Lab MCP server, pinned by commit, with no telemetry and no
asset downloads. Its headless tools need only a `blender` binary (on PATH,
or `BLENDER_PATH`); the live tools need Blender 5.1+ with the Blender Lab MCP
add-on. Its `env` sets `BLENDER_PATH: "{path_of:blender}"`: an `env` value that
is exactly `{path_of:<tool>}` (today only `blender`) becomes the resolved path
of that tool, found like `horch doctor` finds it (`BLENDER_PATH`, then
`blender` on PATH, then the macOS app). When the tool is not found, the
variable is left out and the launch still works. It expects `blender-ue-pipeline`, `blender-modeling` and `blender-rigging`, and
may load `blender-baking` and `ue-editor-scripting`. It
exports to a source-art folder and never writes `.uasset`; `ue-technical-artist`
or `ue-tools-engineer` imports. No fallback: Codex has no MCP parity here.

`blender-cinematographer` makes the 3D shots of a video. It is offered on a
`*.blend` file, a `timeline.json` or a `video` folder, and requires Blender.
It expects `blender-core`, `blender-lighting-lookdev` and `blender-rendering`,
may load `blender-scene-setup`, `blender-animation` and `video-plates`, has no
MCP server, and works headless from a shot script so that another worker can
render the shot again. It renders frames to a folder, encodes once, and
delivers a plate with a sidecar to the video team. A model, a rig or a
material that a shot needs is a task for `blender-builder`. No fallback.

## The video team

Ten specialists make a rendered video: a launch film, product demo, CLI
walkthrough, concept explainer or social cut. They carry the 16 own-text
`video-*` skills by name. The orchestrator runs them in wave 0 and 6 build
waves from
`skills/orchestrate/references/video-pipeline.md`. 3 of them are scene
builders for 1 kind of scene each, next to `video-animator`: the director's
`Renderer` line in `DIRECTION.md` says which builder a scene needs. A Blender
shot comes from `blender-cinematographer` (see "The Blender teammate").

| teammate | phase | agent, model, effort | skills | use for |
|---|---|---|---|---|
| `video-producer` | plan | claude, opus, high | `video-produce`; names `game-highlight-reel` | workflow pick, `PRODUCTION.md`, blind A/B labels, taste notes, batch summary, share kit |
| `video-director` | plan | claude, opus, high | `video-direction`, `video-storyboard`, `video-motion-styles` | brief, direction with a named style per direction, storyboard, `timeline.json` and the plan gate |
| `video-capture` | implementation | claude, sonnet, medium | `video-capture`; names `game-highlight-reel` | deterministic browser and terminal plates with telemetry |
| `video-audio` | implementation | claude, sonnet, medium | `video-audio`, `video-storyboard` | voice-over, timing reconciliation, beat grid, SFX, -14 LUFS master |
| `video-animator` | implementation | claude, opus, medium | `video-motion`, `motion-gsap`, `video-motion-craft`; names `video-character`, `video-motion-match` | deterministic HTML scenes, character rigs, reference matching, animator timing and the audit for template motion |
| `video-illustrator` | implementation | claude, opus, medium | `video-art-motion`, `video-motion`, `video-motion-craft` | painterly and hand-drawn scenes in code: living paintings in an art style, doodles, line boil, seamless loops |
| `video-math-animator` | implementation | claude, opus, medium | `video-manim`, `video-plates`, `video-motion-craft` | Manim scenes (formulas, graphs, geometry, algorithm steps) as frame-exact plates |
| `video-3d-animator` | implementation | claude, opus, medium | `video-webgl`, `video-motion`, `video-motion-craft`; names `video-plates` | three.js scenes, particle systems, shaders and the post-processing finish, deterministic per frame |
| `video-editor` | implementation | claude, sonnet, medium | `video-render`, `video-plates`; names `game-highlight-reel` | plate checks and layer composites, frame-stepped render, `render/master.mp4`, aspect variants, publish pack |
| `video-critic` | validation | claude, opus, high | `video-qa`, `video-direction` | numeric render QA and a blind 8-axis review |

No `offer_when`: an ordinary code repo asks for a launch video before any
`timeline.json` exists. No `requires`: each persona checks `ffmpeg`,
`ffprobe`, `node`, `python3`, Chrome and macOS `say` as it needs them, and
reports `BLOCKED:` with the install step. No fallback: Chrome, `ffmpeg` and
`say` are not live-checked in the Codex sandbox. `video-audio` also carries
`video-storyboard`, because its gate runs `check_timeline.py` from that
sibling skill, and a bundle holds only the teammate's own skills.
`video-critic` denies `Edit` and `NotebookEdit` but keeps `Write` for its
`qa/` reports. Spawn a new `video-critic` for each review round.

Optional tools are never installed or downloaded by a teammate. Each one is
used only when the host already has it, and its persona's preflight names
the install step: Manim (and LaTeX) for `video-math-animator`; a vendored
three.js, particle, post-processing or tuning-panel library for
`video-3d-animator`; librosa and WhisperX for `video-audio`
(`sync_sheet.py --words-dir` takes the word files); the EffectCraft command
line for a layer composite; Remotion, only after the operator answers its
licence question; and the Openverse search for `sound-engineer`, which is a
network service. `skills/README.md` lists the public projects whose
techniques each skill restates.

## The DDD team

Eleven specialists staff a DDD run: 1 persona per step of the 10-step DDD
workflow, plus `ddd-decision-strategist`. Each sets `offer_when: ["ddd"]`, so
the fleet orchestrator is offered them only when the project has a `ddd`
entry at the top level or 1 level down. Each also sets `requires: [node]`,
and `horch doctor` then checks that `node --version` is 18 or later. Every
member is `agent: claude` and denies `Agent`.

| teammate | step | phase | agent, model, effort | fallback | skills |
|---|---|---|---|---|---|
| `ddd-understand` | 01 | research | claude, opus, medium | `codex-sol` | `ddd-understand` |
| `ddd-discover` | 02 | research | claude, opus, medium | `codex-sol` | `ddd-discover` |
| `ddd-decompose` | 03 | plan | claude, opus, high | `codex-sol` | `ddd-decompose` |
| `ddd-strategize` | 04 | plan | claude, opus, high | `codex-sol` | `ddd-strategize` |
| `ddd-connect` | 05 | plan | claude, opus, high | `codex-sol` | `ddd-connect` |
| `ddd-organise` | 06 | plan | claude, opus, high | `codex-sol` | `ddd-organise` |
| `ddd-balance` | 07 | validation | claude, opus, high | `codex-sol` | `ddd-balance` |
| `ddd-decision-strategist` | any | plan | claude, opus, high | `codex-sol` | none; `decision-options` available |
| `ddd-define` | 08 | plan | claude, sonnet, medium | `codex-terra` | `ddd-define` |
| `ddd-code` | 09 | implementation | claude, sonnet, medium | `codex-terra` | `ddd-code` |
| `ddd-contracts` | 10 | implementation | claude, sonnet, medium | `codex-terra` | `ddd-contracts` |

`ddd-decision-strategist` also denies `Edit` and `NotebookEdit`. It keeps
`Write` for 1 file, `<ddd-dir>/decisions/<decision-id>.md`, and never edits
step JSON or code, so several strategist tasks can run at the same time.

The step skills are text only. Workers run the `ddd` CLI through
`horch skills path ddd-orchestrate --script ...` and read its shared
references through `horch skills read ddd-orchestrate`. Codex workers can
run `horch skills path`, because the worker execpolicy allows it.

`orchestrator` and `orchestrator-codex` name `ddd-orchestrate` in
`available_skills`, so a run that is not a DDD run pays only its name. The
`orchestrate` skill tells the orchestrator to load it when the operator asks
for a DDD run or a `ddd/` workspace is active. It plans the tasks with
`ddd plan`, stops at DDD Gate 1 and DDD Gate 2, and fans steps 08 to 10 out
per bounded context ([ADR 0202](../docs/adr/0202-ddd-steps-08-to-10-fan-out-per-bounded-context.md)).

## The pixel VFX teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `pixel-vfx-artist` | implementation | claude, opus, medium | `codex-sol` | pixel art effects and sprite animations as code; sprite sheets and JSON for any engine |

It carries `pixel-vfx` and `pixel-vfx-library` and names `art-direction` and
`godot-particles-vfx`. A Godot project adds `godot-pixel-art-pipeline` through
`skills_when`.
It is offered in every project, because pixel games ship on many engines and
on the web. It needs only `node` and the Read tool, which shows PNG files, so
it has no MCP servers and `requires:` nothing. Every effect goes through at
least 3 rounds of render, look and fix before `DONE:`.

## The data model designer

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `database-dojo` | plan | claude, opus, high | `codex-sol` | the data model of an application or a game: a schema, a save format or a persistence layer, for a relational, NoSQL or graph store |

It carries `schema-design-relational`, `schema-design-nosql` and
`schema-design-graph`, and names `data-migrations`, `system-design` and
`api-contracts`. It reads the fit check of each skill to choose the database
type, then follows that skill step by step. It answers the interview from the
ticket, the spec and the code first, and sends the open questions to the
orchestrator in 1 `QUESTION:` message. It writes the data model record to the
path the task names, or `ai_docs/plans/<slug>/data-model.md`, and writes no
application code. The orchestrator spawns it before a task that makes or
reshapes a data model, a schema, a save format or a persistence layer.

## The incremental game designer

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `game-design-incremental-specialist` | plan | claude, opus, high | `codex-sol` | the math of incremental, idle and upgrade-driven games: design and prove a new game, rebalance a built game with the smallest change, add a system, install the tuning bench; says "not ready" when the proof fails |

It carries `incremental-game-design` and names `game-juice`,
`godot-economy-system`, `godot-gameplay-loops` and `godot-bot-balance-loop`. A
Godot project adds `godot-balance-model-data` and `godot-upgrade-tree-design`
through `skills_when`. It is offered in every
project, because it also works from a design document or an idea before any
project file exists. The design, the proof and the scan of a Godot project
need no engine, so it `requires:` nothing; the skill's scripts need `python3`,
and the workbook needs `openpyxl`. Only the tuning bench runs Godot, and only
when the task asks for it. It has no question tool: it sends the interview
(play pattern, targets, systems, content) to the orchestrator in groups of 4
questions or fewer, and the orchestrator asks the operator. It writes a
report, a model, a proof file and pacing workbooks (.xlsx) to the folder the
task names, or `ai_docs/progression/<game>/`, and changes no game file unless
the task says so. A game build needs a design task for this seat before the
specification, and a balance task for it after the build. Do not build from a
design whose verdict is "not ready". For a full juice pass it points the
orchestrator at `game-design-juicer`.

## The incremental game reviewer

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `addictive-game-design-reviewer` | plan | claude, opus, high | `codex-sol` | a gameplay review of a built incremental, idle or upgrade-driven game: what to rebalance, redo, add, remove, automate or reveal so that players want one more upgrade |

It carries `addictive-game-design-review` and names `incremental-game-design`
and `game-juice`. The skill is text only. It comes from research on reward
and progression: 8 research findings with their limits, 6 patterns from 6
known games, and 18 checks. "Addictive" means that the player continues by
their own choice; a system that holds a player by pressure, loss or deceit
is a finding to remove. The seat is offered in every project and `requires:`
nothing, because it reads source and data files and runs no engine. It
denies `Edit` and `NotebookEdit`: it writes only its report, to the file the
task names, or `ai_docs/game-review/<game>/review.md`. Each finding has a
file, a line, 1 change and a test. It does not prove new numbers: a
rebalance finding goes to `game-design-incremental-specialist`, and a
feedback finding goes to `game-design-juicer`.

## The skill intake and app recreation team

2 controllers share the intake roles. Each controller is offered everywhere
and starts each clean-room role as a separate fleet worker with
`horch spawn --exact`. The 6 role teammates are not offered.

- `skill-importer` imports a skill from a GitHub repo or a local folder with
  the `skill-intake` skill: a security sweep, a clean-room rewrite, a verify
  gate, and an install. It starts roles with `intake spawn`. Its
  `spawn_only` names the 5 shared roles, so a skill harvest never starts
  `intake-observer`.
- `app-recreator` recreates an outside app with the `app-recreate` skill:
  quarantine, a capability list, a clean-room rebuild per unit, and an
  export. It starts roles with `recreate spawn`. Its `spawn_only` names the 5
  shared roles and `intake-observer`.

| teammate | agent, model, effort | side | reads | writes | offered |
|---|---|---|---|---|---|
| `skill-importer` | claude, opus, high | controller, never opens source | `intake` output, status files | through `intake` only | everywhere |
| `app-recreator` | claude, opus, high | controller, never opens source | `recreate` output, status files | through `recreate` only | everywhere |
| `intake-auditor` | claude, opus, high | contaminated | `contaminated/` | `contaminated/` | not offered: started only by a controller |
| `intake-observer` | claude, opus, medium | contaminated, app base only | `contaminated/` | `contaminated/`, by its brief only `runs/` and `status/` of its task | not offered: started only by `app-recreator` |
| `intake-analyst` | claude, opus, medium | contaminated | `contaminated/`, `drafts/` | `drafts/` | not offered: started only by a controller |
| `intake-sanitizer` | claude, opus, medium | source-blind | `drafts/` | `drafts/` | not offered: started only by a controller |
| `intake-writer` | claude, opus, medium | clean | `clean/` | `clean/` | not offered: started only by a controller |
| `intake-reviewer` | claude, opus, medium | clean, fresh | `clean/` | `clean/` | not offered: started only by a controller |

There are 2 state bases: `~/.local/state/skill-intake/` and
`~/.local/state/app-recreate/`. The 5 shared roles carry both skills, and
their rules name the same side roots under both bases. The brief selects
the playbook: a brief with a `Role file:` line selects the role file of
`app-recreate`, and a brief without one selects the role file of
`skill-intake`. Each role's trust
wall is static frontmatter: `tools:`, `disallowed_tools` path rules, and an
OS `sandbox:` whose read, write and deny lists name only its own side roots.
`intake-observer` opens only the contaminated side of the app base. It
denies the whole skill-intake base and Edit on `quarantine/`.

The role sandboxes have no network. Each controller reaches only
`github.com`, `codeload.github.com` and `objects.githubusercontent.com`, and
writes only under its own base. Every intake teammate denies `Agent`,
`WebFetch`, `WebSearch` and `NotebookEdit`, and has no fallback. Each
controller also denies Read on `contaminated/*/quarantine/**` of its base.
`app-recreator` also denies Read on `contaminated/*/runs/*/scripts/**`, the
web script bodies, and the Bash commands `horch tell intake-writer*` and
`horch tell intake-reviewer*`: a clean role gets only its brief.

macOS Seatbelt does not nest, and horch refuses `sandbox.excludedCommands`
([ADR 0022](../docs/adr/0022-sandboxed-claude-panes-force-sandbox-keys-horch-sets.md)).
So no pane runs the outside app. `intake-observer` writes an observation
plan, and `app-recreator` sends the operator the
`recreate observe-run --task <T> --plan <plan> --plan-sha256 <digest>` command that `recreate`
prints. An export to a folder outside the app base is also a command for
the operator: `recreate export --task <T> --dest <path>`.

## The mutation test engineer

`mutation-test-engineer` (validation; claude, opus, high; falls back to
`codex-sol`) writes tests that are proven able to fail. For each test it names
a fault, applies it to the production code, watches the test fail at an
assertion, and reverts it. It also audits tests that exist for ones that
cannot fail, and triages the surviving mutants of a tool run. It is offered in
every project. Spawn it when a value crosses a boundary where a default or a
fallback would hide its loss (a file format, a copy of one struct into another,
a layered lookup, a permission check), when a bug got past passing tests, or
when a change needs more than "the tests pass".

It expects `mutation-testing`, `test-oracle-audit` and `tdd`. In a project with
a `Cargo.toml` it also expects `cargo-mutants` and `rust-testing`
(`skills_when`). It does not change production code unless its ticket says to
fix what it finds; then the failing test comes first and the fix is its own
commit.

## The refactor guru

`refactor-guru` (implementation; claude, opus, high; falls back to
`codex-sol`) changes or replaces code with no change in behavior that nobody
decided. It is offered in every project. It works in 3 parts, and loads the
skill of each part when the part starts: `change-impact-map` (every use case
and effect), `characterization-tests` (pin what the code does now, with
`seams-and-dependency-breaking` when a test cannot be written), then
`safe-swap` (change or replace the code with every pin green). It also
may load `tdd` and `mutation-testing`. A ticket that says "map" or "pin" stops
after that part. A ticket that says "refactor" or "replace" does all 3 parts.
It leaves an impact map, a coverage table and a debt list.

## The Rust team

Three specialists staff Rust work. Each sets `offer_when: ["Cargo.toml"]` and
`requires: [rust]`, so `horch teammates` offers them in a Cargo project and
`horch doctor` checks `cargo`, `rustc` and `cargo clippy`. Each falls back to
`codex-sol`.

| teammate | phase | agent, model, effort | use for |
|---|---|---|---|
| `rust-developer` | implementation | claude, opus, medium | crates and workspaces, ownership, async, `unsafe`, error types, test-first builds |
| `rust-reviewer` | validation | claude, opus, high | ownership, `unsafe` soundness, async cancellation, API contracts; never edits |
| `rust-qa-engineer` | validation | claude, sonnet, high | failing unit, integration and property tests first; `cargo test`, fuzz and Miri runs |

`rust-reviewer` denies `Edit`, `Write` and `NotebookEdit`, the same as
`godot-code-reviewer`. The 7 own-text skills are `rust-unsafe-review`,
`rust-async`, `rust-cargo-workspace`, `rust-perf`, `rust-fuzz`,
`rust-testing` and `rust-error-handling`. Each is expected or available on at
least 1 Rust seat (`docs/specs/godot-rust-support.md`, GRS-06 and GRS-07).

## The Swift and Apple team

Seven specialists staff Swift and Apple-platform work. Each sets
`offer_when: ["*.xcodeproj", "*.xcworkspace", "Package.swift"]`, so the fleet
orchestrator is offered them only on an Apple project. All except
`codex-swift-reviewer` set `requires: [xcode]`, so `horch doctor` checks
`xcodebuild` and its first launch when the project is offered them.

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `swift-developer` | implementation | claude, opus, medium | none | SwiftUI features, SwiftData, Swift 6 concurrency |
| `apple-platform-developer` | implementation | claude, opus, medium | none | App Intents, widgets, Live Activities, background tasks, focus |
| `swift-reviewer` | validation | claude, opus, high | `codex-sol` | Swift review: concurrency, modern API, performance, Keychain; never edits |
| `swift-qa-engineer` | validation | claude, sonnet, high | none | Swift Testing, XCTest migration, simulator repros |
| `apple-accessibility-auditor` | validation | claude, sonnet, high | `codex-terra` | VoiceOver, Dynamic Type, Voice Control, UI copy; never edits |
| `app-release-preparer` | implementation | claude, sonnet, medium | none | archive, export, readiness audit, notes; writes the upload command for a human; never uploads or submits |
| `codex-swift-reviewer` | validation | codex, gpt-6.2-sol, high | `opus` | cross-vendor Swift review of Claude-built changes |

Every persona's first move is a toolchain check (`xcodebuild -version`,
`swift --version`, `xcrun simctl list devices available`). A builder or QA
pane reports `BLOCKED:` without it; a reviewer or auditor reviews the source
and says it had no build. The builders and QA have no fallback: a Codex pane
is untested with Xcode and the simulator, and a fallback takes the
fallback's MCP servers, so the build server would be gone.

The panes that build carry `mobilebuildmcp` (formerly XcodeBuildMCP),
pinned at 2.7.1, with the workflows each one needs switched on in the
server's `env`. The builders, the reviewers and the auditor carry the report's
house style for the points where the Swift skills disagree.

`app-release-preparer` gets its App Store Connect credential from a file the
operator owns: `ASC_CONFIG_PATH` (`~/.config/horch/asc/config.json`, with
one key entry and an absolute `private_key_path`) and `ASC_BYPASS_KEYCHAIN`.
Give it a key whose role cannot submit for review or change prices; that,
not its deny list, is the release safety. It never uploads: it writes the
exact upload command, and a human runs it. It ends every other App Store
Connect write at a `--dry-run` plan for the orchestrator, and it has no
fallback, because a fallback would drop the env, the sandbox and the deny
list.

`swift-developer` and `apple-platform-developer` set
`operator_skills: {dir: ~/.agents/skills, names: [swiftui-whats-new-27, test-modernizer]}`.
These are Apple's Xcode 27 skills, which cannot ship in this repo. Export
them on each Mac with Xcode 27 or later:

```sh
xcrun agent skills export --output-dir ~/.agents/skills
```

On a host without the export, `horch teammates --check` prints a `warning:`
line for each missing skill and still passes. The launch skips the skill,
and the worker's briefing says "Skipped: operator skill <name> is not
installed on this host". A skill that changes or disappears between
`horch spawn` and the worker's start fails the launch, because the worker
must run the skill digests that the ledger recorded.

## The comment-remover teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `comment-remover` | implementation | claude, opus, medium | none | Finish step comment-sweep only: deletes the comments a task added and commits in the author's work folder. |

It carries `comment-pruning`, written clean-room with `skill-intake` (see [docs/cleanroom/comment-pruning/](../docs/cleanroom/comment-pruning/)). It is not offered: horch spawns it for the finish step `comment-sweep` (see [docs/specs/comment-sweep.md](../docs/specs/comment-sweep.md)), and the orchestrator never picks it.

## The debugger teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `debugger` | implementation | claude, opus, high | `codex-sol` | 1 error with an unknown cause: reproduce it, find the cause, fix it and prove the fix. |

It carries `debug`, `tdd` and `code-standard`. A worker that meets an error outside its task queues it with `horch ledger debug`, and automatic spawning starts the debugger ([ADR 0279](../docs/adr/0279-a-worker-hands-an-error-to-a-debugger-through-the-ledger.md)). The orchestrator can pick it as well. It differs from `sonnet-bugfix`, which needs repro steps, and from `root-cause-auditor`, which looks for more places with the same flaw.

## The comment-purger teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `comment-purger` | implementation | claude, opus, high | `codex-sol` | A whole-repository comment purge: every comment sorted, deleted, and its knowledge kept in an issue or an ADR, plus a ratchet lint and a `/delete-comment` skill. |

Its persona holds the operator's brief word for word, so `horch spawn comment-purger` with no further task runs that brief on the project the fleet is in. A task may narrow the scope to named paths. It works in any repository: it uses a comment lint, a skill and an ADR folder where they exist, and builds them where they do not. In this repository they exist (`scripts/comments/comment_lint.py`, `.claude/skills/delete-comment/`, [ADR 0004](../docs/adr/0004-no-comments-in-code.md)). It differs from `comment-remover`, which sweeps only the lines of 1 task's diff and is never offered.

## The evidence-researcher teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `evidence-researcher` | research | claude, sonnet, medium | `codex-sol` | Gathers evidence for a research question from papers and the web; every claim has a source and a confidence. |

It carries `evidence-investigation`, `literature-survey`, `long-text-digest`, `plain-explanation`, `research-ground-rules` and `source-matrix`, written clean-room with `skill-intake` (see [docs/cleanroom/evidence-investigation/](../docs/cleanroom/evidence-investigation/)). It loads `research-ground-rules` at launch, and can load `scholarly-search`, `paper-reading`, `document-reading`, `model-hub-lookup` and `web-evidence-search`. It writes the plan and the evidence files of `wf-research`. It is offered in every project.

## The citation-verifier teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `citation-verifier` | research | claude, sonnet, medium | `codex-sol` | Verifies each claim and citation of a research draft against its source, and a paper against its code. |

It carries `claim-source-check` and `paper-code-check`, written clean-room with `skill-intake` (see [docs/cleanroom/claim-source-check/](../docs/cleanroom/claim-source-check/)). It loads `research-ground-rules` at launch, and can load `scholarly-search`, `paper-reading`, `document-reading`, `model-hub-lookup` and `web-evidence-search`. In `wf-research` it checks the draft, and it writes the final report and the provenance record. It is offered in every project.

## The research-writer teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `research-writer` | research | claude, sonnet, medium | `codex-sol` | Writes research reports and paper drafts from verified evidence files. Adds no claim without a source. |

It carries `document-preview`, `research-manuscript`, `research-records` and `session-lookup`, written clean-room with `skill-intake` (see [docs/cleanroom/document-preview/](../docs/cleanroom/document-preview/)). It loads `research-ground-rules` at launch. In `wf-research` it writes the draft and the fixes. It is offered in every project.

## The research-reviewer teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `research-reviewer` | research | claude, sonnet, medium | `codex-sol` | Peer review of a paper or research report: severity-ranked findings on method, evidence and claims. Never edits. |

It carries `research-critique`, written clean-room with `skill-intake` (see [docs/cleanroom/research-critique/](../docs/cleanroom/research-critique/)). It loads `research-ground-rules` at launch, and can load `scholarly-search`, `paper-reading`, `document-reading`, `model-hub-lookup` and `web-evidence-search`. In `wf-research` it does the peer review. It can also load `research-quality-evals` (see [docs/cleanroom/research-quality-evals/](../docs/cleanroom/research-quality-evals/)) to measure the citations of a research agent. It is offered in every project.

## The experiment-runner teammate

| teammate | phase | agent, model, effort | fallback | use for |
|---|---|---|---|---|
| `experiment-runner` | implementation | claude, sonnet, medium | `codex-sol` | Reproduces paper results, runs isolated experiment loops, inspects Hugging Face datasets and models on the hub. |

It carries `experiment-reproduction`, `isolated-experiment-runs`, `metric-search-loop` and `training-recipe-finder`, written clean-room with `skill-intake` (see [docs/cleanroom/experiment-reproduction/](../docs/cleanroom/experiment-reproduction/)). It loads `research-ground-rules` at launch, and can load `scholarly-search`, `paper-reading`, `document-reading`, `model-hub-lookup` and `web-evidence-search`. In `wf-research` it runs the 2 optional experiment phases. It is offered in every project.

## The effort-matrix personas

Eight more Claude specialists split the work by model tier and effort level
rather than by discipline. Sonnet does fast, cheap execution. Opus brings
more baseline reasoning and handles complex abstraction. The effort level sets
how deep each one checks.

| effort | Sonnet | Opus |
|---|---|---|
| low | `sonnet-sketch`: drafts, brainstorms, boilerplate, one-file edits, scoping | `opus-architect`: architecture critique, API and schema design, multi-service bug triage |
| medium | `sonnet-feature`: endpoints, UI components, CRUD, test updates to a clear spec | `opus-domain`: intricate algorithms, domain rules, brownfield cross-cutting features |
| high | `sonnet-bugfix`: localized bugs with repro steps, edge-case validation, module refactors | `opus-hardening`: races, leaks, concurrency, adversarial security review, fuzz harnesses |
| max | `sonnet-sweep`: one refactor over many files, e2e boilerplate from a schema | `opus-verify`: Lean 4, hardware synthesis, compiler passes, sandboxed pentest |

Each persona states its boundary ("stop and report when...") in its body, and
the short form of that boundary in `brief_description`, so both the worker and
the orchestrator see it. The two `max` seats, `sonnet-sweep` and `opus-verify`,
have a `first_instruction` that makes the worker ask and wait on an
underspecified task. At max effort a wrong premise costs the most tokens.
Like the other Claude seats, each has a Codex `fallbacks:` entry for when the
Claude pool cannot serve a spawn: `codex-sol` for the Opus four, `codex-terra`
for the Sonnet four (`horch route <name>` shows the decision).

Token efficiency: for deep reasoning, `opus-hardening` (Opus at high) often
matches or beats Sonnet at max on fewer tokens. `sonnet-sweep` exists for
repetitive volume, not for depth. `opus-architect` is the fast, low-effort
counterpart of `staff-engineer` (deep plans, high) and `architect-reviewer`
(reviews a change, high).

## The generics

`sonnet`, `opus`, `codex-sol`, `codex-network`, `codex-terra`, `codex-luna`, `opencode-ultra`,
`opencode-pickle`, `opencode-lightning`, `pi` and `prime` are the fallbacks:
what the orchestrator spawns when no specialist's `brief_description` matches
the work. They are named after the tier or the harness on purpose, so
`horch spawn opus`, the ledger's `tier` field, and the roster in the
orchestrator briefing all keep meaning the same thing. There is no `fable` and
no `astra` generic: those tiers belong to the orchestrator.

Every Codex write pane reaches the network and has live web search: the
`fleet_write` permissions profile turns the network on, and the launch passes
`--search`. Its writes stay inside the folder it starts in (see the README's
Codex section). `codex-network` predates this and is now the same as
`codex-sol` apart from its name and brief. Claude workers need no switch: no
Claude sandbox is configured, so their Bash and WebFetch already reach the
network.

They are not one ladder but three, and the orchestrator is choosing on cost and
confidentiality as much as on capability:

| | pays with | send it |
|---|---|---|
| `sonnet` `opus` `codex-*` `prime` | money | anything the project already trusts these providers with |
| `opencode-*` | **your prompts** | public and open-source work only |
| `antigravity` `spec-writer` `ticket-writer` | the operator's Google plan; data use follows their agy Enable Telemetry setting, which horch cannot read and trusts | anything the project already trusts Google with |
| `pi` | your configured pi provider (local hardware or remote API) | local models for work that must stay on this computer; remote models follow your provider's pricing and terms |

## Effort: set by role, stated in every file

Each teammate's `effort:` follows its role, not its model
([ImCesar/cezaar#40](https://github.com/ImCesar/cezaar/issues/40)).

| role | teammates | effort |
|---|---|---|
| orchestrator | `orchestrator`, `orchestrator-codex` | medium |
| reviewers and planners | `architect-reviewer`, `root-cause-auditor`, `comment-purger`, `qa-engineer`, `codex-reviewer`, `staff-engineer`, `product-lead` | high |
| fixer of unknown causes | `debugger` | high |
| builders and research | `backend-developer`, `frontend-developer`, `designer`, `researcher`, `sonnet`, `opus`, `codex-sol`, `codex-network`, `prime`, `spec-writer`, `ticket-writer`, `technical-writer` | medium |
| runners | `codex-terra`, `codex-luna`, `pi` | low |
| effort-matrix personas | `sonnet-*`, `opus-*` (effort is the role; see above) | low to max |
| no effort setting | `opencode-*` (their free models define no variants) | - |

Rules `horch teammates --check` enforces:
- the level must be one this agent's CLI takes;
- an offered codex teammate must state one;
- a `claude-haiku-4-*` id and the free opencode models must not have one.

Change a level with the `tune-fleet` skill (`.claude/skills/tune-fleet/`),
which works from `horch cost` numbers, and write the reason next to the line.

## Free tiers and `trains_on_input`

The `opencode-*` teammates run on OpenCode's free models. Free means the
provider trains on what it is sent, so every one of them sets
`trains_on_input: true`. That appends the shared block from
`_base/fleet-worker.md` to the worker's briefing: treat the pane as public,
work only with public or open-source code, and report `BLOCKED` rather than
read anything proprietary into it.

Set the flag on any teammate whose provider trains on input, and say so in
`brief_description` too - the flag reaches the worker, the description reaches
the orchestrator deciding who gets the task, and the decision needs both ends.
Leave it off for paid, local and self-hosted models: a warning that appears
everywhere stops being read anywhere.

### A slow opencode start

A fresh opencode pane can take minutes before it starts work. On 2026-10-16
opencode 1.19.3 showed the task in its input box at once, but created its
session and sent the task only after 1 to 5 minutes. The task is already in
the input box: horch passes it with `--prompt`. Do not type the task again. A
late `--prompt` and a typed task run the task twice. Before you decide that
the pane is idle, wait for its first tool call, or look for `created id=` in
`~/.local/share/opencode/log/opencode.log`. A later check could not make the
stall happen again, so no setting is known to remove it. Every stall came in
the first 30 minutes after an opencode update, which fits the macOS scan of a
new executable or library; that is not proven
(`ai_docs/reports/always-latest-clis/opencode-startup.md`).

## Harness defaults

`_base/harness-defaults.md` holds the launch defaults of each harness: `env`
values, Codex `args`, Claude `settings`, OpenCode `config` and Prime
`agent_settings`. Most of them switch off model calls that the worker did not
ask for (each switch checked on the installed CLI on 2026-10-06). The roster
gives every teammate the entries whose `base` matches its own; the launch
uses the entries of the harness the teammate runs on.

For each key, the first value of this list wins:

1. The operator's own config (Claude settings files, Codex `config.toml`, the operator's env), unless the entry has `force`.
2. The teammate's own value (`env:`, `args:`, `settings:`, `OPENCODE_CONFIG_CONTENT`).
3. horch's fixed switches (plugins, skills, Remote Control, sandbox).
4. The harness default; a later entry wins over an earlier one.

| harness | switch | what it stops |
|---|---|---|
| claude | `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION: "false"` | a fork of the conversation after each turn |
| claude | `DISABLE_AUTOUPDATER: "1"` | a mid-fleet update. `horch fleet` updates every agent CLI before the first pane starts (`horch update`) |
| claude | `includeCoAuthoredBy: false`, `attribution` all off (`settings`, `force`) | commit and PR attribution |
| codex | `-c tui.auto_recap=false` | a hidden recap thread when the pane loses focus |
| codex (fleet workers) | `-c notify=[]` (`force`) | the operator's `notify` command after every worker turn |
| opencode | `{"agent":{"title":{"disable":true}}}` (`config`) | a title call to the operator's paid `small_model` |
| opencode | `OPENCODE_DISABLE_EXTERNAL_SKILLS: "1"` | the operator's personal skills going to a provider that trains on input |
| prime | `RLM_MAX_DEPTH: "1"` | recursive child sessions |

The reasons and versions are in the body of `_base/harness-defaults.md`.
A teammate file does not repeat these lines: `--check` fails a line that
only repeats a default.

To turn a switch off for 1 teammate, set the opposite value in its file
(`CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION: "true"`, `-c tui.auto_recap=true`).
To change it for all teammates, edit `_base/harness-defaults.md`, or overlay
it in `~/.config/horch/teammates/_base/harness-defaults.md`. A file in
another folder sets each entry only to an empty value or to the value that
horch ships ([ADR 0273](../docs/adr/0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md)). The launch
oracles in `crates/horch-core/tests/oracles/launch/` freeze the Codex args
and the OpenCode config: bless them after the change.

Not switched off:
- `CLAUDE_CODE_DISABLE_TERMINAL_TITLE` stops the Claude session-title call,
  but it also stops the terminal title. herdr reads that title to see if a
  Claude pane is working or idle. Do not set it.
- Prime auto-refine has no env var or flag. The `agent_settings` entry
  holds `autoRefine.enabled: false` for the fleet-owned Prime agent dir,
  which is not built yet.
- The Codex automatic thread title had no switch in 0.154.0 (checked
  2026-09-18, not re-checked on 0.160.0).

## Compaction amounts per teammate

Every teammate file states where horch asks it to hand off and compact, so
the operator can read and tune the number in 1 place:

- `compact_at` is horch's watch base, in tokens. horch watches
  `threshold = min(compact_at, floor(0.8 x native trigger))`; with an unknown
  native trigger the threshold is `compact_at`. `horch context`, `horch
  compact` and the `horch note` warning use it. `--check` refuses a value
  outside 50000 to 1000000. There is no env variable for it: a pane does not
  inherit the spawner's env.
- `compact_window` is the harness's own auto-compact setting (Claude
  `CLAUDE_CODE_AUTO_COMPACT_WINDOW`, Codex `model_auto_compact_token_limit`,
  Prime `contextWindow`). A file sets it where a fleet window of
  `_base/context-windows.md` applies, with the same value. Where the launch
  uses the harness default (opencode, pi, `codex-luna`, `orchestrator-codex`),
  the file sets only `compact_at`: a new window would change the launch.

The native window, first match wins:

1. The operator's own harness setting (then horch applies nothing).
2. The teammate's `compact_window`.
3. `windows` of `_base/context-windows.md` (`<harness>/<teammate>`, then
   `<harness>/<model>`): the fallback for overlays and substitutions.
4. The harness default.

The values in the files are the thresholds of 2026-10-07 on the operator's
machine: 300000 for Claude (the operator's 500000 window), 160000 for Codex
`gpt-6.2-sol`, 120000 for `gpt-6.1-terra`, and the computed value for pi,
Prime and opencode. `horch context --windows` shows each teammate's
`compact_at` and its source (`teammate` or `fleet base`) beside the
threshold.

`horch teammates --check` fails:

- a built-in teammate on a watched harness without `compact_at`. An
  overlay file without it gets a warning, and the fleet base 300000
  applies;
- a window that leaves less than 20000 tokens (the headroom floor) between
  the threshold and the native trigger.

`antigravity` sets no `compact_at`: horch has no compact command for it and
does not read its context (`horch context` shows `not-read`).

To change a value, edit the teammate file. An operator overlay in
`~/.config/horch/teammates/<name>.md` replaces the whole entry, so copy the
whole file and keep both lines.

`horch context` counts the compactions of each session in 2 groups: native
(the harness compacted by itself) and horch (a `compacted` ledger event is at
most 15 minutes after the marker).

## Configuring `pi`

`teammates/pi.md` sets no fixed model. Your pi configuration under `~/.pi/agent/`
(or `$PI_CODING_AGENT_DIR`) is the only place for providers, endpoints, models,
and credentials. horch never writes providers or reads API keys.

### Local server

Add a provider whose `baseUrl` points at this computer (`localhost`, `127.0.0.1`,
or `[::1]`) in `~/.pi/agent/models.json`:

```json
{
  "providers": {
    "<local-provider>": {
      "baseUrl": "http://127.0.0.1:<port>/v1",
      "api": "openai-completions",
      "apiKey": "local",
      "models": [
        {
          "id": "<model-id>",
          "contextWindow": 131072,
          "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 }
        }
      ]
    }
  }
}
```

The Qwen3.8 long-context benchmark scored `low` above `xhigh`. Pi's bundled
worker uses `effort: low`. On Qwen3.8, `--thinking off` needs a
`thinkingLevelMap` in the model entry to turn thinking off. If the
OpenAI-compatible Ollama endpoint hangs on a `qwen3.8:27b` tool call, use
Ollama's native endpoint or select `qwen3.6:27b` in your Pi configuration.

### Remote provider

Add a remote endpoint in `~/.pi/agent/models.json` (or authenticate a built-in
provider with `pi` `/login`), referencing any key through an environment
variable so the variable reaches the pane:

```json
{
  "providers": {
    "<remote-provider>": {
      "baseUrl": "https://<provider-host>/v1",
      "api": "openai-completions",
      "apiKey": "$<PROVIDER_API_KEY>",
      "models": [
        {
          "id": "<model-id>",
          "contextWindow": 200000,
          "cost": { "input": 3.0, "output": 15.0, "cacheRead": 0.3, "cacheWrite": 3.75 }
        }
      ]
    }
  }
}
```

`pi --list-models` lists every model pi can run. horch measures `local` vs
`remote` from the provider's `baseUrl` and reads `contextWindow` and
`compaction.reserveTokens` from pi's config. No automatic routing, fallback, or
substitution moves work from the local pool to a remote or unknown pi model.
Limit: horch does not know which work is private unless it runs in the local
pool; a remote model named with `--model` or in a workflow step runs as your
explicit choice.

### Choosing the default model

horch picks the model for `pi` in this order:

1. `--model <provider>/<model>` on `horch spawn`.
2. The model set on the workflow step (`Runs on`).
3. The `model:` field in an operator overlay at `~/.config/horch/teammates/pi.md`.
4. pi's own default (`defaultProvider` and `defaultModel` in `~/.pi/agent/settings.json`, or the first model in `pi --list-models`).

## The two orchestrators

`orchestrator.md` (Claude Code) and `orchestrator-codex.md` (Codex) back the
four fleet flavors: `horch fleet opus` (the default) and `fable` launch the
first, `astra` and `sol` the second. The flavor passes the model as the pane's
`--model`, which wins over the file's own `model:`; the file's value is only
the fallback. They share one briefing — `_base/fleet-orchestrator.md` — and
each file is only the paragraph about writing for the workers below it. Change
how orchestration works in the base; change how one agent's orchestrator talks
in its file.

Both also carry the `orchestrate` skill. That is the fleet playbook — how to
decompose work, the plan-file template, how to choose a teammate, how to verify
a `DONE:`, how to wrap up. It is attached **by name, not by phase**: adding it
to the `plan` catalog in `crates/horch-core/src/skills.rs` would hand it to
`staff-engineer` and to anything else spawned with `--phase plan`, none of
which directs a fleet. A skill that arrives where it does not apply is context
spent to no effect, and an instruction a worker may act on. `orchestrate` is
own text; it was reconciled from the retired external `herdr-orchestrator`
and `herdr-worker` skills against the real CLI, and every command in it is one
`horch --help` prints.

Both also name `make-videos`, by name for the same reason. It turns a game's
git history into a devblog video series: the episode plan, the scripts under
`devblog/`, 2 operator approvals, then 1 run of the video pipeline per cut. It
also adds episodes to a series that exists, or changes them. Only an
orchestrator talks to the operator, so no worker carries it.

The Codex one also needs `_base/codex-orchestrator-execpolicy.md`. Codex refuses
any command outside its sandbox that its rules file does not name, and the
worker rules allow `note` and `done` — nothing an orchestrator runs. Without the
orchestrator rules that pane comes up able to think and unable to spawn.
`horch teammates --check` fails a rule that no briefing asks for, so the
allowlist cannot quietly outgrow what the prompt actually uses.

Each set reaches only the pane that needs it: horch builds a private
`CODEX_HOME` per launch rather than appending to the operator's shared
`~/.codex/rules/default.rules`. See "Starting codex panes clean" in the root
README.

## Adding a specialist

Copy `_template.md`, rename it, drop `generic:`, and write a
`brief_description` that answers "when would I reach for this?" — the
orchestrator is choosing from that line alone.

## Skill links

`skill_links` is an optional front matter map from a skill id to `class` (`gating` or `informational`), a non-empty `when` list, an optional `note`, and `body_source` (`persona_body` or a base name such as `fleet-worker`) for a skill that only the prose names. It changes no launch. `skills`, `phase`, `available_skills` and `skills_when` still pick the skills, and `skills_when` is unchanged. The skill graph reads `skill_links` to show when each link is used.

- `horch teammates --check` fails on a key that is not a catalog skill, an empty `when`, and a skill that front matter does not activate and has no `body_source`.
- It also fails when a bundled skill has no link from any built-in teammate. `audio-review` is offered by `sound-engineer`, and `complexity-sweep` by `sonnet-sweep`. A skill with only weak links (`available_skills` or `body_source`) passes and is listed in `horch skills graph gaps`.
- `horch skills graph check --teammate <name>` checks 1 teammate. [docs/recipes/add-skill-graph.md](../docs/recipes/add-skill-graph.md) has the steps.

## Hooks

`hooks` is an optional front matter map from an event to a list of hooks. It is valid in a teammate and in a base. `_template.md` describes each event and field.

- The levels merge in the order base, teammate, workflow, phase. A later entry with the same event and id replaces the whole earlier entry. `skip` removes it.
- `run` is valid only in a file under `~/.config/horch/teammates`. A file from another folder, such as `HORCH_TEAMMATES_DIR`, can only name `use`. horch does not load a file that breaks this rule, and the warning names its path.
- `horch teammates --check` fails on:
  - a `run` hook, also from the base, on a teammate with `sandbox` or `horch_access: report`
  - a line that repeats the base
  - a `skip` of a hook that the base does not have in the same event
  - a `run` hook with `on_fail: block` on `pre_tool` or `turn_end` when the harness has no native hooks (opencode, prime)
