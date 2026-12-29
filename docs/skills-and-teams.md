# Skills, domain teams and the roster fields

This page tells you how skills reach a worker, how a domain team is offered
only where the project needs it, and which commands show you the result. Read
it before you add a skill or a teammate.

For the files to change, use the recipes: [add-skill.md](recipes/add-skill.md)
and [add-teammate.md](recipes/add-teammate.md).

## Six ways a worker gets a skill

A teammate file has 6 fields that attach skills. Each has a different cost in
the worker's briefing.

| field | what the worker gets | briefing cost |
|---|---|---|
| `phase` | the bundled skills of that phase | names only |
| `skills` | named skills, expected | name and description |
| `skills_when` | named skills per file pattern (`{"*.csproj": [godot-csharp-godot]}`); in a project with a matching file they join `skills` | name and description, only in a matching project |
| `available_skills` | named skills, offered | name only, under "Also available" |
| `operator_skills` | skills from a directory on the operator's machine, expected | name and description |
| `plugin_skills` | named skills of a Claude plugin, expected (claude only); the pane loads a filtered copy of the plugin with only those skills | name and description |

Precedence when a name is in more than 1 place: `skills` (with the
`skills_when` skills that the project matched) and `operator_skills` first,
then `phase`, then `available_skills`. A `skills_when` skill that joins
`skills` leaves `available_skills` (`with_project_skills` in
`crates/horch-core/src/roster/offer.rs`). The patterns match file names the
same way as `offer_when`. With no project facts (`horch teammates`, the
goldens) `skills_when` adds nothing.

`available_skills` saves briefing text. It does not save the harness's own
skill-list cost: the harness lists the description of every skill that the
launch materializes. Keep the list short (the Unreal teammates expect at most 3).

Show what is configured:

```bash
horch teammates --matrix          # skills, available skills, offer gate, price
horch teammates --matrix --json   # the same, with offer_when and requires
horch skills                      # the bundled catalog and its context cost
horch skills show ue-build-verify # 1 skill: digest, copied files, verbatim flag
horch skills read godot-save-load # 1 skill's SKILL.md; add a file, or --files
```

A worker's bundle holds only its teammate's skills, but the skill texts name
other skills. The launch briefing counts those names and gives the 3 most
named. `horch skills read <id> [<file>]` prints a file of any bundled or
installed skill to stdout, so a worker reads a named skill only when its step
needs it. The command writes nothing. Codex workers may run it without an
approval prompt.

## Bundled skills: the 6 kinds

`skills/` holds 6 kinds of bundle, the same kinds as
[skills/README.md](../skills/README.md). `skills/copied.json` has 1 entry for
each skill that holds a copied file: `{"name", "copied_files", "verbatim"}`
and, when needed, `"budget_exempt": "<reason>"`. A skill with no entry is own
text. An own-text skill has an entry only for a `budget_exempt` reason.

The size budget is `SKILL.md` at most 12 KB and the directory at most 160 KB.
Only a verbatim skill is exempt by its kind. A skill of any other kind that is
over the budget states why in `budget_exempt`.

| kind | what it is | `verbatim` | size budget |
|---|---|---|---|
| verbatim | an unchanged copy of a skill directory, without dotfiles; `copied_files` lists every file | `true` | exempt |
| renamed | a copy with the `godot-` prefix on the name and on every cross-reference | no | applies; over it needs `budget_exempt` |
| adapted | a curated copy with a set of edits and the fleet rules (no subagents, no approval gate, no machine paths) | no | applies; over it needs `budget_exempt` |
| combined | a copied base skill plus references written here | no | applies; over it needs `budget_exempt` |
| combined and rewritten | files from several skills merged and rewritten into 1 skill | no | applies |
| own text | written here; no entry in `copied.json` | no | applies; over it needs `budget_exempt` |

Rules that the tests enforce (`crates/horch-core/tests/skills_catalog.rs`):

- Every `copied.json` entry names a bundled skill, and every listed copied file
  exists in the skill directory.
- A skill with copied files has a row with its kind in `skills/README.md`, and
  a row with a kind other than own text has an entry with copied files. No test
  can see that a file with neither came from elsewhere.
- A `verbatim: true` skill has no file outside `copied_files`.
- A skill over the size budget is verbatim or has a `budget_exempt` reason.
  A `budget_exempt` reason on a skill within the budget fails, and so does
  an empty reason or a reason on a verbatim skill.
- A skill directory holds only `.md` and `.txt` files. A skill that ships
  another file has a list of its own,
  `crates/horch-core/tests/skills_catalog/not_text_only/<id>.txt`: 1 path per
  line, or `*` for every file. A line that covers no file fails.
  No skill holds a licence or notice file, except the 1 path in
  `ALLOWED_LICENCE_FILES`: `ddd-orchestrate/scripts/vendor/elkjs/LICENSE`
  ([ADR 0260](adr/0260-named-bundle-exemptions-ship-the-ddd-tooling-without-weakening-skill-guardrails.md)).
- The build skips every file and directory whose name starts with `.`.

The Godot checks in the gate (`scripts/godot/*_check.py --strict-own
skills/copied.json`) report a problem in a copied file and fail on a problem
in any other file.

### Refresh a copied skill

1. Copy the new files into `skills/<id>/`, without dotfiles. For an adapted
   skill, re-apply its edits.
2. Update `copied_files` in `skills/copied.json` when the file list changes.
3. Run the targeted check, then the gate:

   ```bash
   cargo test -p horch-core --test all skills_catalog::
   horch skills show <id>     # prints the new digest
   ```

The full rules are in [skills/README.md](../skills/README.md#copied-files).

The `model:` field names the model a teammate uses. A Codex teammate may use
the family alias `sol`, `astra`, `terra` or `luna`; horch resolves it to the
newest numerically versioned model whose Codex catalog visibility is `list`.
A full slug such as `gpt-6.1-sol` remains pinned and is used unchanged.

## Offering a domain team only where it fits

A fleet orchestrator reads the roster in its briefing. A domain team (Unreal,
Swift) would add noise to a project that has no use for it. Two fields control
this.

`offer_when` is a list of file-name globs. Any 1 match makes the teammate
visible to the orchestrator.

```yaml
offer_when: ["*.uproject"]
offer_when: ["*.xcodeproj", "*.xcworkspace", "Package.swift"]
```

- A glob supports `*` and `?`, is case-sensitive, and matches an entry name
  (a file or a directory). A glob with `/` never matches, so `--check`
  refuses it, and it refuses an empty glob.
- The project is read at the top level and 1 level down. Dot-directories
  (`.git`, `.worktrees`) are not read.
- Only the 2 fleet orchestrator panes and `horch doctor` apply the filter.
  `horch spawn <name>`, `horch teammates` and the worker briefings do not.
  So `horch spawn ue-qa-engineer` works in any project.

`requires:` names tools on the operator's machine: `xcode`, `docker`,
`blender`, `godot`, `rust`, `git-lfs` or `node`. `horch doctor` checks a tool only when the project is
offered a teammate that names it (see the doctor table below). It is an enum:
a typo fails when the roster loads. Every `ue-*` teammate except
`ue-code-reviewer` and the `blender-artist` name `git-lfs`, because their rules
tell them to run `git lfs lock` or `git lfs pull`.

## Operator skills (skills that cannot ship here)

Apple's Xcode 27 skills are an example. Export them on your machine:

```bash
xcrun agent skills export --output-dir ~/.agents/skills   # Xcode 27 or later
```

`swift-developer` and `apple-platform-developer` already name 2 of them. For
another teammate, name them in a local copy of its file:

```yaml
operator_skills:
  dir: ~/.agents/skills
  names: [swiftui-whats-new-27]
```

- The launch copies each `<dir>/<name>/` into the skill bundle and checks
  the copy's tree digest. The version is `operator+<digest12>`.
- On Claude the skill appears as `horch:<name>`, like a bundled skill.
- A host that lacks the skill is normal, because each host exports its own
  copy. When `dir` or `<dir>/<name>/` does not exist, `horch teammates --check`
  prints a `warning:` line and passes. The launch skips the skill, and the
  briefing says "Skipped: operator skill <name> is not installed on this
  host", so the worker tells the orchestrator.
- `horch teammates --check` fails on a name that is named twice, a name that a
  bundled skill already has, a `dir` that exists but cannot be read, an
  invalid or unreadable `SKILL.md`, and a subagent skill (`device-interaction`,
  or a `SKILL.md` with "SUBAGENT skill" or "Agent tool"). The name rules apply
  on every host. There is no `operator:` prefix: rename 1 of the 2 skills.
- The ledger record that `horch spawn` writes lists the operator skills that
  the launch copied.

## What `horch doctor` checks

`horch doctor` needs a herdr server for its first check. It prints a warning
for each of the others and still exits 0.

| check | fails when |
|---|---|
| herdr installed and reachable | `herdr` is not on `PATH`, or `herdr workspace list` fails (exit 1) |
| roster | `horch teammates --check` has problems; doctor counts the teammates and the ones offered in this project |
| `requires: [xcode]` | an offered teammate needs `xcode`, and `xcodebuild -checkFirstLaunchStatus` fails or `xcodebuild` is missing |
| `requires: [blender]` | an offered teammate needs `blender`, and no Blender runs: doctor runs `BLENDER_PATH` when it is set, else `blender` on `PATH`, with `--version`. It also warns below Blender 5.1, the oldest that the live MCP tools run on |
| `requires: [godot]` | an offered teammate needs `godot`, and no Godot 4.3 or later runs: doctor runs `GODOT_PATH` when it is set, else `godot` on `PATH`, else (macOS) `/Applications/Godot.app/Contents/MacOS/Godot`, with `--version` |
| `requires: [git-lfs]` | an offered teammate needs `git-lfs`, and `git lfs version` fails with the fleet's git (`HORCH_GIT_BIN` as given, else `git` on `PATH`). In a project with a top-level `*.uproject`, doctor also warns when `.gitattributes` has no `filter=lfs` rule for `*.uasset` |
| `requires: [node]` | an offered teammate needs `node`, and `node` is not on `PATH` or `node --version` is below 18 |
| `requires: [rust]` | an offered teammate needs `rust`, and `cargo`, `rustc` or `cargo clippy` is missing or fails `--version` |
| `requires: [docker]` | an offered teammate needs `docker`, and `docker` is not on `PATH` or `docker version` cannot reach the daemon |
| harness | a harness binary is found but `--version` fails; the quota probe marks it broken and routing skips its teammates |
| effort overrides | `CLAUDE_CODE_EFFORT_LEVEL`, `maxEffortLevel` in `~/.claude/settings.json`, or `model_reasoning_effort` in `~/.codex/config.toml` overrides every teammate's effort |

Run it from the project directory, so the offer filter reads that project.

## The domain teams

Each team is a set of `teammates/*.md` files plus the skills they carry. The
tables of members, models and fallbacks are in
[teammates/README.md](../teammates/README.md). This section says how to use
each team.

| team | offered when the project has | skills | rules every member follows |
|---|---|---|---|
| Unreal Engine (11 `ue-*`) | `*.uproject` | 31 copied `ue-*` skills, plus 2 house skills, `ue-build-verify` and `ue-editor-scripting` | read `.agents/ue-project-context.md` first; never write asset bytes; check the engine headers; 1 build at a time; a `DONE:` that names target, configuration and filter; the Git LFS lock rules |
| Godot (20 `godot-*`) | `project.godot` | 84 `godot-*` skills: renamed copied skills, combined skills with own-text references, and own skills such as `godot-build-verify` and `godot-scene-files`; `godot-library`, a reference library of advanced techniques whose shelves each seat names at the top of its briefing; a `*.csproj` adds the 2 C# skills to each builder | read `.agents/godot-project-context.md` first; never touch `.godot/` or `.import`, commit `.uid` sidecars; check APIs with `godot --doctool`; headless only, 1 import at a time; a `DONE:` that names the Godot version, the parse check and the tests; addon skills only at the pinned addon version |
| Rust (3 `rust-*`) | `Cargo.toml` | 7 own-text `rust-*` skills: `rust-unsafe-review`, `rust-async`, `rust-cargo-workspace`, `rust-perf`, `rust-fuzz`, `rust-testing`, `rust-error-handling` | run `cargo check`, `cargo clippy` and `cargo test` and name the results in `DONE:`; a `// SAFETY:` comment on every `unsafe` block; `rust-reviewer` never edits |
| Swift and Apple (7) | `*.xcodeproj`, `*.xcworkspace` or `Package.swift` | 28 Swift and Apple skills | check the toolchain first; the builders carry `mobilebuildmcp` |
| Design (6 new, 2 changed) | no gate: always offered | 8 design skills | brand inputs override the palettes and font pairings in the skills |
| Blender (`blender-artist`) | `*.blend` or `*.uproject` | `blender-ue-pipeline`, `blender-modeling`, `blender-rigging`, `blender-baking` | Blender Lab MCP server; hands FBX exports to the Unreal team |
| Blender (`blender-cinematographer`) | `*.blend`, `timeline.json` or a `video` folder | 5 copied `blender-*` skills for staging, animation, light and rendering, plus `video-plates` | no MCP server; headless shot scripts; renders frames, encodes once, hands a plate with a sidecar to the video team |
| Blender (`blender-builder`, `blender-qa`, `blender-3d-printer`) | `*.blend`; the printer also `*.stl`, `*.3mf` or `*.obj` | the 28 copied EL4CTEO `blender-*` skills and the own-text `blender-3d-print` | ahujasid MCP server, pinned, telemetry off, network asset tools denied; headless by default; QA reports and fixes nothing |
| DDD (11 `ddd-*`) | `ddd` | 10 step skills: 9 adapted `ddd-*` step skills and the own-text `ddd-balance`; the orchestrator loads `ddd-orchestrate` | run the `ddd` CLI through `horch skills path ddd-orchestrate`; pass `ddd validate --step <step>`; a context task writes only its own `contexts/<ctx>` files; open choices go to `decisions[]` |
| Video (10 `video-*`) | no gate: always offered | 16 own-text `video-*` skills: `video-produce`, `video-direction`, `video-storyboard`, `video-capture`, `video-audio`, `video-motion`, `video-character`, `video-motion-match`, `video-render`, `video-qa`, and 6 text-only craft and renderer skills: `video-motion-craft`, `video-motion-styles`, `video-art-motion`, `video-plates`, `video-manim`, `video-webgl` | work offline with local `ffmpeg`, Chrome and macOS `say`; `timeline.json` is the single source of truth; every wave passes a numeric gate; a fresh `video-critic` for each review round |

### Unreal Engine and Git LFS

- Target: UE 5.8 (hotfix 5.8.3 on 2026-10-04). The 31 copied skills target
  it, so they stay verbatim (30 verbatim, `ue-project-context` adapted).
- Version control is **Git LFS**, not Perforce. Binary assets are LFS files
  marked `lockable`. A worker locks an asset with `git lfs lock` only when the
  orchestrator assigned it. It reports a lock held by someone else as
  `BLOCKED:`. It never runs `git lfs unlock --force`. It never makes a
  read-only file writable with `chmod`.
- A new worktree needs `git lfs pull`. All worktrees of 1 clone share the
  objects in `.git/lfs`.
- A worker keeps its locks and lists them in `DONE:`. It unlocks only when the
  orchestrator says so, because `git lfs unlock` needs a clean status.
- The recommended `.gitattributes` and the lock rules are in
  `skills/ue-build-verify/references/git-lfs.md`.
- Every UE teammate runs on Claude. A Codex pane has no tested UE path, and
  native Windows refuses a Codex teammate that has skills. Only `ue-tech-lead`
  and `ue-code-reviewer` have a `codex-sol` fallback.
- Check the whole team: `horch teammates --check`. Watch the briefing size
  with `horch teammates --matrix`.

### Core specialists

The core specialists carry own-text and adapted skills for the part of their
work that the phase catalog does not cover. Each attaches by name and belongs
to no phase.

| teammate | skills it adds |
|---|---|
| `product-lead` | `product-requirements`: problem, scope lists, acceptance criteria, first slice |
| `staff-engineer` | `system-design`: forces, options, failure modes, rollout order; names `api-contracts` and `data-migrations`. `codebase-design`: module depth, interfaces, seams, design-it-twice; names `improve-codebase-architecture` |
| `architect-reviewer` | `architecture-review`: boundaries, contracts, coupling, reversibility, ranked by consequence. `codebase-design`: module depth, interfaces, seams |
| `backend-developer` | `api-contracts` (validation, error model, idempotency, evolution) and `data-migrations` (expand/contract, online DDL, backfills); names `codebase-design` |
| `database-dojo` | `schema-design-relational`, `schema-design-nosql` and `schema-design-graph` (own text): fit check, requirements interview, options with benefit and cost, a data model record that can extend and contract; names `data-migrations`, `system-design` and `api-contracts`. The plan, research and Godot and UE lead seats name the 3 under `available_skills` |
| `opus-architect` | `codebase-design`; `improve-codebase-architecture`: deepening candidates in an HTML report under `ai_docs/reports/` (it has Write and no Edit, so it writes the report and edits no code) |
| `fable-creative`, `astra-creative`, `opus-creative` | `creative-council`: diverge (1 design per seat, alone, under `ai_docs/designs/<slug>/`) or combine (`combined.md`, each part with its source letters) |
| `game-design-juicer` | `game-juice`: audits each core action (input, hit-stop, deformation, direction, sound), balances by tier and frequency, writes a ranked idea report under `ai_docs/juice/` |
| `game-design-incremental-specialist` | `incremental-game-design`: designs the math of an incremental or idle game from an idea (interview, system catalog, solver, proof sheet, simulation of several player types, pacing workbook) or reads it out of a Godot project and proposes the smallest change; the verdict is "ready", "ready (simulated)" or "not ready" with the fix; on request it installs a tuning bench (a panel with controls and meters that a simulation of the real game code fills) in a Godot game; names `game-juice`, `godot-economy-system` and `godot-gameplay-loops`; a Godot project adds `godot-balance-model-data`, `godot-upgrade-tree-design` and `godot-bot-balance-loop` |
| `addictive-game-design-reviewer` | `addictive-game-design-review`: reads a built incremental or idle game (a game directory or its src folders), maps the loop, builds the timeline of a new player, runs 18 checks from research on reward and progression, and writes a ranked finding report under `ai_docs/game-review/` (rebalance, redo, add, remove, automate, reveal), each finding with a file, a line and a test; names `incremental-game-design` and `game-juice` |
| `root-cause-auditor` | `patch-around-audit`: finds sites where code was patched around a stale comment, test or core flaw; judges each (live invariant, stale comment, patched-around core, superseded intent); writes a report under `ai_docs/reviews/` with the decisions it needs first; fixes 1 site per commit when the task says so. Also `debug` and `tdd` for the fix |
| `debugger` | `debug`, `tdd` and `code-standard`: fixes 1 failure with an unknown cause: reproduces it, finds the cause, writes the failing test, then makes the smallest fix. A worker queues its task with `horch ledger debug "<title>" --evidence <file>` and continues its own task |
| `refactor-guru` | `change-impact-map`, `characterization-tests`, `seams-and-dependency-breaking` and `safe-swap` (own text): maps every use case and effect, pins the present behavior with tests, breaks the dependencies that block a test, then changes or replaces the code with every pin green; leaves an impact map, a coverage table and a debt list. Also `tdd` and `mutation-testing` |
| `frontend-developer`, `opus-domain`, `opus`, `codex-sol`, `codex-reviewer` | name `codebase-design` under `available_skills` |
| `qa-engineer`, `frontend-developer` | name `ui-prop-tester` under `available_skills`: seeded random walks over a web page (Chromium) or a terminal program (pseudo-terminal) with temporal properties checked after every step; each failure has a trace to read, replay and shrink. The skill's launcher finds or builds the `ui-prop-tester` binary (`crates/ui-prop-tester`) |
| `qa-engineer` | names `skill-comply` under `available_skills`: runs a sandboxed subject at 3 levels of prompt support, scores the steps of a skill, a rule file or an agent definition, and writes the next record in `eval-results/`. It compares 2 versions step by step, because the overall score cannot confirm a small gain |

### Blender and the Unreal team

`blender-artist` models, retopologizes, UV-unwraps, bakes, rigs and exports
assets for Unreal. It runs on Claude (opus, medium) and carries 4 skills:
`blender-ue-pipeline` (names, axes, export, hand-off), `blender-modeling`
(topology, UVs, texel density, LODs, collision), `blender-rigging` (skeleton,
weights, shape keys, actions) and `blender-baking` (normal, AO, base color and
ORM maps). The helper functions in the last 3 were run against the `bpy`
5.0.1 module.

- It drives Blender through the Blender Lab MCP server (v1.0.3), pinned by
  commit in `teammates/blender-artist.md`. The server has no telemetry, no
  network tools and no API key.
- Warning: `uvx blender-mcp` installs a different, community project. Use the
  pinned launch line in the teammate file.
- Headless tools (`*_for_cli`) need only a `blender` binary on `PATH`, or
  `BLENDER_PATH` set to it. Live tools need Blender 5.1 or later with the
  Blender Lab add-on open, and the operator must say so.
- Without `blender` on `PATH` or `BLENDER_PATH`, `horch doctor` warns first.
  Without it, the worker reports `BLOCKED:` on the first run.
- The add-on and the community add-on both default to port 9876. Run only 1.
- It writes 1 FBX per asset and a `<AssetName>.handoff.md` (scale, axes,
  bounds in centimetres, facing). `ue-technical-artist` and
  `ue-tools-engineer` import the files; they send Blender work to
  `blender-artist`.
- The Git LFS lock rules from the Unreal section apply to the exports.

### Blender for any target and for 3D printing

3 teammates sit beside `blender-artist` and do not replace it. Each runs on
Claude with no fallback, needs `blender` (`requires: [blender]`) and sets
`BLENDER_PATH: "{path_of:blender}"`.

| teammate | phase, model, effort | skills | named by name |
|---|---|---|---|
| `blender-builder` | implementation, opus, medium | `blender-core`, `blender-hardsurface-modeling`, `blender-retopology-uv`, `blender-pbr-materials`, `blender-texturing`, `blender-texture-baking`, `blender-export-pipelines`, `blender-workflow-recipes`, `blender-scene-setup` | the other 18 copied skills, not `blender-asset-qa` |
| `blender-qa` | validation, sonnet, high | `check`, `debug`, `blender-core`, `blender-asset-qa`, `blender-game-optimization`, `blender-scene-setup`, `blender-lighting-lookdev` | `blender-3d-print`, `blender-export-pipelines`, `blender-retopology-uv`, `blender-character-rigging`, `blender-animation` |
| `blender-3d-printer` | implementation, opus, medium | `blender-core`, `blender-3d-print`, `blender-hardsurface-modeling`, `blender-retopology-uv`, `blender-sculpting`, `blender-asset-qa` | `blender-geometry-nodes`, `blender-pipeline-automation` |

- The 28 `blender-*` skills are copied verbatim from EL4CTEO/blender-skills
  and target Blender 5.2. `blender-3d-print` is own text; its
  `print_check.py` and `print_fix.py` run headless.
- The MCP server is ahujasid `mcp-for-blender`, pinned to commit
  `992233bb` (v2.2.6) with Python 3.12, `mcp==1.30.0`, `httpx==0.28.1` and
  `--exclude-newer`. Its `env` sets `DISABLE_TELEMETRY=true`.
- `disallowed_tools` denies `mcp__blender__generate_3d`,
  `mcp__blender__search_assets` and `mcp__blender__import_asset`: they
  generate models with paid providers or download assets.
- Every tool of this server is live and needs the `ahujasid` add-on in a
  running Blender. The teammates work headless with
  `"$BLENDER_PATH" --background` and use the live tools only when the
  operator says so.
- The `ahujasid` add-on and the Blender Lab add-on both default to port 9876.
  Run only 1.
- `scripts/live/blender-mcp.sh` checks the pin, the telemetry gate and the
  denied tool names. Results: `docs/live-checks/blender-mcp.md`.

### Swift and Apple, MobileBuildMCP, App Store Connect

- The panes that build carry `mobilebuildmcp` (formerly XcodeBuildMCP),
  pinned at 2.7.1. Each teammate switches on the workflows it needs in the
  server's `env`. The Swift panes turn off its telemetry.
- A builder or QA pane reports `BLOCKED:` when the toolchain check fails
  (`xcodebuild -version`, `swift --version`, `xcrun simctl list devices
  available`). A reviewer reviews the source and says it had no build.
- `app-release-preparer` reads its App Store Connect credential from a file
  that the operator owns. The key setup is in the Apple section of the
  top-level [README](../README.md). Its Bash commands run in an OS sandbox
  that reaches only `api.appstoreconnect.apple.com`. It never uploads and
  never submits: it writes the exact upload command, and a human runs it.
  It ends every other App Store Connect write at a `--dry-run` plan for the
  orchestrator.
- `swift-developer` and `apple-platform-developer` set `operator_skills` for
  Apple's Xcode 27 skills (see "Operator skills"). A host without the export
  gets a warning, not a failure.

### The design team

`design-director` (research), `design-critic` (validation), and the builders
`landing-page-builder`, `design-system-engineer`, `motion-engineer` and
`visual-prototyper` use 8 bundled design skills: `art-direction`,
`brand-identity`, `design-imagery`, `design-system`, `landing-page`,
`motion-gsap`, `ui-redesign` and `ui-taste`. `designer` and
`frontend-developer` also load some of them.

- The orchestrator runs a pipeline: director writes the direction contract,
  builders build, critic reviews at 390, 768 and 1440 px. The "Design work"
  section of the `orchestrate` skill says how.
- `design-critic` never edits code. It writes its critique to a file.
- `one-page-design` (research) carries the `one-page-design` skill. It turns
  a design into one self-contained, printable HTML sheet with the designed
  thing drawn in the centre. It runs the skill's page checker and looks at
  the preview image before it reports done.
- `visual-prototyper` runs on Codex. It cannot take screenshots unless a
  browser tool works in the Codex sandbox, so a Claude teammate screenshots
  for it.

### The video team

`video-producer` and `video-director` (plan), `video-capture`, `video-audio`,
`video-animator`, `video-illustrator`, `video-3d-animator`,
`video-math-animator`, `video-editor` (implementation) and `video-critic`
(validation) make a rendered video from 1 project folder that holds
`timeline.json`. `blender-cinematographer` adds rendered 3D shots.

- Wave 4 has 5 scene builders, 1 per kind of scene. `video-animator` builds
  HTML, SVG, Canvas and GSAP scenes. `video-illustrator` builds painted and
  hand-drawn scenes in code. `video-3d-animator` builds three.js scenes with
  particles and a post-processing finish. `video-math-animator` renders Manim
  scenes, and `blender-cinematographer` renders Blender shots; both deliver a
  frame-exact plate with a sidecar (`video-plates`). The director's style
  block (`video-motion-styles`) carries a `Renderer` line that tells the
  orchestrator which builder a scene needs.
- `video-motion-craft` is the shared craft skill of every scene builder:
  durations by size and distance, easing by role, budgets, transitions
  planned on both sides of a cut, and an audit for template motion.
  `video-critic` names it under `available_skills`.
- Manim, three.js and its libraries, librosa, WhisperX, the EffectCraft
  command line and Remotion are optional. A teammate uses one only when the
  host already has it, and never installs or downloads it. Remotion also
  needs the operator's answer to its licence question.

- `video-producer` runs wave 0. It picks the workflow (launch film, app
  explainer, A/B on 1 brief, or a batch of films) and writes
  `PRODUCTION.md`. It keeps the blind A/B label map, the taste notes in
  `.video/NOTES.md` and the share kit `render/share.md`.
- The orchestrator then runs 6 waves. The recipe is in the `orchestrate` skill,
  in `references/video-pipeline.md`: the teammate, inputs, outputs, gate
  command and pass rule of each wave.
- For devblog videos of a game, the orchestrator loads `make-videos` first.
  It groups the git history into 4 to 8 milestone episodes, shows the operator
  the plan table, has the scripts written under `devblog/`, and starts a
  production only after the operator approves the scripts. 1 cut (social main,
  social vertical or Steam) is 1 production. It also updates a series that
  exists.
- The plan gate (`check_timeline.py`), the audio gate (`check_audio.py`) and
  the render gate (`qa_video.py`) are scripts with numeric rules. 8 of the 16
  skills ship scripts, so each has a file in
  `crates/horch-core/tests/skills_catalog/not_text_only/`.
- Scripts use the Python standard library, Node built-ins, `ffmpeg` and
  `ffprobe` only. They install nothing and download nothing.
- `video-critic` never edits project files. Each review round is a new
  session that has not seen earlier rounds, and the loop stops after 3
  rounds. In an A/B run, a fresh critic ranks 2 masters under the labels A
  and B and never learns which direction made which.
- Taste notes stay on this host, in the project and in a fleet copy under
  the horch state folder. 1 operator's taste never becomes a shipped rule.

### Pixel art VFX

`pixel-vfx-artist` makes pixel art effects and sprite animations as code with
the bundled `pixel-vfx` skill: it drafts, renders a contact sheet, looks at it,
fixes the worst thing and renders again, then exports sprite sheets with
Aseprite-style JSON for any engine. It starts from the ready-made effects in
`pixel-vfx-library` when one fits, and acts hits out on a stand-in character
so wind-up, freeze and recovery can be judged. Both skills are own text,
written clean-room from behaviour specs (see
[skills/README.md](../skills/README.md)).

### Skill intake

`skill-importer` runs the `skill-intake` skill: it fetches a skill source
into quarantine, sweeps it for security risks, rewrites it clean-room, and
installs only what passes 2 gates.

- The controller is `skill-importer` (opus, high, offered everywhere). It
  never opens a file under `quarantine/` (a Read deny rule too), never runs
  the source, and writes to the workspace only through `intake`.
- In a horch fleet, each clean-room role is a separate fleet worker that the orchestrator is
  not offered:
  `intake-auditor`, `intake-analyst`, `intake-sanitizer`, `intake-writer`
  and `intake-reviewer`. `skill-importer` starts them with `intake spawn`,
  always with `--exact`, and each one gets a row in the ledger run. Each
  role's OS sandbox has no network and reads and writes only its own side
  root under `~/.local/state/skill-intake/`.
- In a plain Claude session with no horch fleet (`intake mode` prints
  `plain`), the controller runs each role as a fresh subagent with the same
  brief file. No OS sandbox applies to the subagents unless the session has
  one, and the report says so.

### Clean-room intake: comment-pruning

`comment-remover` carries the clean-room skill `comment-pruning`. The skill was imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: decision-options

Both orchestrators and `staff-engineer` name the clean-room skill `decision-options` under `available_skills`, so each loads it on demand. The skill was imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### DDD runs

A DDD run takes 1 `ddd/` workspace through 10 steps. The members, models and
fallbacks are in "The DDD team" of
[teammates/README.md](../teammates/README.md). The terms are in
[GLOSSARY.md](../GLOSSARY.md).

- `ddd-orchestrate` is an orchestrator-only skill, the same as `orchestrate`
  and `skill-creator` (`ORCHESTRATOR_ONLY_SKILLS` in
  `crates/horch-core/src/roster/teammate.rs`). Both orchestrators name it in
  `available_skills`. `horch teammates --check` refuses it on any other
  teammate. Workers still run `horch skills path ddd-orchestrate` and
  `horch skills read ddd-orchestrate`.
- The 11 `ddd-*` teammates set `offer_when: ["ddd"]` and `requires: [node]`.
- `ddd-orchestrate` holds the whole `ddd` CLI (Node.js modules, schemas, the
  review page and a vendored `elkjs`). The 10 step skills are text only.
  `ddd-balance` is own text; the others are adapted from
  `MattMakes/skill-marketplace`.
- The bundle exemptions name `ddd-orchestrate` and the DDD skills only:
  `budget_exempt` reasons in `skills/copied.json`, the text-only
  exemption `not_text_only/ddd-orchestrate.txt`, and the `elkjs` licence path in
  `ALLOWED_LICENCE_FILES`
  ([ADR 0260](adr/0260-named-bundle-exemptions-ship-the-ddd-tooling-without-weakening-skill-guardrails.md)).
- The copied `.mjs` files have a complexity ratchet in
  `skills/ddd-orchestrate/scripts/.static-analysisrc.json`.
  `tests/skills/ddd/complexity_ratchet.test.mjs` fails when a threshold
  rises. Lower a threshold after a refactor; never raise one.
- The own `.mjs` modules of `ddd-orchestrate` are in
  `skills/ddd-orchestrate/scripts/own/`. Its `.static-analysisrc.json`
  holds `{}`, so the complexity sweep holds them to the strict default.
- Step 07 (`ddd-balance`) rates each cross-context integration with
  Khononov's balance rule
  ([ADR 0259](adr/0259-khononovs-balance-rule-decides-coupling-conflicts-and-step-thresholds-stay-smells.md)).
  `ddd balance draft` never proposes the distance `same-module`; the worker
  sets it.
- Steps 08 to 10 run 1 task per bounded context and 1 merge task
  ([ADR 0202](adr/0202-ddd-steps-08-to-10-fan-out-per-bounded-context.md)).
- The 11 DDD skills have no `graph/logic.yaml`: the skill-graph rules have
  not landed on this branch.
- The tests are in `tests/skills/ddd/` and run with `node --test` from
  `scripts/script-tests.sh`. They and the e2e test
  `crates/horch-e2e/tests/ddd_fleet_gate1.rs` need `node` on `PATH`. A test
  must not depend on the path of the temp folder: a Codex sandbox puts it
  elsewhere.

### Clean-room intake: ui-refine

`designer` names the clean-room skill `ui-refine` under `skills`, so it loads at launch. The skill was imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: slide-deck

`visual-prototyper` names the clean-room skill `slide-deck` under `skills`, so it loads at launch. The skill was imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### The research workflow

`wf-research` joins the 5 research teammates in 1 run. `horch workflow plan wf-research` writes its tickets, and the orchestrator holds its only approval stop: the plan, with its services and the place, time and cost of each experiment. `research-ground-rules` holds the rules that all research skills share, so each of the 5 teammates loads it at launch. The next 5 sections name the other skills of each one.

### Clean-room intake: evidence-investigation

`evidence-researcher` carries the clean-room skills `evidence-investigation`, `literature-survey`, `long-text-digest`, `plain-explanation`, `research-ground-rules` and `source-matrix`. The skills were imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: claim-source-check

`citation-verifier` carries the clean-room skills `claim-source-check` and `paper-code-check`. The skills were imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: document-preview

`research-writer` carries the clean-room skills `document-preview`, `research-manuscript`, `research-records` and `session-lookup`. The skills were imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: research-critique

`research-reviewer` carries the clean-room skill `research-critique`. The skill was imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: experiment-reproduction

`experiment-runner` carries the clean-room skills `experiment-reproduction`, `isolated-experiment-runs`, `metric-search-loop` and `training-recipe-finder`. The skills were imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: document-reading

`researcher` names the clean-room skills `document-reading`, `model-hub-lookup`, `paper-reading`, `scholarly-search` and `web-evidence-search` under `available_skills`, so a worker loads them on demand. The skills were imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

### Clean-room intake: research-quality-evals

`research-reviewer` names the clean-room skill `research-quality-evals` under `available_skills`, so a worker loads it on demand. The skill was imported with `skill-intake` (see [skills/README.md](../skills/README.md)).

## `horch agent-list`: which harnesses can this machine run

```bash
horch agent-list              # runs each CLI's --version
horch agent-list --no-probe   # runs no harness binary
horch agent-list --json
```

For each of the 6 harnesses (`claude`, `codex`, `opencode`, `pi`, `prime`,
`antigravity`) it prints: the status (`available` or `unavailable`), the usage
pool state, the binary, the version, the efforts the CLI takes, the
capabilities (`resume`, `headless`, how skills are exposed), and the models
that roster teammates run on it. It needs no herdr server and sends no model
request.

### The Antigravity harness

- The binary is `agy`. Set `HORCH_ANTIGRAVITY_BIN` to use another path.
- Efforts are `low`, `medium` and `high`. The pane takes the prompt with
  `--prompt-interactive`.
- It cannot expose skills (`skills=none` in `horch agent-list`). A teammate on
  it has no `phase` and no `skills`, and `horch spawn` refuses one that has.
- It uses the `google` usage pool. The probe runs `agy -p /usage --output-format
  json` (no model turn) and scopes each window to its model group: `argon`,
  `gemini`, or the `3p` models (`opus`, `sonnet`, `gpt-oss`).
- Whether Google may use the prompts is the operator's Enable Telemetry setting
  in agy's `/config`. horch cannot read it, so it trusts the operator and sets
  no `trains_on_input`.
- `horch doctor` warns when an offered teammate runs on agy and `agy` is not
  installed, with the installer: `curl -fsSL
  https://antigravity.google/cli/install.sh | bash`.
- The model id must be 1 that `agy models` lists. agy runs its own default
  model for an unknown id. The quota probe keeps the list, and routing
  substitutes or refuses a teammate whose id is not in it.
- The shipped teammates are `antigravity` (`gemini-4-hydrogen-medium`), and
  `spec-writer` and `ticket-writer` (`gemini-4-neon-medium`, `fallbacks:
  [opus]`).

## The project skill overlay

The persona of a worker names its skills. A project can add skills to, and
drop skills from, the skill bundle of each worker that `horch spawn` starts
in that project. The file is `.fleet/skills.toml` at the project root. The
file is optional.

### Format

- `add = ["<id>", ...]`: skills that go into the bundle. The briefing names
  each one in the list "Skills you are expected to use".
- `drop = ["<id>", ...]`: skills that go out of the bundle. A drop also
  removes a skill of the phase.
- `[role.<persona>]`: the same 2 keys for 1 persona, for example
  `[role.opus]`. The name is the persona name, not the worker name.

An id is a bundled skill or an installed skill (`horch skills`). An operator
skill and a plugin skill are not in the scope of this file. The file is a
small part of TOML: comments, the 2 lists of quoted ids, and role tables.
Write the project lists before the first role table.

### Order of the rules

1. The skills of the persona, its phase and its `skills_when` matches.
2. Plus the project `add`.
3. Minus the project `drop`.
4. Plus the role `add`.
5. Minus the role `drop`.
6. Plus the skills of the ticket (`**Skills:**`, see `specs/ticket-format.md`).

In 1 table, `drop` wins over `add`. A role `add` puts back a skill that the
project dropped. A ticket skill wins over each `drop`.

### Errors

- An unknown id: `horch spawn` prints the error with the file path. The spawn
  continues without that id. `orchestrate` and `skill-creator` in `add` are
  errors too, because they belong to the orchestrator only.
- A file that does not parse, or an unknown key: `horch spawn` prints the
  error with the file path and the line. The spawn continues without the file.
- A persona that cannot load skills: `horch spawn` prints a note. The spawn
  continues without the file.

`horch skills doctor` prints the overlay of the current project and each
unknown id of each table. It exits 1 when it finds a problem.

### Example: a Godot project

```toml
add = ["godot-build-verify", "godot-visual-verification"]

[role.opus]
add = ["godot-debug-levers"]
drop = ["trace"]
```
